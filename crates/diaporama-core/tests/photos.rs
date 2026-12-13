//! Tests d'intégration de `photos.rs` : formats synthétiques, EXIF, tri.

mod common;

use common::photos_fixtures::{Corner, encode_jpeg, jpeg_with_exif, marker_image, write_file};
use diaporama_core::photos::{self, OrderSource, PhotoItem, PhotosError};
use tempfile::tempdir;

fn corner_sample_point(w: u32, h: u32, corner: Corner) -> (u32, u32) {
    match corner {
        Corner::TopLeft => (3, 3),
        Corner::TopRight => (w - 4, 3),
        Corner::BottomRight => (w - 4, h - 4),
        Corner::BottomLeft => (3, h - 4),
    }
}

fn opposite(c: Corner) -> Corner {
    match c {
        Corner::TopLeft => Corner::BottomRight,
        Corner::TopRight => Corner::BottomLeft,
        Corner::BottomRight => Corner::TopLeft,
        Corner::BottomLeft => Corner::TopRight,
    }
}

fn is_close(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    a.iter()
        .zip(b.iter())
        .all(|(x, y)| ((*x as i32) - (*y as i32)).abs() <= tol)
}

// -------------------------------------------------------------------------------------------
// Dossier vide, formats synthétiques, fichiers illisibles / non pris en charge.
// -------------------------------------------------------------------------------------------

#[test]
fn scan_rejects_empty_dir() {
    let dir = tempdir().unwrap();
    let err = photos::scan(dir.path()).unwrap_err();
    assert!(matches!(err, PhotosError::NoPhotos));
}

#[test]
fn scan_finds_synthetic_shapes_and_reads_dimensions_without_decoding() {
    let dir = tempdir().unwrap();
    let shapes: &[(&str, u32, u32)] = &[
        ("landscape.jpg", 800, 450),
        ("portrait.jpg", 450, 800),
        ("square.jpg", 500, 500),
        ("panorama.jpg", 1600, 400), // 4:1
        ("small.jpg", 640, 480),
        ("large.jpg", 8000, 4500),
    ];
    for (name, w, h) in shapes {
        let img = image::RgbImage::from_pixel(*w, *h, image::Rgb([120, 140, 160]));
        let mut buf = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 80)
            .encode_image(&img)
            .unwrap();
        write_file(&dir.path().join(name), &buf);
    }

    let set = photos::scan(dir.path()).unwrap();
    assert_eq!(set.photos.len(), shapes.len());
    assert!(set.skipped.is_empty());
    for (name, w, h) in shapes {
        let item = set
            .photos
            .iter()
            .find(|p| p.path.file_name().unwrap().to_str().unwrap() == *name)
            .unwrap_or_else(|| panic!("photo {name} absente du résultat"));
        assert_eq!((item.width, item.height), (*w, *h), "dimensions de {name}");
        assert_eq!(item.orientation, 1);
    }
}

#[test]
fn scan_skips_corrupted_jpeg_as_unreadable() {
    let dir = tempdir().unwrap();
    write_file(
        &dir.path().join("good.jpg"),
        &encode_jpeg(&marker_image(100, 80, 1, [0, 0, 0])),
    );
    write_file(
        &dir.path().join("bad.jpg"),
        b"ceci n'est pas un JPEG valide, juste des octets",
    );

    let set = photos::scan(dir.path()).unwrap();
    assert_eq!(set.photos.len(), 1);
    assert_eq!(set.skipped.len(), 1);
    assert_eq!(set.skipped[0].reason, "fichier illisible");
}

#[test]
fn scan_skips_heic_and_raw_as_unsupported_format() {
    let dir = tempdir().unwrap();
    write_file(
        &dir.path().join("good.jpg"),
        &encode_jpeg(&marker_image(100, 80, 1, [0, 0, 0])),
    );
    write_file(&dir.path().join("photo.heic"), b"pas un vrai HEIC");
    write_file(&dir.path().join("photo.CR2"), b"pas un vrai RAW"); // extension en majuscules

    let set = photos::scan(dir.path()).unwrap();
    assert_eq!(set.photos.len(), 1);
    assert_eq!(set.skipped.len(), 2);
    assert!(
        set.skipped
            .iter()
            .all(|s| s.reason == "format non pris en charge")
    );
}

