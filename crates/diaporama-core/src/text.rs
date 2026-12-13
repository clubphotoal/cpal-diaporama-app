//! Rendu de texte OpenSans Semibold (police embarquée), avec la convention de taille
//! « pixels par em » de FreeType reprise de `cpal-core::label::glyph_scale` (pycpaldownloader).

use ab_glyph::{
    Font as _, FontRef, Glyph, GlyphId, OutlinedGlyph, PxScale, Rect, ScaleFont as _, point,
};
use image::RgbImage;

pub const FONT_BYTES: &[u8] = include_bytes!("../resources/OpenSansSemibold.ttf");

/// Normalise `text` en NFC (forme composée : « é » en un seul point de code). Appliquée à tous
/// les textes affichés ou transformés en noms de fichier : un « é » décomposé (macOS, Lightroom)
/// ne doit ni s'afficher avec un accent détaché ni casser la translittération des noms.
pub fn nfc(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization as _;
    text.nfc().collect()
}

pub fn font() -> FontRef<'static> {
    FontRef::try_from_slice(FONT_BYTES).expect("police embarquée valide")
}

/// Échelle `ab_glyph` équivalente à une taille FreeType de `font_size` pixels par em.
///
/// Pillow/FreeType interprète `size` comme un nombre de pixels par em (mise à l'échelle des
/// unités de la police par `size / units_per_em`), alors que `ab_glyph::PxScale` représente
/// directement `ascent - descent` en pixels. Pour OpenSans Semibold (2789 unités pour un em de
/// 2048), utiliser `PxScale::from(font_size)` directement donnerait un texte ~40 % trop petit.
pub fn glyph_scale(font: &FontRef<'_>, font_size: f32) -> PxScale {
    let units_per_em = font
        .units_per_em()
        .unwrap_or_else(|| font.height_unscaled());
    PxScale::from(font_size * font.height_unscaled() / units_per_em)
}

/// Dispose les glyphes de `text` (même ordre d'avance/crénelage que `imageproc::drawing`),
/// appelant `f` pour chaque glyphe visible avec son contour et sa boîte en pixels (repère où
/// `y = 0` est la ligne d'ascendante, `x` croissant vers la droite depuis le début du texte).
/// Retourne la boîte englobante de l'encre `(min_x, min_y, max_x, max_y)`, toutes nulles si
/// `text` ne produit aucune encre (vide ou espaces uniquement).
fn layout(
    font: &FontRef<'_>,
    scale: PxScale,
    text: &str,
    mut f: impl FnMut(&OutlinedGlyph, Rect),
) -> (f32, f32, f32, f32) {
    let scaled = font.as_scaled(scale);
    let mut advance = 0.0f32;
    let mut prev: Option<GlyphId> = None;
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;

    for c in text.chars() {
        let glyph_id = scaled.glyph_id(c);
        let glyph: Glyph = glyph_id.with_scale_and_position(scale, point(advance, scaled.ascent()));
        advance += scaled.h_advance(glyph_id);
        if let Some(outlined) = scaled.outline_glyph(glyph) {
            if let Some(prev_id) = prev {
                advance += scaled.kern(glyph_id, prev_id);
            }
            prev = Some(glyph_id);
            let bb = outlined.px_bounds();
            min_x = min_x.min(bb.min.x);
            min_y = min_y.min(bb.min.y);
            max_x = max_x.max(bb.max.x);
            max_y = max_y.max(bb.max.y);
            f(&outlined, bb);
        } else {
            prev = None;
        }
    }

    if min_x > max_x {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        (min_x, min_y, max_x, max_y)
    }
}

/// Largeur et hauteur de l'encre du texte (boîte englobante), en pixels.
pub fn measure(text: &str, font_size: f32) -> (u32, u32) {
    if text.is_empty() {
        return (0, 0);
    }
    let f = font();
    let scale = glyph_scale(&f, font_size);
    let (min_x, min_y, max_x, max_y) = layout(&f, scale, text, |_, _| {});
    let w = (max_x - min_x).max(0.0);
    let h = (max_y - min_y).max(0.0);
    (w.ceil() as u32, h.ceil() as u32)
}

