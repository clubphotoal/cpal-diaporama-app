//! Tests d'intégration de `compose.rs` : absence de déformation (A-05), mise en page (fond
//! blanc, photo dans 90 % du cadre, ombre portée), titres de photo, et `FrameRenderer` de bout en
//! bout avec une dossier de photos factice (`photos::scan` + `timeline::plan` réels).

mod common;

use common::photos_fixtures::build_simple_photo_dir;
use diaporama_core::compose::{self, FrameRenderer, Overlays};
use diaporama_core::photos;
use diaporama_core::timeline::{self, FrameContent, TimelineParams};
use image::{GenericImageView, Rgb, RgbImage};
use imageproc::drawing::draw_filled_circle_mut;
use tempfile::tempdir;

const FRAME_W: u32 = 1920;
const FRAME_H: u32 = 1080;

/// Mire : fond bleu uni + cercle jaune bien contrasté, centré, de rayon généreux.
fn circle_mire(width: u32, height: u32) -> RgbImage {
    let mut img = RgbImage::from_pixel(width, height, Rgb([10, 10, 180]));
    let radius = ((width.min(height) as i32) / 2) - 3;
    draw_filled_circle_mut(
        &mut img,
        (width as i32 / 2, height as i32 / 2),
        radius.max(1),
        Rgb([255, 220, 0]),
    );
    img
}

