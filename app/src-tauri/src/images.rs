//! Images pour l'interface : vignettes et aperçus composés par le moteur (`compose`), encodés
//! en JPEG puis en data-URL (compatible avec la CSP `img-src data:`). Les fichiers JPEG sont
//! aussi écrits dans le cache pour ne pas être recalculés.

use std::path::Path;

use base64::Engine as _;
use diaporama_core::compose::{self, Background, Overlays, PhotoTitleCorner};
use diaporama_core::photos::{self, PhotoItem};
use diaporama_core::project::Slideshow;
use image::RgbImage;

/// Définition des aperçus de la colonne « Votre diaporama » (celle de l'aperçu vidéo).
pub const STAGE_WIDTH: u32 = diaporama_core::PREVIEW_WIDTH;
pub const STAGE_HEIGHT: u32 = diaporama_core::PREVIEW_HEIGHT;
/// Plus grand côté permis pour une vignette.
pub const MIN_THUMB: u32 = 64;
pub const MAX_THUMB: u32 = 1280;
const JPEG_QUALITY: u8 = 82;

pub fn encode_jpeg(img: &RgbImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode_image(img)
        .map_err(|e| format!("Image impossible à encoder : {e}"))?;
    Ok(out)
}

pub fn data_url(jpeg: &[u8]) -> String {
    format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    )
}

/// Vignette (plus grand côté `size`), orientation EXIF appliquée.
pub fn thumbnail_jpeg(item: &PhotoItem, size: u32) -> Result<Vec<u8>, String> {
    let size = size.clamp(MIN_THUMB, MAX_THUMB);
    let img = photos::load_oriented(item, size, size)
        .map_err(|_| "Cette photo n'a pas pu être lue.".to_string())?;
    encode_jpeg(&img)
}

/// Page titre exactement comme dans la vidéo (plein opacité), sur le fond choisi.
pub fn title_page(slideshow: &Slideshow, background: Background) -> RgbImage {
    compose::compose_intro_card_on(
        &slideshow.title,
        &slideshow.author,
        &slideshow.subtitle,
        STAGE_WIDTH,
        STAGE_HEIGHT,
        background,
    )
}

/// Page de fin exactement comme dans la vidéo (pleine opacité) ; `None` s'il n'y a ni texte ni
/// crédit musical à montrer.
pub fn end_page(text: &str, credit: Option<&str>, background: Background) -> Option<RgbImage> {
    compose::compose_end_page(text, credit, background, STAGE_WIDTH, STAGE_HEIGHT)
}

/// Diapositive d'une photo, avec son titre (dans la marge) selon la présentation.
pub fn photo_slide(
    item: &PhotoItem,
    title: Option<&str>,
    show_titles: bool,
    corner: PhotoTitleCorner,
    background: Background,
) -> Result<RgbImage, String> {
    let target_w = (STAGE_WIDTH as f32 * compose::PHOTO_FRACTION).ceil() as u32;
    let target_h = (STAGE_HEIGHT as f32 * compose::PHOTO_FRACTION).ceil() as u32;
    let img = photos::load_oriented(item, target_w, target_h)
        .map_err(|_| "Cette photo n'a pas pu être lue.".to_string())?;
    // Même règle que le rendu final : `Overlays::title_for`.
    let overlays = Overlays {
        slideshow_title: String::new(),
        slideshow_author: String::new(),
        subtitle: String::new(),
        music_credit: None,
        end_text: String::new(),
        background,
        show_photo_titles: show_titles,
        photo_title_corner: corner,
    };
    let text = overlays.title_for(title);
    Ok(compose::compose_slide_on(
        &img,
        text.as_deref(),
        corner,
        STAGE_WIDTH,
        STAGE_HEIGHT,
        background,
    ))
}

/// Lit `path` s'il existe, sinon produit les octets, les écrit (au mieux) puis les renvoie.
pub fn cached_or_build(
    path: &Path,
    build: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    if let Ok(bytes) = std::fs::read(path) {
        return Ok(bytes);
    }
    let bytes = build()?;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut tmp_name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_url_is_a_jpeg() {
        let jpeg = encode_jpeg(&RgbImage::from_pixel(8, 8, image::Rgb([200, 10, 10]))).unwrap();
        let url = data_url(&jpeg);
        assert!(url.starts_with("data:image/jpeg;base64,/9j/"));
    }

    #[test]
    fn title_page_has_stage_size_and_text() {
        let slideshow = Slideshow {
            title: "Sortie d'automne".into(),
            author: "Hélène".into(),
            subtitle: String::new(),
        };
        let img = title_page(&slideshow, Background::White);
        assert_eq!(img.dimensions(), (STAGE_WIDTH, STAGE_HEIGHT));
        assert!(img.pixels().any(|p| p.0 != compose::BACKGROUND));
        // Fond noir : fond noir, texte blanc.
        let black = title_page(&slideshow, Background::Black);
        assert_eq!(black.get_pixel(0, 0).0, [0, 0, 0]);
        assert!(black.pixels().any(|p| p.0 == [255, 255, 255]));
    }

    #[test]
    fn end_page_exists_only_with_text_or_credit() {
        assert!(end_page("", None, Background::White).is_none());
        let img = end_page("Merci", None, Background::Black).unwrap();
        assert_eq!(img.dimensions(), (STAGE_WIDTH, STAGE_HEIGHT));
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0]);
        assert!(end_page("", Some("Musique : T — A"), Background::White).is_some());
    }

    #[test]
    fn cache_is_written_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sous").join("a.jpg");
        let first = cached_or_build(&path, || Ok(vec![1, 2, 3])).unwrap();
        let second = cached_or_build(&path, || Err("jamais appelé".into())).unwrap();
        assert_eq!(first, second);
        assert!(!path.with_file_name("a.jpg.tmp").exists());
    }
}
