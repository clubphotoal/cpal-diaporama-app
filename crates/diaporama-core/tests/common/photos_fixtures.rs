//! Utilitaires de test pour `photos.rs` : JPEG synthétiques avec un segment EXIF `APP1`
//! inséré à la main (orientation, date de prise de vue), et dossier de photos numérotées.
#![allow(dead_code)]

use std::path::Path;

use image::{Rgb, RgbImage};

/// Coin d'une image, pour vérifier où se retrouve le repère coloré après orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

/// Image `w×h` blanc cassé avec un carré `mark×mark` de couleur `color` au coin supérieur
/// gauche **tel qu'enregistré** (avant toute correction d'orientation).
pub fn marker_image(w: u32, h: u32, mark: u32, color: [u8; 3]) -> RgbImage {
    let mut img = RgbImage::from_pixel(w, h, Rgb([250, 250, 250]));
    for y in 0..mark.min(h) {
        for x in 0..mark.min(w) {
            img.put_pixel(x, y, Rgb(color));
        }
    }
    img
}

/// Encode `img` en JPEG qualité maximale (réduit le flou de compression sur le repère).
pub fn encode_jpeg(img: &RgbImage) -> Vec<u8> {
    let mut buf = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 100)
        .encode_image(img)
        .expect("encodage JPEG");
    buf
}

fn u16le(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}
fn u32le(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

/// Construit un segment APP1 Exif minimal (identifiant `Exif\0\0` + TIFF) contenant, si fournis :
/// - `orientation` : tag `Orientation` (0x0112, SHORT) dans l'IFD0 ;
/// - `date_time_original` (format `"YYYY:MM:DD HH:MM:SS"`) : tag `DateTimeOriginal` (0x9003,
///   ASCII) dans une IFD Exif pointée depuis l'IFD0 par `ExifIFDPointer` (0x8769, LONG), comme
///   l'exige le standard Exif (ce tag n'est pas dans l'IFD0).
pub fn build_exif_app1(orientation: Option<u16>, date_time_original: Option<&str>) -> Vec<u8> {
    let n_ifd0: u16 = orientation.is_some() as u16 + date_time_original.is_some() as u16;
    let mut ifd0 = Vec::new();
    ifd0.extend_from_slice(&u16le(n_ifd0));

    let after_ifd0 = 8 + 2 + n_ifd0 as usize * 12 + 4;

    if let Some(o) = orientation {
        ifd0.extend_from_slice(&u16le(0x0112));
        ifd0.extend_from_slice(&u16le(3)); // SHORT
        ifd0.extend_from_slice(&u32le(1));
        ifd0.extend_from_slice(&[o as u8, (o >> 8) as u8, 0, 0]);
    }
    if date_time_original.is_some() {
        ifd0.extend_from_slice(&u16le(0x8769)); // ExifIFDPointer
        ifd0.extend_from_slice(&u16le(4)); // LONG
        ifd0.extend_from_slice(&u32le(1));
        ifd0.extend_from_slice(&u32le(after_ifd0 as u32));
    }
    ifd0.extend_from_slice(&u32le(0)); // pas d'IFD suivante

    let mut tiff = vec![b'I', b'I'];
    tiff.extend_from_slice(&u16le(42));
    tiff.extend_from_slice(&u32le(8));
    tiff.extend_from_slice(&ifd0);
    debug_assert_eq!(tiff.len(), after_ifd0);

    if let Some(date) = date_time_original {
        let mut ascii = date.as_bytes().to_vec();
        ascii.push(0);
        while ascii.len() < 20 {
            ascii.push(0);
        }
        let data_offset = after_ifd0 + 2 + 12 + 4;
        let mut exif_ifd = Vec::new();
        exif_ifd.extend_from_slice(&u16le(1));
        exif_ifd.extend_from_slice(&u16le(0x9003));
        exif_ifd.extend_from_slice(&u16le(2)); // ASCII
        exif_ifd.extend_from_slice(&u32le(ascii.len() as u32));
        exif_ifd.extend_from_slice(&u32le(data_offset as u32));
        exif_ifd.extend_from_slice(&u32le(0));
        tiff.extend_from_slice(&exif_ifd);
        debug_assert_eq!(tiff.len(), data_offset);
        tiff.extend_from_slice(&ascii);
    }

    let mut app1 = vec![0xFF, 0xE1];
    let payload_len = 2 + 6 + tiff.len();
    // Contrairement au TIFF qu'il contient (little-endian, "II"), le champ de longueur d'un
    // segment JPEG est toujours en gros-boutisme (big-endian).
    app1.extend_from_slice(&(payload_len as u16).to_be_bytes());
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(&tiff);
    app1
}

/// Insère un segment APP1 Exif minimal juste après le SOI d'un JPEG encodé par `image`
/// (`kamadak-exif` parcourt les marqueurs JPEG et trouve l'APP1 quel que soit son rang).
pub fn jpeg_with_exif(img: &RgbImage, orientation: Option<u16>, date: Option<&str>) -> Vec<u8> {
    let base = encode_jpeg(img);
    let app1 = build_exif_app1(orientation, date);
    let mut out = Vec::with_capacity(base.len() + app1.len());
    out.extend_from_slice(&base[0..2]);
    out.extend_from_slice(&app1);
    out.extend_from_slice(&base[2..]);
    out
}

pub fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("création du dossier parent");
    }
    std::fs::write(path, bytes).expect("écriture du fichier de test");
}

/// Dossier de `n` photos factices `001.jpg`, `002.jpg`… (LrC exporte ainsi : noms numérotés).
pub fn build_simple_photo_dir(root: &Path, n: u32) {
    for i in 1..=n {
        let img = marker_image(80, 60, 8, [200, 30, 30]);
        write_file(&root.join(format!("{i:03}.jpg")), &encode_jpeg(&img));
    }
}