#[test]
fn scan_ignores_hidden_files() {
    let dir = tempdir().unwrap();
    write_file(
        &dir.path().join("visible.jpg"),
        &encode_jpeg(&marker_image(100, 80, 1, [0, 0, 0])),
    );
    write_file(
        &dir.path().join(".hidden.jpg"),
        &encode_jpeg(&marker_image(100, 80, 1, [0, 0, 0])),
    );

    let set = photos::scan(dir.path()).unwrap();
    assert_eq!(set.photos.len(), 1);
    assert!(set.skipped.is_empty());
}

#[test]
fn contains_photos_true_and_false() {
    let dir = tempdir().unwrap();
    assert!(!photos::contains_photos(dir.path()));
    write_file(
        &dir.path().join("a.jpg"),
        &encode_jpeg(&marker_image(10, 10, 1, [0, 0, 0])),
    );
    assert!(photos::contains_photos(dir.path()));
}

// -------------------------------------------------------------------------------------------
// Ordre automatique : dates EXIF (>= 80 %) ou tri naturel des noms de fichiers.
// -------------------------------------------------------------------------------------------

#[test]
fn scan_orders_by_exif_date_when_at_least_80_percent_dated() {
    let dir = tempdir().unwrap();
    // 4 photos datées sur 5 (80 % exactement) -> ordre par date EXIF.
    let dates = [
        Some("2024:01:03 10:00:00"),
        Some("2024:01:01 08:00:00"),
        Some("2024:01:02 09:00:00"),
        Some("2024:01:04 11:00:00"),
        None,
    ];
    for (i, date) in dates.iter().enumerate() {
        let img = marker_image(100, 80, 1, [0, 0, 0]);
        let bytes = jpeg_with_exif(&img, None, *date);
        write_file(&dir.path().join(format!("p{i}.jpg")), &bytes);
    }

    let set = photos::scan(dir.path()).unwrap();
    assert_eq!(set.order, OrderSource::ExifDate);

    let takens: Vec<i64> = set.photos.iter().filter_map(|p| p.taken).collect();
    let mut sorted = takens.clone();
    sorted.sort_unstable();
    assert_eq!(
        takens, sorted,
        "les photos datées doivent être en ordre chronologique"
    );
}

#[test]
fn scan_falls_back_to_natural_filename_order_when_too_few_dates() {
    let dir = tempdir().unwrap();
    for name in ["IMG_10.jpg", "IMG_2.jpg", "IMG_1.jpg"] {
        write_file(
            &dir.path().join(name),
            &encode_jpeg(&marker_image(100, 80, 1, [0, 0, 0])),
        );
    }

    let set = photos::scan(dir.path()).unwrap();
    assert_eq!(set.order, OrderSource::FileName);
    let names: Vec<_> = set
        .photos
        .iter()
        .map(|p| p.path.file_name().unwrap().to_str().unwrap().to_string())
        .collect();
    assert_eq!(names, vec!["IMG_1.jpg", "IMG_2.jpg", "IMG_10.jpg"]);
}

#[test]
fn natural_cmp_orders_numbers_by_value_not_lexically() {
    use std::cmp::Ordering;
    assert_eq!(photos::natural_cmp("IMG_2", "IMG_10"), Ordering::Less);
    assert_eq!(
        photos::natural_cmp("img_10.jpg", "IMG_2.JPG"),
        Ordering::Greater
    );
    assert_eq!(photos::natural_cmp("a", "a"), Ordering::Equal);
    assert_eq!(photos::natural_cmp("a1", "a01"), Ordering::Equal);
}

// -------------------------------------------------------------------------------------------
// Orientation EXIF 1..=8 : coin coloré, dimensions échangées pour 5..=8.
// -------------------------------------------------------------------------------------------