/// Rapport largeur/hauteur de la tache jaune (le cercle) dans l'image rendue, mesuré par sa
/// boîte englobante (tolère un léger anticrénelage dû au redimensionnement Lanczos).
fn yellow_bbox_aspect_ratio(frame: &RgbImage) -> f32 {
    let is_yellowish = |p: &Rgb<u8>| p[0] > 180 && p[1] > 150 && p[2] < 120;
    let (mut min_x, mut min_y) = (u32::MAX, u32::MAX);
    let (mut max_x, mut max_y) = (0u32, 0u32);
    for (x, y, p) in frame.enumerate_pixels() {
        if is_yellowish(p) {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    assert!(
        min_x <= max_x,
        "aucun pixel jaune détecté dans la trame rendue"
    );
    let w = (max_x - min_x + 1) as f32;
    let h = (max_y - min_y + 1) as f32;
    w / h
}

/// A-05 : aucune déformation, pour une mire en paysage, portrait, panoramique 4:1 et carrée.
#[test]
fn a05_no_distortion_for_various_aspect_ratios() {
    let shapes: &[(&str, u32, u32)] = &[
        ("paysage", 1600, 900),
        ("portrait", 900, 1600),
        ("panorama_4_1", 3200, 800),
        ("carre", 1000, 1000),
    ];
    for (name, w, h) in shapes {
        let photo = circle_mire(*w, *h);
        let frame = compose::compose_slide(&photo, None, FRAME_W, FRAME_H);
        let ratio = yellow_bbox_aspect_ratio(&frame);
        assert!(
            (ratio - 1.0).abs() <= 0.01,
            "{name} : rapport d'aspect obtenu {ratio:.4}, attendu 1,00 ± 0,01"
        );
    }
}

#[test]
fn white_background_at_all_four_corners() {
    let photo = circle_mire(1600, 900);
    let frame = compose::compose_slide(&photo, None, FRAME_W, FRAME_H);
    for (x, y) in [
        (0, 0),
        (FRAME_W - 1, 0),
        (0, FRAME_H - 1),
        (FRAME_W - 1, FRAME_H - 1),
    ] {
        assert_eq!(
            *frame.get_pixel(x, y),
            Rgb(compose::BACKGROUND),
            "coin ({x},{y}) non blanc"
        );
    }
}

#[test]
fn photo_fits_within_90_percent_of_frame() {
    // Photo carrée dans un cadre 16:9 : contrainte dominante = la hauteur.
    let photo = RgbImage::from_pixel(1000, 1000, Rgb([0, 0, 0]));
    let frame = compose::compose_slide(&photo, None, FRAME_W, FRAME_H);
    let expected_side = (FRAME_H as f32 * compose::PHOTO_FRACTION).round() as u32;

    // Largeur de la zone noire (la photo) sur la ligne médiane. Seuil bas (<50) pour ne compter
    // que l'encre de la photo elle-même, pas le gris clair de l'ombre portée.
    let mid_y = FRAME_H / 2;
    let dark_cols = (0..FRAME_W)
        .filter(|&x| frame.get_pixel(x, mid_y)[0] < 50)
        .count() as u32;
    assert!(
        dark_cols.abs_diff(expected_side) <= 2,
        "largeur de photo mesurée {dark_cols}, attendue ≈ {expected_side}"
    );
}

#[test]
fn shadow_is_present_and_softly_offset_bottom_right() {
    let photo = RgbImage::from_pixel(1600, 900, Rgb([0, 0, 0]));
    let frame = compose::compose_slide(&photo, None, FRAME_W, FRAME_H);

    let margin = ((FRAME_H as f32) * (1.0 - compose::PHOTO_FRACTION) / 2.0).round() as u32;
    let photo_bottom = FRAME_H - margin; // bord bas de la photo (16:9, même ratio que le cadre)

    // Juste sous le bord bas de la photo, décalé vers la droite : zone assombrie par l'ombre
    // (le pixel photo lui-même n'y est pas, on est hors de son emprise).
    let shadow_detected = (photo_bottom + 2..(photo_bottom + 40).min(FRAME_H))
        .any(|y| frame.get_pixel(FRAME_W / 2 + 300, y)[0] < 250);
    assert!(shadow_detected, "aucune ombre détectée sous la photo");

    // Loin de la photo et de son ombre (coin opposé, haut-gauche) : fond blanc pur.
    assert_eq!(*frame.get_pixel(10, 10), Rgb(compose::BACKGROUND));
}

/// Titre de photo dessiné en haut à gauche quand fourni à `compose_slide`, absent sinon.
#[test]
fn photo_title_present_when_provided_absent_otherwise() {
    let photo = RgbImage::from_pixel(1600, 900, Rgb([0, 0, 0]));
    let with_title = compose::compose_slide(&photo, Some("Aurore"), FRAME_W, FRAME_H);
    let without_title = compose::compose_slide(&photo, None, FRAME_W, FRAME_H);

    let region_with = with_title.view(0, 0, 400, 120).to_image();
    let region_without = without_title.view(0, 0, 400, 120).to_image();
    assert_ne!(
        region_with, region_without,
        "le titre devrait modifier la marge haute"
    );

    for x in (0..400).step_by(20) {
        assert_eq!(
            *without_title.get_pixel(x, 10),
            Rgb(compose::BACKGROUND),
            "marge non blanche sans titre"
        );
    }
}

fn overlays(show_photo_titles: bool) -> Overlays {
    Overlays {
        slideshow_title: String::new(),
        slideshow_author: String::new(),
        subtitle: String::new(),
        music_credit: None,
        end_text: String::new(),
        background: Default::default(),
        show_photo_titles,
        photo_title_corner: Default::default(),
    }
}

/// Dossier factice de 3 photos avec auteur et titre, et chronologie réelle (toutes gardées).
fn three_photos() -> (tempfile::TempDir, photos::PhotoSet, timeline::Timeline) {
    let dir = tempdir().unwrap();
    build_simple_photo_dir(dir.path(), 3);
    let mut set = photos::scan(dir.path()).unwrap();
    for (i, p) in set.photos.iter_mut().enumerate() {
        p.author = Some(format!("Auteur {}", i + 1));
        p.title = Some(format!("Titre {}", i + 1));
    }
    // 3 photos × 4 s minimum = 12 s : 400 trames suffisent.
    let tl = timeline::plan(400, set.photos.len(), &TimelineParams::default()).unwrap();
    assert!(tl.warnings.is_empty(), "{:?}", tl.warnings);
    (dir, set, tl)
}

/// `FrameRenderer` de bout en bout : le titre de la photo apparaît si et seulement si
/// `show_photo_titles` est activé ; une photo sans titre n'en affiche aucun (jamais le nom de
/// fichier, jamais l'auteur).
#[test]
fn frame_renderer_respects_show_photo_titles_setting() {
    let (_dir, set, tl) = three_photos();
    let mut with_title = FrameRenderer::new(
        set.photos.clone(),
        tl.clone(),
        overlays(true),
        FRAME_W,
        FRAME_H,
    );
    let mut without_title = FrameRenderer::new(
        set.photos.clone(),
        tl.clone(),
        overlays(false),
        FRAME_W,
        FRAME_H,
    );
    // Photo 1 sans titre, avec auteur : aucun titre même si les titres sont affichés.
    let mut untitled = set.photos.clone();
    untitled[0].title = None;
    let mut no_title_photo = FrameRenderer::new(untitled, tl, overlays(true), FRAME_W, FRAME_H);

    // Trame après l'apparition de la première photo, encore dans le premier créneau.
    let frame_idx = 45;
    let img_with = with_title.render_image(frame_idx).unwrap();
    let img_without = without_title.render_image(frame_idx).unwrap();
    let img_untitled = no_title_photo.render_image(frame_idx).unwrap();

    let region = |img: &RgbImage| img.view(0, 0, 500, 50).to_image();
    assert_ne!(region(&img_with), region(&img_without));
    assert_eq!(region(&img_untitled), region(&img_without));
    for x in (0..500).step_by(25) {
        assert_eq!(*img_without.get_pixel(x, 10), Rgb(compose::BACKGROUND));
    }

    // `render_frame` doit produire exactement les mêmes octets que `render_image`.
    let mut buf = vec![0u8; (FRAME_W * FRAME_H * 3) as usize];
    with_title.render_frame(frame_idx, &mut buf).unwrap();
    let img_with_again = with_title.render_image(frame_idx).unwrap();
    assert_eq!(buf, img_with_again.into_raw());
}

/// Pendant un fondu enchaîné, les titres des deux photos ne doivent jamais se superposer : à
/// `alpha < 0,5`, seul le titre du créneau `from` est visible, à son opacité attendue.
#[test]
fn frame_renderer_never_overlaps_photo_titles_during_crossfade() {
    let (_dir, set, tl) = three_photos();
    let n_frames = tl.n_frames;
    let (frame_idx, from_slot, to_slot, alpha) = (0..n_frames)
        .find_map(|f| match tl.frame_at(f) {
            FrameContent::Fade { from, to, alpha } if alpha < 0.5 => Some((f, from, to, alpha)),
            _ => None,
        })
        .expect("aucune trame de fondu à alpha < 0,5 trouvée");

    let mut renderer = FrameRenderer::new(
        set.photos.clone(),
        tl.clone(),
        overlays(true),
        FRAME_W,
        FRAME_H,
    );
    let actual = renderer.render_image(frame_idx).unwrap();
    let actual_region = actual.view(0, 0, 600, 55).to_image();

    let target_w = (FRAME_W as f32 * compose::PHOTO_FRACTION).ceil() as u32;
    let target_h = (FRAME_H as f32 * compose::PHOTO_FRACTION).ceil() as u32;
    let from_item = &set.photos[tl.slots[from_slot].photo_index];
    let to_item = &set.photos[tl.slots[to_slot].photo_index];
    let from_img = photos::load_oriented(from_item, target_w, target_h).unwrap();
    let to_img = photos::load_oriented(to_item, target_w, target_h).unwrap();
    let from_slide = compose::compose_slide(&from_img, None, FRAME_W, FRAME_H);
    let to_slide = compose::compose_slide(&to_img, None, FRAME_W, FRAME_H);
    let mut expected = RgbImage::new(FRAME_W, FRAME_H);
    compose::crossfade_into(&from_slide, &to_slide, alpha, &mut expected);

    let (from_opacity, to_opacity) = compose::crossfade_title_opacities(alpha);
    assert_eq!(to_opacity, 0.0);
    assert!(from_opacity > 0.0);

    // Seul le titre (sans l'auteur) de `from` est dessiné.
    let title = from_item.title.as_deref().expect("titre factice");
    compose::draw_photo_title(&mut expected, title, from_opacity);
    let expected_region = expected.view(0, 0, 600, 55).to_image();
    assert_eq!(actual_region, expected_region);
}