/// Hauteurs de ligne de la police à `font_size` : `(ascendante, descendante)` en pixels, toutes
/// deux positives (de la ligne de base vers le haut, puis vers le bas). Leur somme est la hauteur
/// de ligne, indépendante du texte : on peut y centrer un titre sans que sa ligne de base saute
/// d'un titre à l'autre (avec ou sans majuscule, accent ou jambage).
pub fn line_metrics(font_size: f32) -> (f32, f32) {
    let f = font();
    let scaled = f.as_scaled(glyph_scale(&f, font_size));
    (scaled.ascent(), -scaled.descent())
}

/// Dessine `text` en `color` avec l'opacité `opacity` (0..=1), coin haut-gauche de l'encre en
/// `(x, y)`. Anticrénelé ; les débordements hors de l'image sont ignorés.
pub fn draw(
    img: &mut RgbImage,
    text: &str,
    x: i32,
    y: i32,
    font_size: f32,
    color: [u8; 3],
    opacity: f32,
) {
    draw_with(img, text, font_size, color, opacity, |min_x, min_y| {
        (x as f32 - min_x, y as f32 - min_y)
    });
}

/// Comme [`draw`], mais la position verticale est celle de la **ligne d'ascendante** (`line_top`,
/// voir [`line_metrics`]) et non celle de l'encre : `x` reste le bord gauche de l'encre.
pub fn draw_in_line(
    img: &mut RgbImage,
    text: &str,
    x: i32,
    line_top: f32,
    font_size: f32,
    color: [u8; 3],
    opacity: f32,
) {
    draw_with(img, text, font_size, color, opacity, |min_x, _| {
        (x as f32 - min_x, line_top)
    });
}

/// Dessin commun : `shift(min_x, min_y)` donne le décalage à appliquer au repère de [`layout`]
/// (ligne d'ascendante en `y = 0`) à partir du coin haut-gauche de l'encre.
fn draw_with(
    img: &mut RgbImage,
    text: &str,
    font_size: f32,
    color: [u8; 3],
    opacity: f32,
    shift: impl FnOnce(f32, f32) -> (f32, f32),
) {
    if text.is_empty() || opacity <= 0.0 {
        return;
    }
    let opacity = opacity.min(1.0);
    let f = font();
    let scale = glyph_scale(&f, font_size);

    let mut glyphs: Vec<(OutlinedGlyph, Rect)> = Vec::new();
    let (min_x, min_y, max_x, _max_y) = layout(&f, scale, text, |g, bb| {
        glyphs.push((g.clone(), bb));
    });
    if min_x > max_x {
        return; // aucune encre à dessiner (texte blanc ou vide)
    }

    let (width, height) = img.dimensions();
    let (shift_x, shift_y) = shift(min_x, min_y);

    for (glyph, bb) in &glyphs {
        let origin_x = (bb.min.x + shift_x).round() as i64;
        let origin_y = (bb.min.y + shift_y).round() as i64;
        glyph.draw(|gx, gy, coverage| {
            let alpha = coverage.clamp(0.0, 1.0) * opacity;
            if alpha <= 0.0 {
                return;
            }
            let px = origin_x + gx as i64;
            let py = origin_y + gy as i64;
            if px < 0 || py < 0 || px as u32 >= width || py as u32 >= height {
                return;
            }
            let pixel = img.get_pixel_mut(px as u32, py as u32);
            for c in 0..3 {
                let bg = pixel[c] as f32;
                let fg = color[c] as f32;
                pixel[c] = (bg * (1.0 - alpha) + fg * alpha).round().clamp(0.0, 255.0) as u8;
            }
        });
    }
}