#[test]
fn load_oriented_applies_all_eight_exif_orientations() {
    let dir = tempdir().unwrap();
    let (w, h, mark) = (40u32, 30u32, 10u32);
    let color = [210u8, 30, 30];

    let cases: &[(u16, (u32, u32), Corner)] = &[
        (1, (w, h), Corner::TopLeft),
        (2, (w, h), Corner::TopRight),
        (3, (w, h), Corner::BottomRight),
        (4, (w, h), Corner::BottomLeft),
        (5, (h, w), Corner::TopLeft),
        (6, (h, w), Corner::TopRight),
        (7, (h, w), Corner::BottomRight),
        (8, (h, w), Corner::BottomLeft),
    ];

    for (orientation, (expected_w, expected_h), corner) in cases {
        let base = marker_image(w, h, mark, color);
        let bytes = jpeg_with_exif(&base, Some(*orientation), None);
        let path = dir.path().join(format!("ori_{orientation}.jpg"));
        write_file(&path, &bytes);

        let item = PhotoItem {
            path: path.clone(),
            width: *expected_w,
            height: *expected_h,
            orientation: *orientation,
            taken: None,
            id: None,
            author: None,
            title: None,
        };
        let img = photos::load_oriented(&item, 1000, 1000).expect("décodage orienté");
        assert_eq!(
            (img.width(), img.height()),
            (*expected_w, *expected_h),
            "orientation {orientation}"
        );

        let (cx, cy) = corner_sample_point(img.width(), img.height(), *corner);
        let px = img.get_pixel(cx, cy).0;
        assert!(
            is_close(px, color, 40),
            "orientation {orientation} : coin {corner:?} = {px:?}"
        );

        let (ox, oy) = corner_sample_point(img.width(), img.height(), opposite(*corner));
        let opx = img.get_pixel(ox, oy).0;
        assert!(
            is_close(opx, [250, 250, 250], 40),
            "orientation {orientation} : coin opposé = {opx:?}"
        );
    }
}

#[test]
fn load_oriented_never_upscales() {
    let dir = tempdir().unwrap();
    let img = marker_image(50, 40, 5, [0, 0, 0]);
    let bytes = encode_jpeg(&img);
    let path = dir.path().join("small.jpg");
    write_file(&path, &bytes);

    let item = PhotoItem {
        path,
        width: 50,
        height: 40,
        orientation: 1,
        taken: None,
        id: None,
        author: None,
        title: None,
    };
    let out = photos::load_oriented(&item, 4000, 4000).unwrap();
    assert_eq!((out.width(), out.height()), (50, 40));
}

#[test]
fn load_oriented_downscales_preserving_aspect_ratio() {
    let dir = tempdir().unwrap();
    let img = marker_image(800, 400, 5, [0, 0, 0]); // ratio 2:1
    let bytes = encode_jpeg(&img);
    let path = dir.path().join("big.jpg");
    write_file(&path, &bytes);

    let item = PhotoItem {
        path,
        width: 800,
        height: 400,
        orientation: 1,
        taken: None,
        id: None,
        author: None,
        title: None,
    };
    let out = photos::load_oriented(&item, 200, 200).unwrap();
    // Contrainte dominante : la largeur (ratio 2:1 dans un cadre 200x200) -> 200x100.
    assert_eq!((out.width(), out.height()), (200, 100));
}

/// Test 10 de l'audit (M-11) : un JPEG tronqué en fin de fichier (export Lightroom en cours) est
/// refusé **avant** le rendu, avec son nom ; les photos saines passent.
#[test]
fn truncated_jpeg_is_refused_with_its_name_before_rendering() {
    let dir = tempdir().unwrap();
    let img = marker_image(800, 600, 40, [200, 30, 30]);
    let bytes = encode_jpeg(&img);
    let item = |name: &str, data: &[u8]| {
        let path = dir.path().join(name);
        write_file(&path, data);
        PhotoItem {
            path,
            width: 800,
            height: 600,
            orientation: 1,
            taken: None,
            id: None,
            author: None,
            title: None,
        }
    };
    let good = item("0001.jpg", &bytes);
    let truncated = item("0002.jpg", &bytes[..bytes.len() / 2]);
    let garbage = item("0003.jpg", b"pas un jpeg du tout");

    assert!(photos::verify_decodable(std::slice::from_ref(&good)).is_ok());

    let all = [good, truncated, garbage];
    let failures = photos::find_undecodable(&all);
    let indices: Vec<usize> = failures.iter().map(|(i, _)| *i).collect();
    assert_eq!(indices, [1, 2], "{failures:?}");
    let message = photos::verify_decodable(&all).unwrap_err().to_string();
    assert!(message.contains("0002.jpg"), "{message}");
    assert!(!message.contains("0001.jpg"), "{message}");
}