/// Tronque `text` avec « … » pour qu'il tienne dans `max_width` pixels.
pub fn ellipsize(text: &str, font_size: f32, max_width: u32) -> String {
    let (w, _) = measure(text, font_size);
    if w <= max_width {
        return text.to_string();
    }

    const ELLIPSIS: &str = "…";
    let (ellipsis_w, _) = measure(ELLIPSIS, font_size);
    if ellipsis_w > max_width {
        return String::new();
    }

    // Recherche dichotomique du plus long préfixe qui, suivi de « … », tient dans `max_width`
    // (M-5 : l'ancienne boucle remesurait tout le texte à chaque caractère retiré). `0` tient
    // toujours (l'ellipse seule tient, vérifié plus haut) ; la longueur entière ne tient pas.
    let chars: Vec<char> = text.chars().collect();
    let fits = |end: usize| {
        let candidate: String = chars[..end].iter().collect::<String>() + ELLIPSIS;
        measure(&candidate, font_size).0 <= max_width
    };
    let (mut lo, mut hi) = (0usize, chars.len().saturating_sub(1));
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + ELLIPSIS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measure_of_empty_text_is_zero() {
        assert_eq!(measure("", 20.0), (0, 0));
    }

    #[test]
    fn measure_grows_with_more_characters() {
        let (w1, _) = measure("A", 40.0);
        let (w2, _) = measure("AA", 40.0);
        assert!(w2 > w1, "largeur attendue croissante : {w1} puis {w2}");
    }

    #[test]
    fn draw_with_zero_opacity_leaves_image_unchanged() {
        let mut img = RgbImage::from_pixel(100, 50, image::Rgb([255, 255, 255]));
        let before = img.clone();
        draw(&mut img, "Bonjour", 5, 5, 20.0, [0, 0, 0], 0.0);
        assert_eq!(img, before);
    }

    #[test]
    fn draw_produces_visible_ink() {
        let mut img = RgbImage::from_pixel(200, 80, image::Rgb([255, 255, 255]));
        draw(&mut img, "Auteur", 5, 5, 24.0, [34, 34, 34], 1.0);
        let has_ink = img.pixels().any(|p| p[0] < 250 || p[1] < 250 || p[2] < 250);
        assert!(has_ink, "aucune encre détectée");
    }

    #[test]
    fn draw_respects_ink_top_left_position() {
        let mut img = RgbImage::from_pixel(200, 80, image::Rgb([255, 255, 255]));
        draw(&mut img, "I", 10, 8, 40.0, [0, 0, 0], 1.0);
        // La colonne 9 (juste avant x=10) ne doit contenir aucune encre : le coin haut-gauche
        // de l'encre est bien à x=10, pas avant.
        for y in 0..80u32 {
            assert_eq!(*img.get_pixel(9, y), image::Rgb([255, 255, 255]));
        }
        // La ligne 7 (juste avant y=8) ne doit contenir aucune encre non plus.
        for x in 0..200u32 {
            assert_eq!(*img.get_pixel(x, 7), image::Rgb([255, 255, 255]));
        }
    }

    #[test]
    fn ellipsize_keeps_short_text_unchanged() {
        let text = "Court";
        let (w, _) = measure(text, 20.0);
        assert_eq!(ellipsize(text, 20.0, w + 10), text);
    }

    #[test]
    fn ellipsize_shortens_long_text() {
        let text = "Un titre de concours vraiment beaucoup trop long pour la marge disponible";
        let result = ellipsize(text, 20.0, 150);
        assert_ne!(result, text);
        let (w, _) = measure(&result, 20.0);
        assert!(w <= 150, "largeur après ellipsize : {w}");
    }

    #[test]
    fn ellipsize_is_idempotent_and_the_longest_fitting_prefix() {
        let text = "Un titre de concours vraiment beaucoup trop long pour la marge disponible";
        let once = ellipsize(text, 20.0, 300);
        assert_eq!(ellipsize(&once, 20.0, 300), once);
        // Un caractère de plus ne tient plus.
        let kept: String = once.trim_end_matches('…').to_string();
        let longer: String = text
            .chars()
            .take(kept.chars().count() + 1)
            .collect::<String>()
            + "…";
        assert!(measure(&longer, 20.0).0 > 300);
    }

    #[test]
    fn ellipsize_of_a_huge_title_is_fast() {
        let text = "Titre très long ".repeat(500);
        let start = std::time::Instant::now();
        let result = ellipsize(&text, 40.0, 1500);
        assert!(measure(&result, 40.0).0 <= 1500);
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn ellipsize_never_panics_on_tiny_width() {
        let _ = ellipsize("Texte quelconque", 20.0, 0);
        let _ = ellipsize("Texte quelconque", 20.0, 1);
    }
}
