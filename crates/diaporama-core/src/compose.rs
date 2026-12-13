//! Composition d'une trame (sRGB, RGB 8 bits). Mise en page :
//!
//! ```text
//! ┌──────────────────────── fond blanc ─────────────────────────┐
//! │ Titre de la photo                 ← haut gauche, texte foncé│
//! │     ┌──────────────────────────────────┐                    │
//! │     │ photo entière, échelle uniforme, │▒  ombre portée     │
//! │     │ tient dans 90 % du cadre, centrée│▒                   │
//! │     └──────────────────────────────────┘▒                   │
//! │       ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒                    │
//! └─────────────────────────────────────────────────────────────┘
//! ```
//!
//! Pas de Ken Burns, pas de recadrage, jamais d'étirement non uniforme (critère A-05) ;
//! seules transitions : le fondu enchaîné, accompagné d'un léger flou qui monte puis redescend
//! ([`crossfade_into`]), et l'apparition (ou la disparition) depuis le blanc du flou vers la
//! netteté (page de présentation, première et dernière photo, pages de clôture :
//! [`reveal_from_white`]). Toutes les dimensions sont proportionnelles à la
//! hauteur de sortie, pour que l'aperçu 540p soit identique au rendu 1080p à l'échelle près.

use std::collections::HashMap;

use image::{GrayImage, Luma, Rgb, RgbImage};
use serde::{Deserialize, Serialize};

use crate::timeline::FrameContent;

pub const BACKGROUND: [u8; 3] = [255, 255, 255];
pub const TEXT_COLOR: [u8; 3] = [34, 34, 34];
pub const SUBTLE_TEXT_COLOR: [u8; 3] = [96, 96, 96];

/// Fond de toute la vidéo (D-39) : fond des photos, des pages et des fondus, couleur des textes.
/// L'interface de l'application ne change pas de thème.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Background {
    /// Fond blanc, texte noir, ombre portée sous les photos (défaut).
    #[default]
    White,
    /// Fond noir, texte blanc ; ombre remplacée par un liseré blanc très discret.
    Black,
}

impl Background {
    /// Couleur du fond.
    pub const fn color(self) -> [u8; 3] {
        match self {
            Self::White => BACKGROUND,
            Self::Black => [0, 0, 0],
        }
    }

    /// Couleur du texte principal (titre, auteur, texte de la page de fin, titre de photo).
    pub const fn text(self) -> [u8; 3] {
        match self {
            Self::White => TEXT_COLOR,
            Self::Black => [255, 255, 255],
        }
    }

    /// Couleur du texte secondaire (sous-titre, crédit musical).
    pub const fn subtle_text(self) -> [u8; 3] {
        match self {
            Self::White => SUBTLE_TEXT_COLOR,
            Self::Black => [208, 208, 208],
        }
    }

    /// Couleur du filet (pages titre et de fin).
    pub const fn rule(self) -> [u8; 3] {
        match self {
            Self::White => TEXT_COLOR,
            Self::Black => [230, 230, 230],
        }
    }

    pub const fn is_black(self) -> bool {
        matches!(self, Self::Black)
    }
}

/// Fond noir : liseré blanc autour des photos (épaisseur : 1,5 px à 1080p), opacité.
const HAIRLINE_THICKNESS_FRACTION: f32 = 1.5 / 1080.0;
const HAIRLINE_ALPHA: f32 = 0.14;
/// Fraction du cadre dans laquelle la photo doit tenir.
pub const PHOTO_FRACTION: f32 = 0.90;

/// Agrandissement maximal autorisé au-delà de la résolution source de la photo.
const MAX_UPSCALE: f32 = 1.25;

/// Décalage de l'ombre vers le bas-droite, en fraction de la hauteur de sortie.
const SHADOW_OFFSET_X_FRACTION: f32 = 0.016;
const SHADOW_OFFSET_Y_FRACTION: f32 = 0.020;
/// Écart-type du flou gaussien de l'ombre, en fraction de la hauteur de sortie.
const SHADOW_BLUR_SIGMA_FRACTION: f32 = 0.010;
const SHADOW_COLOR: [u8; 3] = [60, 60, 60];
const SHADOW_MAX_ALPHA: f32 = 0.42;

/// Écart-type maximal du flou de transition, en fraction de la hauteur de sortie (≈ 13 px en
/// 1080p) : adoucit la transition sans jamais rendre l'image méconnaissable.
pub const TRANSITION_BLUR_SIGMA_FRACTION: f32 = 0.012;
/// Passes de boîte par axe : trois passes approchent une gaussienne.
const BLUR_PASSES: usize = 3;

/// Taille du titre de photo, en fraction de la hauteur de sortie (2,2 % : ≈ 24 px en 1080p ;
/// même valeur que le crédit photo de CPAL Video, contrat commun du 2026-12-11).
pub const PHOTO_TITLE_FONT_FRACTION: f32 = 0.022;
/// Distance horizontale entre l'encre du titre de photo et le bord gauche (coins de gauche) ou
/// droit (coins de droite) du cadre, en fraction de la hauteur de sortie (1,5 % : ≈ 16 px en
/// 1080p ; même règle que CPAL Video).
pub const PHOTO_TITLE_MARGIN_X_FRACTION: f32 = 0.015;

/// Page titre, en fraction de la hauteur de sortie (titre, auteur puis sous-titre facultatif,
/// centrés ; le bloc entier est centré verticalement).
const INTRO_TITLE_FONT_FRACTION: f32 = 0.065;
const INTRO_AUTHOR_FONT_FRACTION: f32 = 0.040;
const INTRO_SUBTITLE_FONT_FRACTION: f32 = 0.032;
const INTRO_GAP_FRACTION: f32 = 0.024;
/// Largeur maximale du texte, en fraction de la **largeur** de sortie.
const INTRO_TEXT_MAX_WIDTH_FRACTION: f32 = 0.84;

/// Coin du cadre où s'affiche le titre de chaque photo (réglage).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotoTitleCorner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl PhotoTitleCorner {
    fn is_right(self) -> bool {
        matches!(self, Self::TopRight | Self::BottomRight)
    }

    fn is_bottom(self) -> bool {
        matches!(self, Self::BottomLeft | Self::BottomRight)
    }
}

/// Ce qui est écrit sur la vidéo (identique pour l'aperçu et le rendu final). Les textes sont
/// normalisés en NFC à l'affichage ([`crate::text::nfc`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Overlays {
    /// Titre du diaporama (page titre, grand).
    pub slideshow_title: String,
    /// Auteur du diaporama (page titre, sous le titre).
    pub slideshow_author: String,
    /// Sous-titre facultatif de la page titre ; vide : non dessiné.
    #[serde(default)]
    pub subtitle: String,
    /// « Musique : Titre — Artiste », seulement si l'identification est confirmée.
    #[serde(default)]
    pub music_credit: Option<String>,
    /// Texte de la page de fin (jusqu'à [`END_MAX_LINES`] lignes) ; vide : pas de texte.
    #[serde(default)]
    pub end_text: String,
    /// Fond de toute la vidéo.
    #[serde(default)]
    pub background: Background,
    /// Afficher le titre de chaque photo dans la marge (jamais l'auteur) ; vrai par défaut.
    #[serde(default = "default_true")]
    pub show_photo_titles: bool,
    /// Coin du titre de photo ; haut à gauche par défaut.
    #[serde(default)]
    pub photo_title_corner: PhotoTitleCorner,
}

fn default_true() -> bool {
    true
}

impl Overlays {
    /// Titre affiché pour une photo : son titre (NFC, sans espaces de bord), `None` si les
    /// titres sont masqués ou si la photo n'en a pas (jamais le nom de fichier, jamais
    /// l'auteur). Source unique pour l'aperçu ([`FrameRenderer`]) et le rendu final.
    pub fn title_for(&self, title: Option<&str>) -> Option<String> {
        if !self.show_photo_titles {
            return None;
        }
        let title = crate::text::nfc(title?.trim());
        (!title.is_empty()).then_some(title)
    }
}

/// Colle `img` dans `frame` à `(x0, y0)`, en ignorant silencieusement ce qui dépasse.
fn paste(frame: &mut RgbImage, img: &RgbImage, x0: i32, y0: i32) {
    let (w, h) = img.dimensions();
    let (fw, fh) = frame.dimensions();
    for y in 0..h {
        let fy = y0 + y as i32;
        if fy < 0 || fy as u32 >= fh {
            continue;
        }
        for x in 0..w {
            let fx = x0 + x as i32;
            if fx < 0 || fx as u32 >= fw {
                continue;
            }
            frame.put_pixel(fx as u32, fy as u32, *img.get_pixel(x, y));
        }
    }
}

/// Mélange `color` à `alpha` sur un rectangle de `img` (coupé aux bords), pixel par pixel.
fn draw_translucent_rect(
    img: &mut RgbImage,
    x0: i32,
    y0: i32,
    w: u32,
    h: u32,
    color: [u8; 3],
    alpha: f32,
) {
    if alpha <= 0.0 || w == 0 || h == 0 {
        return;
    }
    let alpha = alpha.clamp(0.0, 1.0);
    let (width, height) = img.dimensions();
    let x_start = x0.max(0);
    let y_start = y0.max(0);
    let x_end = ((x0 + w as i32).min(width as i32)).max(x_start);
    let y_end = ((y0 + h as i32).min(height as i32)).max(y_start);
    for y in y_start..y_end {
        for x in x_start..x_end {
            let pixel = img.get_pixel_mut(x as u32, y as u32);
            for c in 0..3 {
                let bg = pixel[c] as f32;
                let fg = color[c] as f32;
                pixel[c] = (bg * (1.0 - alpha) + fg * alpha).round() as u8;
            }
        }
    }
}

/// Cadre translucide de `thickness` px **à l'intérieur** du rectangle `(x0, y0, w, h)`.
fn draw_translucent_frame(
    img: &mut RgbImage,
    (x0, y0, w, h): (i32, i32, u32, u32),
    thickness: u32,
    color: [u8; 3],
    alpha: f32,
) {
    let t = thickness.min(w / 2).min(h / 2);
    if t == 0 {
        return;
    }
    let inner_h = h - 2 * t;
    draw_translucent_rect(img, x0, y0, w, t, color, alpha);
    draw_translucent_rect(img, x0, y0 + (h - t) as i32, w, t, color, alpha);
    draw_translucent_rect(img, x0, y0 + t as i32, t, inner_h, color, alpha);
    draw_translucent_rect(
        img,
        x0 + (w - t) as i32,
        y0 + t as i32,
        t,
        inner_h,
        color,
        alpha,
    );
}

/// Fond noir : liseré blanc très discret autour de la photo (à la place de l'ombre portée).
fn draw_hairline(frame: &mut RgbImage, photo_x: i32, photo_y: i32, photo_w: u32, photo_h: u32) {
    let t = ((frame.height() as f32 * HAIRLINE_THICKNESS_FRACTION).round() as u32).max(1);
    draw_translucent_frame(
        frame,
        (
            photo_x - t as i32,
            photo_y - t as i32,
            photo_w + 2 * t,
            photo_h + 2 * t,
        ),
        t,
        [255, 255, 255],
        HAIRLINE_ALPHA,
    );
}

/// Dessine l'ombre portée (floutée, décalée bas-droite) de la photo placée en
/// `(photo_x, photo_y)` de taille `photo_w × photo_h`, directement sur `frame`.
fn draw_shadow(frame: &mut RgbImage, photo_x: i32, photo_y: i32, photo_w: u32, photo_h: u32) {
    if photo_w == 0 || photo_h == 0 {
        return;
    }
    let (width, height) = frame.dimensions();
    let h = height as f32;
    let dx = (h * SHADOW_OFFSET_X_FRACTION).round() as i32;
    let dy = (h * SHADOW_OFFSET_Y_FRACTION).round() as i32;
    let sigma = (h * SHADOW_BLUR_SIGMA_FRACTION).max(1.0);

    let mut mask = GrayImage::new(width, height);
    let x0 = (photo_x + dx).max(0) as u32;
    let y0 = (photo_y + dy).max(0) as u32;
    let x1 = ((photo_x + dx + photo_w as i32).max(0) as u32).min(width);
    let y1 = ((photo_y + dy + photo_h as i32).max(0) as u32).min(height);
    for y in y0..y1 {
        for x in x0..x1 {
            mask.put_pixel(x, y, Luma([255]));
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return;
    }

    let blurred = imageproc::filter::gaussian_blur_f32(&mask, sigma);

    for y in 0..height {
        for x in 0..width {
            let m = blurred.get_pixel(x, y)[0];
            if m == 0 {
                continue;
            }
            let alpha = (m as f32 / 255.0) * SHADOW_MAX_ALPHA;
            let pixel = frame.get_pixel_mut(x, y);
            for c in 0..3 {
                let bg = pixel[c] as f32;
                let fg = SHADOW_COLOR[c] as f32;
                pixel[c] = (bg * (1.0 - alpha) + fg * alpha).round() as u8;
            }
        }
    }
}

/// Titre ellipsé (« … ») pour qu'il tienne entre les deux marges horizontales d'une trame
/// `width × height`. À calculer **une fois par créneau** plutôt que par trame (M-5) : un titre
/// déjà ajusté est ensuite reconnu d'une seule mesure par [`draw_photo_title_on`].
pub fn fit_photo_title(title: &str, width: u32, height: u32) -> String {
    let h = height as f32;
    let font_size = h * PHOTO_TITLE_FONT_FRACTION;
    let margin_x = h * PHOTO_TITLE_MARGIN_X_FRACTION;
    let max_width = ((width as f32 - margin_x * 2.0).max(1.0)) as u32;
    crate::text::ellipsize(title, font_size, max_width)
}

/// Dessine le titre de la photo en haut à gauche (voir [`draw_photo_title_at`]).
pub fn draw_photo_title(frame: &mut RgbImage, title: &str, opacity: f32) {
    draw_photo_title_at(frame, title, opacity, PhotoTitleCorner::TopLeft);
}

/// Dessine le titre de la photo dans le coin `corner`, dans la marge (jamais sur la photo), à
/// l'opacité `opacity` (0..=1 ; rien n'est dessiné à 0), sur fond blanc (voir
/// [`draw_photo_title_on`]). Les coins de droite alignent le texte à droite. Appelée à la fois par
/// [`compose_slide_at`] (opacité 1) et, par trame plutôt que par diapositive, pendant un fondu
/// enchaîné — voir [`crossfade_title_opacities`], qui garantit qu'au plus un titre est visible
/// à la fois (sans quoi les titres des deux photos se superposaient et devenaient illisibles).
pub fn draw_photo_title_at(
    frame: &mut RgbImage,
    title: &str,
    opacity: f32,
    corner: PhotoTitleCorner,
) {
    draw_photo_title_on(frame, title, opacity, corner, Background::White);
}

/// Hauteur en pixels de la bande de marge où se pose le titre de photo, en haut (`0..bande`) comme
/// en bas (`hauteur − bande..hauteur`) : la plus petite marge verticale possible entre le cadre
/// et la photo, c.-à-d. celle d'une photo qui occupe toute la hauteur permise (90 %, arrondie
/// vers le haut comme dans [`compose_slide_on`] et [`FrameRenderer`]) : 54 px en 1080p, 27 px en
/// 540p. Toute photo laisse au moins cette marge ; le titre, centré dans cette bande, ne touche
/// donc **jamais** la photo, quel que soit son format, et ne dépend pas de la photo (il est
/// dessiné par trame, sans connaître sa géométrie). Une photo plus basse (portrait, panoramique)
/// laisse une marge plus haute, mais le titre reste à la même place, près du bord : la bande est
/// plafonnée à cette marge minimale (≈ 5 % de la hauteur).
pub fn photo_title_band(height: u32) -> u32 {
    let max_photo_h = (height as f32 * PHOTO_FRACTION).ceil() as u32;
    height.saturating_sub(max_photo_h) / 2
}

/// Comme [`draw_photo_title_at`] sur le fond `bg`. Texte **nu** (D-39 amendée le 2026-12-11) :
/// ni pastille, ni cartouche, ni liseré, ni ombre ; foncé sur fond blanc, blanc sur fond noir.
/// Taille [`PHOTO_TITLE_FONT_FRACTION`] ; ligne de texte centrée verticalement dans la bande de
/// marge ([`photo_title_band`]) du haut ou du bas ; encre à [`PHOTO_TITLE_MARGIN_X_FRACTION`] du
/// bord gauche ou droit ; titre trop long tronqué par « … » pour tenir entre les deux marges
/// horizontales. Les coins du bas posent le texte sur l'ombre portée claire, jamais sur la photo.
pub fn draw_photo_title_on(
    frame: &mut RgbImage,
    title: &str,
    opacity: f32,
    corner: PhotoTitleCorner,
    bg: Background,
) {
    if opacity <= 0.0 {
        return;
    }
    let (width, height) = frame.dimensions();
    let h = height as f32;
    let font_size = h * PHOTO_TITLE_FONT_FRACTION;
    let margin_x = h * PHOTO_TITLE_MARGIN_X_FRACTION;
    // Ellipsé une fois par créneau au rendu (voir [`fit_photo_title`]) : ici, une seule mesure.
    let text = fit_photo_title(title, width, height);
    let (text_w, _) = crate::text::measure(&text, font_size);
    let x = if corner.is_right() {
        (width as f32 - margin_x - text_w as f32).round() as i32
    } else {
        margin_x.round() as i32
    };
    // Ligne (ascendante + descendante, indépendante du texte) centrée dans la bande : la ligne
    // de base ne bouge pas d'un titre à l'autre.
    let band = photo_title_band(height) as f32;
    let (ascent, descent) = crate::text::line_metrics(font_size);
    let band_top = if corner.is_bottom() { h - band } else { 0.0 };
    let line_top = (band_top + (band - (ascent + descent)) / 2.0).round();
    crate::text::draw_in_line(frame, &text, x, line_top, font_size, bg.text(), opacity);
}

/// Opacités des titres de photo des créneaux `from`/`to` pendant un fondu enchaîné de poids
/// `alpha` (voir [`crate::timeline::FrameContent::Fade`]) : décroissance linéaire du titre
/// `from` de 1 à 0 sur `alpha ∈ [0, 0,5]`, puis croissance linéaire du titre `to` de 0 à 1 sur
/// `alpha ∈ [0,5, 1]`. **Jamais les deux à la fois** (l'un des deux est toujours nul), pour que
/// les deux titres ne se superposent jamais et restent lisibles pendant le fondu.
pub fn crossfade_title_opacities(alpha: f32) -> (f32, f32) {
    let from = (1.0 - 2.0 * alpha).max(0.0);
    let to = (2.0 * alpha - 1.0).max(0.0);
    (from, to)
}

/// Intensité 0..=1 du flou pendant un fondu enchaîné de poids `alpha` : nulle aux extrémités,
/// maximale au milieu (`sin(π·alpha)`) — la photo sortante se floute, l'entrante se précise.
pub fn crossfade_blur_strength(alpha: f32) -> f32 {
    (std::f32::consts::PI * alpha.clamp(0.0, 1.0))
        .sin()
        .max(0.0)
}

/// Trame de fondu enchaîné flou entre les diapositives `a` et `b` (sans superpositions) : mélange
/// adouci (`smoothstep`, la photo entrante prend le relais au plus fort du flou), puis flou
/// d'intensité [`crossfade_blur_strength`]. Mélange et flou sont des moyennes pondérées : aucune
/// valeur ne sort de l'intervalle des deux images (ni flash ni trame sombre).
pub fn crossfade_into(a: &RgbImage, b: &RgbImage, alpha: f32, out: &mut RgbImage) {
    let a2 = alpha.clamp(0.0, 1.0);
    blend_into(a, b, a2 * a2 * (3.0 - 2.0 * a2), out);
    transition_blur(out, crossfade_blur_strength(alpha));
}

/// Apparition (ou disparition) depuis le fond blanc, du flou vers la netteté : `img` flouté
/// d'intensité `1 − opacity`, puis mélangé au blanc à l'opacité `opacity`. Page de présentation
/// ([`crate::timeline::intro_card_opacity`]) et première photo
/// ([`crate::timeline::Timeline::entry_opacity`]).
pub fn reveal_from_white(img: &RgbImage, opacity: f32) -> RgbImage {
    reveal_from_background(img, opacity, Background::White)
}

/// Comme [`reveal_from_white`], depuis le fond `bg` (« depuis le fond », D-39).
pub fn reveal_from_background(img: &RgbImage, opacity: f32, bg: Background) -> RgbImage {
    let opacity = opacity.clamp(0.0, 1.0);
    let mut out = img.clone();
    transition_blur(&mut out, 1.0 - opacity);
    let alpha = (opacity * 255.0).round() as u32;
    let color = bg.color();
    for (i, v) in out.iter_mut().enumerate() {
        *v = ((color[i % 3] as u32 * (255 - alpha) + *v as u32 * alpha + 127) / 255) as u8;
    }
    out
}

/// Flou de transition d'intensité `strength` ∈ [0, 1], en place (0 : image inchangée).
/// L'écart-type est proportionnel à la hauteur : l'aperçu 540p reste identique au rendu à
/// l'échelle près ; cadrage et proportions ne changent pas.
pub fn transition_blur(img: &mut RgbImage, strength: f32) {
    let sigma = strength.clamp(0.0, 1.0) * img.height() as f32 * TRANSITION_BLUR_SIGMA_FRACTION;
    blur_in_place(img, sigma);
}

/// Flou quasi gaussien d'écart-type `sigma` (pixels), en place : `BLUR_PASSES` passes de boîte
/// « étendue » par axe (Gwosdek et al., 2011), dont les poids fractionnaires aux extrémités
/// rendent l'écart-type continu — une boîte entière progresserait par paliers visibles d'une
/// trame à l'autre. Bords : pixel le plus proche répété (le fond blanc reste blanc).
fn blur_in_place(img: &mut RgbImage, sigma: f32) {
    if sigma < 0.05 {
        return;
    }
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return;
    }
    // Variance par passe v ; rayon entier r tel que la boîte r(r+1)/3 <= v, poids d'extrémité a.
    let v = sigma * sigma / BLUR_PASSES as f32;
    let r = (((12.0 * v + 1.0).sqrt() - 1.0) / 2.0).floor().max(0.0) as usize;
    let rf = r as f32;
    let a = ((2.0 * rf + 1.0) * (v - rf * (rf + 1.0) / 3.0) / (2.0 * ((rf + 1.0).powi(2) - v)))
        .clamp(0.0, 1.0);

    let raw: &mut [u8] = img;
    let mut line = Vec::with_capacity(w.max(h));
    let mut tmp = Vec::with_capacity(w.max(h));
    let mut filter = |raw: &mut [u8], len: usize, index: &dyn Fn(usize) -> usize| {
        line.clear();
        line.extend((0..len).map(|i| raw[index(i)] as f32));
        for _ in 0..BLUR_PASSES {
            box_pass(&line, &mut tmp, r, a);
            std::mem::swap(&mut line, &mut tmp);
        }
        for (i, &v) in line.iter().enumerate() {
            raw[index(i)] = v.round().clamp(0.0, 255.0) as u8;
        }
    };
    for y in 0..h {
        for c in 0..3 {
            filter(raw, w, &|x| (y * w + x) * 3 + c);
        }
    }
    for x in 0..w {
        for c in 0..3 {
            filter(raw, h, &|y| (y * w + x) * 3 + c);
        }
    }
}

/// Une passe de boîte étendue : poids 1 sur `[i − r, i + r]`, `a` sur `i ± (r + 1)`, normalisés.
fn box_pass(src: &[f32], dst: &mut Vec<f32>, r: usize, a: f32) {
    let n = src.len() as isize;
    let r = r as isize;
    let at = |i: isize| src[i.clamp(0, n - 1) as usize];
    let norm = 1.0 / (2.0 * r as f32 + 1.0 + 2.0 * a);
    let mut sum: f32 = (-r..=r).map(at).sum();
    dst.clear();
    for i in 0..n {
        dst.push((sum + a * (at(i - r - 1) + at(i + r + 1))) * norm);
        sum += at(i + r + 1) - at(i - r);
    }
}

/// Diapositive complète d'une photo : fond blanc, ombre portée, photo centrée dans 90 % du
/// cadre (réduction uniforme ; agrandissement permis jusqu'à 1,25× la source au plus), titre
/// en haut à gauche si `title` est fourni. `photo` est déjà orientée.
pub fn compose_slide(photo: &RgbImage, title: Option<&str>, width: u32, height: u32) -> RgbImage {
    compose_slide_at(photo, title, PhotoTitleCorner::TopLeft, width, height)
}

/// Comme [`compose_slide`], avec le titre dans le coin `corner`.
pub fn compose_slide_at(
    photo: &RgbImage,
    title: Option<&str>,
    corner: PhotoTitleCorner,
    width: u32,
    height: u32,
) -> RgbImage {
    compose_slide_on(photo, title, corner, width, height, Background::White)
}

/// Comme [`compose_slide_at`] sur le fond `bg` : ombre portée sur blanc, liseré blanc discret
/// sur noir (aucune ombre).
pub fn compose_slide_on(
    photo: &RgbImage,
    title: Option<&str>,
    corner: PhotoTitleCorner,
    width: u32,
    height: u32,
    bg: Background,
) -> RgbImage {
    let mut frame = RgbImage::from_pixel(width, height, Rgb(bg.color()));

    let (pw, ph) = photo.dimensions();
    if let Some((x0, y0, tw, th)) = photo_rect(pw, ph, width, height) {
        if bg.is_black() {
            draw_hairline(&mut frame, x0, y0, tw, th);
        } else {
            draw_shadow(&mut frame, x0, y0, tw, th);
        }

        let resized = if (tw, th) == (pw, ph) {
            photo.clone()
        } else {
            let mut dst = RgbImage::new(tw, th);
            let mut resizer = fast_image_resize::Resizer::new();
            resizer
                .resize(photo, &mut dst, None::<&fast_image_resize::ResizeOptions>)
                .expect("redimensionnement de la photo");
            dst
        };

        paste(&mut frame, &resized, x0, y0);
    }

    if let Some(title) = title {
        draw_photo_title_on(&mut frame, title, 1.0, corner, bg);
    }

    frame
}

/// Emplacement `(x0, y0, largeur, hauteur)` d'une photo de `pw × ph` dans un cadre de
/// `width × height` : échelle uniforme pour tenir dans [`PHOTO_FRACTION`] du cadre (au plus
/// [`MAX_UPSCALE`] fois la source), centrée. `None` si une dimension est nulle.
pub fn photo_rect(pw: u32, ph: u32, width: u32, height: u32) -> Option<(i32, i32, u32, u32)> {
    if pw == 0 || ph == 0 || width == 0 || height == 0 {
        return None;
    }
    let max_w = width as f32 * PHOTO_FRACTION;
    let max_h = height as f32 * PHOTO_FRACTION;
    let fit_scale = (max_w / pw as f32).min(max_h / ph as f32);
    let scale = fit_scale.min(MAX_UPSCALE);
    let tw = ((pw as f32 * scale).round() as u32).max(1);
    let th = ((ph as f32 * scale).round() as u32).max(1);
    let x0 = (width as i32 - tw as i32) / 2;
    let y0 = (height as i32 - th as i32) / 2;
    Some((x0, y0, tw, th))
}

/// `out = a × (1 − alpha) + b × alpha`, pixel par pixel (tampons de même taille).
pub fn blend_into(a: &RgbImage, b: &RgbImage, alpha: f32, out: &mut RgbImage) {
    debug_assert_eq!(
        a.dimensions(),
        b.dimensions(),
        "blend_into : dimensions différentes (a, b)"
    );
    debug_assert_eq!(
        a.dimensions(),
        out.dimensions(),
        "blend_into : dimensions différentes (a, out)"
    );

    let alpha_u16 = (alpha.clamp(0.0, 1.0) * 255.0).round() as u16;
    let inv_u16 = 255 - alpha_u16;
    let a_raw = a.as_raw();
    let b_raw = b.as_raw();

    for (o, (&av, &bv)) in out.iter_mut().zip(a_raw.iter().zip(b_raw.iter())) {
        let v = (av as u32 * inv_u16 as u32 + bv as u32 * alpha_u16 as u32 + 127) / 255;
        *o = v as u8;
    }
}

/// Page titre (pleine opacité) : fond blanc, **titre** du diaporama (grand), un **filet**, **auteur**
/// dessous (pas de filet sans auteur), puis **sous-titre** facultatif (vide : non dessiné) ; texte foncé, centré horizontalement, le
/// bloc étant centré verticalement. Textes normalisés en NFC. Apparition et disparition depuis
/// le blanc, du flou vers la netteté ([`reveal_from_white`]), voir
/// [`crate::timeline::IntroSpec::card_opacity`].
pub fn compose_intro_card(
    title: &str,
    author: &str,
    subtitle: &str,
    width: u32,
    height: u32,
) -> RgbImage {
    compose_intro_card_on(title, author, subtitle, width, height, Background::White)
}

/// Comme [`compose_intro_card`] sur le fond `bg` (texte blanc sur noir).
pub fn compose_intro_card_on(
    title: &str,
    author: &str,
    subtitle: &str,
    width: u32,
    height: u32,
    bg: Background,
) -> RgbImage {
    let mut frame = RgbImage::from_pixel(width, height, Rgb(bg.color()));
    let h = height as f32;
    let max_text_width = ((width as f32 * INTRO_TEXT_MAX_WIDTH_FRACTION).max(1.0)) as u32;

    // (texte, taille de police, couleur), dans l'ordre d'affichage ; les textes vides sont omis.
    let entries = [
        (title, INTRO_TITLE_FONT_FRACTION, bg.text()),
        (author, INTRO_AUTHOR_FONT_FRACTION, bg.text()),
        (subtitle, INTRO_SUBTITLE_FONT_FRACTION, bg.subtle_text()),
    ];
    enum Line {
        Text {
            text: String,
            font: f32,
            color: [u8; 3],
            w: u32,
            h: u32,
        },
        Rule {
            w: u32,
            h: u32,
        },
    }
    let line_h = |l: &Line| match l {
        Line::Text { h, .. } | Line::Rule { h, .. } => *h,
    };
    let mut lines: Vec<Line> = Vec::new();
    for (i, (text, fraction, color)) in entries.into_iter().enumerate() {
        let font = h * fraction;
        let text = crate::text::ellipsize(&crate::text::nfc(text.trim()), font, max_text_width);
        let (w, lh) = crate::text::measure(&text, font);
        if lh > 0 {
            // Filet entre le titre et l'auteur (seulement si les deux sont présents).
            if i == 1 && !lines.is_empty() {
                let (rw, rh) = rule_size(width, height);
                lines.push(Line::Rule { w: rw, h: rh });
            }
            lines.push(Line::Text {
                text,
                font,
                color,
                w,
                h: lh,
            });
        }
    }
    let gap = h * INTRO_GAP_FRACTION;
    let total_h: f32 = lines.iter().map(|l| line_h(l) as f32).sum::<f32>()
        + gap * lines.len().saturating_sub(1) as f32;

    let mut y = (h - total_h) / 2.0;
    for line in &lines {
        match line {
            Line::Text {
                text,
                font,
                color,
                w,
                ..
            } => {
                let x = ((width as f32 - *w as f32) / 2.0).round() as i32;
                crate::text::draw(&mut frame, text, x, y.round() as i32, *font, *color, 1.0);
            }
            Line::Rule { w, h: rh } => {
                draw_rule(&mut frame, width, y.round() as i32, *w, *rh, bg);
            }
        }
        y += line_h(line) as f32 + gap;
    }
    frame
}

/// Trame `frame` de l'ouverture (fond, page titre `card` en fondu flou, fond) dans `out`
/// (RGB24, mêmes dimensions que `card`), selon `intro`, sur fond blanc.
pub fn render_intro_frame_into(
    card: &RgbImage,
    intro: &crate::timeline::IntroSpec,
    frame: u64,
    fps: u32,
    out: &mut [u8],
) {
    render_intro_frame_on(card, intro, frame, fps, Background::White, out);
}

/// Comme [`render_intro_frame_into`] sur le fond `bg`.
pub fn render_intro_frame_on(
    card: &RgbImage,
    intro: &crate::timeline::IntroSpec,
    frame: u64,
    fps: u32,
    bg: Background,
    out: &mut [u8],
) {
    render_card_into(card, intro.card_opacity(frame, fps), bg, out);
}

/// Page plein cadre à l'opacité `opacity` depuis le fond ([`reveal_from_background`]) dans `out`.
fn render_card_into(card: &RgbImage, opacity: f32, bg: Background, out: &mut [u8]) {
    if opacity >= 1.0 {
        out.copy_from_slice(card.as_raw());
    } else if opacity <= 0.0 {
        fill_background(out, bg);
    } else {
        out.copy_from_slice(reveal_from_background(card, opacity, bg).as_raw());
    }
}

/// Remplit `out` (RGB24) du fond `bg`.
fn fill_background(out: &mut [u8], bg: Background) {
    let color = bg.color();
    if color[0] == color[1] && color[1] == color[2] {
        out.fill(color[0]);
    } else {
        for px in out.as_chunks_mut::<3>().0 {
            *px = color;
        }
    }
}

/// Nombre de lignes de texte au plus sur la page de fin, et longueur maximale du texte (D-38).
pub const END_MAX_LINES: usize = 3;
pub const END_MAX_CHARS: usize = 120;

/// Typographie de la page de fin : celle de la page titre (même fonte, centrée, bloc centré
/// verticalement) ; filet seulement si texte et crédit sont tous deux présents.
const END_TEXT_FONT_FRACTION: f32 = 0.047;
const END_LINE_GAP_FRACTION: f32 = 0.012;
const END_CREDIT_FONT_FRACTION: f32 = 0.028;
/// Filet : largeur (fraction de la largeur de sortie), épaisseur (fraction de la hauteur).
const END_RULE_WIDTH_FRACTION: f32 = 0.10;
const END_RULE_THICKNESS_FRACTION: f32 = 0.005;

/// Dimensions du filet (pages titre et de fin) pour une sortie `width` × `height`.
fn rule_size(width: u32, height: u32) -> (u32, u32) {
    (
        (width as f32 * END_RULE_WIDTH_FRACTION).round() as u32,
        ((height as f32 * END_RULE_THICKNESS_FRACTION).round() as u32).max(2),
    )
}

/// Dessine le filet centré horizontalement, à l'ordonnée `y`.
fn draw_rule(frame: &mut RgbImage, width: u32, y: i32, w: u32, h: u32, bg: Background) {
    let x = ((width as f32 - w as f32) / 2.0).round() as i32;
    draw_translucent_rect(frame, x, y, w, h, bg.rule(), 1.0);
}

/// Lignes du texte de la page de fin : NFC, lignes vides retirées, [`END_MAX_LINES`] au plus.
pub fn end_text_lines(text: &str) -> Vec<String> {
    crate::text::nfc(text)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(END_MAX_LINES)
        .map(str::to_string)
        .collect()
}

/// Page de fin (pleine opacité) : texte du membre, centré, puis, après un filet, le crédit
/// musical (déjà complet : « Musique : Titre — Artiste »). `None` si ni texte ni crédit.
pub fn compose_end_page(
    text: &str,
    credit: Option<&str>,
    bg: Background,
    width: u32,
    height: u32,
) -> Option<RgbImage> {
    let lines = end_text_lines(text);
    let credit = credit
        .map(|c| crate::text::nfc(c.trim()))
        .filter(|c| !c.is_empty());
    if lines.is_empty() && credit.is_none() {
        return None;
    }
    let mut frame = RgbImage::from_pixel(width, height, Rgb(bg.color()));
    let h = height as f32;
    let max_text_width = ((width as f32 * INTRO_TEXT_MAX_WIDTH_FRACTION).max(1.0)) as u32;

    enum Item {
        Text {
            text: String,
            font: f32,
            color: [u8; 3],
            w: u32,
            h: u32,
        },
        Rule {
            w: u32,
            h: u32,
        },
    }
    let measure = |text: &str, fraction: f32, color: [u8; 3]| {
        let font = h * fraction;
        let text = crate::text::ellipsize(text, font, max_text_width);
        let (w, lh) = crate::text::measure(&text, font);
        Item::Text {
            text,
            font,
            color,
            w,
            h: lh,
        }
    };
    // (élément, espace avant lui)
    let mut items: Vec<(Item, f32)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let gap = if i == 0 {
            0.0
        } else {
            h * END_LINE_GAP_FRACTION
        };
        items.push((measure(line, END_TEXT_FONT_FRACTION, bg.text()), gap));
    }
    if let Some(credit) = &credit {
        let gap = h * INTRO_GAP_FRACTION;
        if !lines.is_empty() {
            let (rw, rh) = rule_size(width, height);
            let rule = Item::Rule { w: rw, h: rh };
            items.push((rule, gap));
        }
        items.push((
            measure(credit, END_CREDIT_FONT_FRACTION, bg.subtle_text()),
            gap,
        ));
    }
    let item_h = |item: &Item| match item {
        Item::Text { h, .. } | Item::Rule { h, .. } => *h as f32,
    };
    let total_h: f32 = items.iter().map(|(it, gap)| item_h(it) + gap).sum();
    let mut y = (h - total_h) / 2.0;
    for (item, gap) in &items {
        y += gap;
        match item {
            Item::Text {
                text,
                font,
                color,
                w,
                h: lh,
            } => {
                let x = ((width as f32 - *w as f32) / 2.0).round() as i32;
                crate::text::draw(&mut frame, text, x, y.round() as i32, *font, *color, 1.0);
                y += *lh as f32;
            }
            Item::Rule { w, h: rh } => {
                draw_rule(&mut frame, width, y.round() as i32, *w, *rh, bg);
                y += *rh as f32;
            }
        }
    }
    Some(frame)
}

/// Pages de la clôture, composées une fois par rendu (pas de logo).
pub struct OutroCards {
    /// `None` sans texte ni crédit : l'écran reste au fond pendant la clôture.
    pub page: Option<RgbImage>,
    pub background: Background,
}

impl OutroCards {
    pub fn new(
        end_text: &str,
        music_credit: Option<&str>,
        background: Background,
        width: u32,
        height: u32,
    ) -> Self {
        Self {
            page: compose_end_page(end_text, music_credit, background, width, height),
            background,
        }
    }
}

/// Trame `frame` de la clôture (fond, page de fin en fondu flou, fond) dans `out` (RGB24),
/// selon `outro` ([`crate::timeline::OutroSpec::page_opacity`]).
pub fn render_outro_frame_into(
    cards: &OutroCards,
    outro: &crate::timeline::OutroSpec,
    frame: u64,
    fps: u32,
    out: &mut [u8],
) {
    match (&cards.page, outro.page_opacity(frame, fps)) {
        (Some(card), opacity) if opacity > 0.0 => {
            render_card_into(card, opacity, cards.background, out)
        }
        _ => fill_background(out, cards.background),
    }
}

/// Produit les trames d'une vidéo. Ne garde en mémoire que les diapositives utiles à la trame
/// courante (accès séquentiel), pour borner la mémoire quel que soit le nombre de photos.
pub struct FrameRenderer {
    photos: Vec<crate::photos::PhotoItem>,
    timeline: crate::timeline::Timeline,
    overlays: Overlays,
    width: u32,
    height: u32,
    /// Taille cible exacte (90 % du cadre) passée à `photos::load_oriented`, calculée une fois.
    target_w: u32,
    target_h: u32,
    /// Diapositives déjà composées (photo + ombre, sans titre), indexées par créneau (`Slot`).
    cache: HashMap<usize, RgbImage>,
}

impl FrameRenderer {
    /// `photos` : dans l'ordre de la vidéo ; `timeline.slots[i].photo_index` y fait référence.
    pub fn new(
        photos: Vec<crate::photos::PhotoItem>,
        timeline: crate::timeline::Timeline,
        overlays: Overlays,
        width: u32,
        height: u32,
    ) -> Self {
        let target_w = ((width as f32) * PHOTO_FRACTION).ceil().max(1.0) as u32;
        let target_h = ((height as f32) * PHOTO_FRACTION).ceil().max(1.0) as u32;
        Self {
            photos,
            timeline,
            overlays,
            width,
            height,
            target_w,
            target_h,
            cache: HashMap::with_capacity(2),
        }
    }

    /// Diapositive composée **sans** titre de photo : le titre est dessiné par trame dans
    /// [`Self::render_image`] (pas par diapositive), pour qu'il ne se superpose jamais à celui
    /// de la photo voisine pendant un fondu enchaîné (voir [`crossfade_title_opacities`]).
    fn slide(&mut self, slot_index: usize) -> Result<&RgbImage, crate::photos::PhotosError> {
        if !self.cache.contains_key(&slot_index) {
            let slot = self.timeline.slots.get(slot_index).ok_or_else(|| {
                crate::photos::PhotosError::Decode(format!("créneau hors limites : {slot_index}"))
            })?;
            let item = self.photos.get(slot.photo_index).ok_or_else(|| {
                crate::photos::PhotosError::Decode(format!(
                    "indice de photo hors limites : {}",
                    slot.photo_index
                ))
            })?;
            let img = crate::photos::load_oriented(item, self.target_w, self.target_h)?;
            let slide = compose_slide_on(
                &img,
                None,
                PhotoTitleCorner::TopLeft,
                self.width,
                self.height,
                self.overlays.background,
            );
            self.cache.insert(slot_index, slide);
        }
        Ok(self.cache.get(&slot_index).expect("insérée ci-dessus"))
    }

    /// Titre affiché pour le créneau `slot_index` (voir [`Overlays::title_for`]).
    fn title_for_slot(&self, slot_index: usize) -> Option<String> {
        let slot = self.timeline.slots.get(slot_index)?;
        let item = self.photos.get(slot.photo_index)?;
        self.overlays.title_for(item.title.as_deref())
    }

    fn evict_except(&mut self, keep: &[usize]) {
        self.cache.retain(|k, _| keep.contains(k));
    }

    /// Rend la trame `frame` dans `out` (RGB24, `width × height × 3` octets).
    pub fn render_frame(
        &mut self,
        frame: u64,
        out: &mut [u8],
    ) -> Result<(), crate::photos::PhotosError> {
        let img = self.render_image(frame)?;
        out.copy_from_slice(img.as_raw());
        Ok(())
    }

    /// Rend une trame isolée du diaporama en image (vignettes du storyboard). L'ouverture
    /// (écrans de fond et page titre) et la clôture (page de fin) n'en font
    /// pas partie : voir [`compose_intro_card_on`] et [`OutroCards`].
    pub fn render_image(&mut self, frame: u64) -> Result<RgbImage, crate::photos::PhotosError> {
        let content = self.timeline.frame_at(frame);
        let reveal_opacity = self.timeline.reveal_opacity(frame);
        let mut composed = match content {
            FrameContent::Single { slot } if reveal_opacity < 1.0 => {
                let bg = self.overlays.background;
                reveal_from_background(self.slide(slot)?, reveal_opacity, bg)
            }
            FrameContent::Single { slot } => self.slide(slot)?.clone(),
            FrameContent::Fade { from, to, alpha } => {
                let a = self.slide(from)?.clone();
                let b = self.slide(to)?.clone();
                let mut blended = RgbImage::new(self.width, self.height);
                crossfade_into(&a, &b, alpha, &mut blended);
                blended
            }
        };

        match content {
            FrameContent::Single { slot } => self.evict_except(&[slot]),
            FrameContent::Fade { from, to, .. } => self.evict_except(&[from, to]),
        }

        // Titre de photo, dessiné par trame plutôt que par diapositive : jamais deux titres
        // visibles en même temps pendant un fondu enchaîné.
        let corner = self.overlays.photo_title_corner;
        let bg = self.overlays.background;
        match content {
            FrameContent::Single { slot } => {
                if let Some(title) = self.title_for_slot(slot) {
                    draw_photo_title_on(&mut composed, &title, reveal_opacity, corner, bg);
                }
            }
            FrameContent::Fade { from, to, alpha } => {
                let (from_opacity, to_opacity) = crossfade_title_opacities(alpha);
                if let Some(title) = self.title_for_slot(from) {
                    draw_photo_title_on(&mut composed, &title, from_opacity, corner, bg);
                }
                if let Some(title) = self.title_for_slot(to) {
                    draw_photo_title_on(&mut composed, &title, to_opacity, corner, bg);
                }
            }
        }

        Ok(composed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;

    fn solid(width: u32, height: u32, color: [u8; 3]) -> RgbImage {
        RgbImage::from_pixel(width, height, Rgb(color))
    }

    /// Jamais les deux titres visibles à la fois pendant un fondu : exactement l'un des deux
    /// est nul à chaque `alpha`, transition nette à `alpha = 0,5`.
    #[test]
    fn crossfade_title_opacities_never_both_positive() {
        for i in 0..=100 {
            let alpha = i as f32 / 100.0;
            let (from_op, to_op) = crossfade_title_opacities(alpha);
            assert!(
                (0.0..=1.0).contains(&from_op),
                "from hors bornes à alpha={alpha} : {from_op}"
            );
            assert!(
                (0.0..=1.0).contains(&to_op),
                "to hors bornes à alpha={alpha} : {to_op}"
            );
            assert!(
                from_op == 0.0 || to_op == 0.0,
                "les deux titres sont visibles à alpha={alpha} : from={from_op}, to={to_op}"
            );
        }
    }

    #[test]
    fn crossfade_title_opacities_boundary_values() {
        assert_eq!(crossfade_title_opacities(0.0), (1.0, 0.0));
        assert_eq!(crossfade_title_opacities(1.0), (0.0, 1.0));
        assert_eq!(crossfade_title_opacities(0.5), (0.0, 0.0));

        let (from_op, to_op) = crossfade_title_opacities(0.3);
        assert!(
            (from_op - 0.4).abs() < 1e-6,
            "from attendu 0,4, obtenu {from_op}"
        );
        assert_eq!(to_op, 0.0);

        let (from_op, to_op) = crossfade_title_opacities(0.7);
        assert_eq!(from_op, 0.0);
        assert!((to_op - 0.4).abs() < 1e-6, "to attendu 0,4, obtenu {to_op}");
    }

    #[test]
    fn compose_slide_has_white_corners() {
        let photo = solid(800, 450, [10, 20, 200]);
        let frame = compose_slide(&photo, None, 1920, 1080);
        assert_eq!(*frame.get_pixel(0, 0), Rgb(BACKGROUND));
        assert_eq!(*frame.get_pixel(1919, 0), Rgb(BACKGROUND));
        assert_eq!(*frame.get_pixel(0, 1079), Rgb(BACKGROUND));
        assert_eq!(*frame.get_pixel(1919, 1079), Rgb(BACKGROUND));
    }

    #[test]
    fn compose_slide_fits_photo_within_90_percent() {
        // Photo de même ratio que le cadre (16:9) : doit occuper exactement 90 % en largeur et
        // hauteur, centrée (marge de 5 % de chaque côté).
        let photo = solid(1600, 900, [0, 0, 0]);
        let frame = compose_slide(&photo, None, 1920, 1080);
        let expected_margin_x = (1920.0f32 * 0.05).round() as u32;
        let expected_margin_y = (1080.0f32 * 0.05).round() as u32;

        // Le pixel juste à l'intérieur de la marge attendue doit être noir (photo). À 10 px à
        // l'extérieur (hors de la zone de flou de l'ombre, qui bave légèrement sur quelques
        // pixels de part et d'autre du bord de la photo), le fond doit être blanc pur.
        assert_eq!(*frame.get_pixel(expected_margin_x + 2, 540), Rgb([0, 0, 0]));
        assert_eq!(
            *frame.get_pixel(expected_margin_x.saturating_sub(10), 540),
            Rgb(BACKGROUND)
        );
        assert_eq!(*frame.get_pixel(960, expected_margin_y + 2), Rgb([0, 0, 0]));
        assert_eq!(
            *frame.get_pixel(960, expected_margin_y.saturating_sub(10)),
            Rgb(BACKGROUND)
        );
    }

    #[test]
    fn compose_slide_draws_shadow_near_bottom_right_of_photo() {
        let photo = solid(1600, 900, [0, 0, 0]);
        let frame = compose_slide(&photo, None, 1920, 1080);
        // Juste en dessous du bord bas de la photo (marge basse ≈ 5 % = 54 px), légèrement
        // décalé vers la droite : la zone doit être assombrie par l'ombre (pas blanche pure).
        let y = 1080 - 40; // dans la bande d'ombre, sous la photo
        let x = 960 + 200;
        let pixel = frame.get_pixel(x, y);
        assert!(
            pixel[0] < 255 || pixel[1] < 255 || pixel[2] < 255,
            "pixel attendu assombri par l'ombre, obtenu {pixel:?}"
        );
    }

    #[test]
    fn compose_slide_draws_title_top_left_when_provided() {
        let photo = solid(1600, 900, [0, 0, 0]);
        let with_title = compose_slide(&photo, Some("Aurore"), 1920, 1080);
        let without_title = compose_slide(&photo, None, 1920, 1080);
        // Dans la marge haute (bande blanche au-dessus de la photo), le rendu avec titre doit
        // différer du rendu sans titre (présence d'encre).
        let region_with = with_title.view(0, 0, 400, 120).to_image();
        let region_without = without_title.view(0, 0, 400, 120).to_image();
        assert_ne!(region_with, region_without);
    }

    #[test]
    fn compose_slide_without_title_leaves_margin_white() {
        let photo = solid(1600, 900, [0, 0, 0]);
        let frame = compose_slide(&photo, None, 1920, 1080);
        for x in (0..400).step_by(20) {
            assert_eq!(*frame.get_pixel(x, 10), Rgb(BACKGROUND));
        }
    }

    #[test]
    fn blend_into_at_alpha_zero_returns_a() {
        let a = solid(10, 10, [10, 20, 30]);
        let b = solid(10, 10, [200, 210, 220]);
        let mut out = RgbImage::new(10, 10);
        blend_into(&a, &b, 0.0, &mut out);
        assert_eq!(out, a);
    }

    #[test]
    fn blend_into_at_alpha_one_returns_b() {
        let a = solid(10, 10, [10, 20, 30]);
        let b = solid(10, 10, [200, 210, 220]);
        let mut out = RgbImage::new(10, 10);
        blend_into(&a, &b, 1.0, &mut out);
        assert_eq!(out, b);
    }

    #[test]
    fn blend_into_at_half_is_midpoint() {
        let a = solid(4, 4, [0, 0, 0]);
        let b = solid(4, 4, [200, 200, 200]);
        let mut out = RgbImage::new(4, 4);
        blend_into(&a, &b, 0.5, &mut out);
        let pixel = out.get_pixel(0, 0);
        // (0*128 + 200*127 + 127) / 255 ≈ 100 (alpha_u16 arrondi à 128)
        assert!(
            (95..=105).contains(&pixel[0]),
            "valeur médiane attendue, obtenu {pixel:?}"
        );
    }

    /// Image de test : moitié gauche noire, moitié droite blanche (un bord net vertical).
    fn edge(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, _| {
            if x < width / 2 {
                Rgb([0, 0, 0])
            } else {
                Rgb([255, 255, 255])
            }
        })
    }

    /// Largeur (en pixels) de la rampe de gris autour du bord : mesure de l'intensité du flou.
    fn ramp_width(img: &RgbImage) -> usize {
        let y = img.height() / 2;
        (0..img.width())
            .filter(|&x| (5..250).contains(&img.get_pixel(x, y)[0]))
            .count()
    }

    #[test]
    fn transition_blur_at_zero_strength_is_identity() {
        let mut img = edge(320, 180);
        let before = img.clone();
        transition_blur(&mut img, 0.0);
        assert_eq!(img, before);
    }

    /// Image uniforme : le flou ne change rien (pas d'assombrissement aux bords, fond blanc intact).
    #[test]
    fn transition_blur_keeps_uniform_images_unchanged() {
        for color in [BACKGROUND, [10, 120, 230]] {
            let mut img = solid(320, 180, color);
            transition_blur(&mut img, 1.0);
            assert!(img.pixels().all(|p| p.0 == color), "{color:?}");
        }
    }

    /// Le flou s'élargit continûment avec l'intensité (pas de paliers) et reste proportionnel à
    /// la hauteur : à 1080p, l'écart-type maximal vaut ≈ 13 px.
    #[test]
    fn transition_blur_grows_smoothly_with_strength() {
        let mut previous = 0;
        for i in 1..=10 {
            let mut img = edge(1920, 1080);
            transition_blur(&mut img, i as f32 / 10.0);
            let w = ramp_width(&img);
            assert!(w >= previous, "rampe {w} < {previous} à {i}/10");
            previous = w;
        }
        // Gaussienne σ ≈ 13 px : rampe 5..250 d'environ ±2,6 σ.
        assert!((50..90).contains(&previous), "rampe maximale {previous}");
    }

    /// Aucune valeur hors de l'intervalle des deux diapositives : ni flash blanc, ni trame sombre.
    #[test]
    fn crossfade_into_stays_within_source_range() {
        let (ca, cb) = ([180u8, 180, 180], [220u8, 200, 190]);
        let (a, b) = (solid(320, 180, ca), solid(320, 180, cb));
        let mut out = RgbImage::new(320, 180);
        for i in 1..20 {
            crossfade_into(&a, &b, i as f32 / 20.0, &mut out);
            for p in out.pixels() {
                for c in 0..3 {
                    let (lo, hi) = (ca[c].min(cb[c]), ca[c].max(cb[c]));
                    assert!((lo..=hi).contains(&p[c]), "{p:?} hors de [{lo}, {hi}]");
                }
            }
        }
    }

    #[test]
    fn crossfade_blur_peaks_mid_transition_and_vanishes_at_ends() {
        assert!(crossfade_blur_strength(0.0) < 1e-6);
        assert!(crossfade_blur_strength(1.0) < 1e-6);
        assert!((crossfade_blur_strength(0.5) - 1.0).abs() < 1e-6);
        assert!(crossfade_blur_strength(0.25) < crossfade_blur_strength(0.4));
    }

    /// Fondu enchaîné flou : la sortante se floute (rampe élargie) avant que l'entrante ne
    /// prenne le relais ; aux extrémités, l'image est proche des diapositives nettes.
    #[test]
    fn crossfade_into_blurs_outgoing_then_sharpens_incoming() {
        let a = edge(640, 360);
        let b = solid(640, 360, BACKGROUND);
        let mut out = RgbImage::new(640, 360);
        crossfade_into(&a, &b, 0.3, &mut out);
        assert!(
            ramp_width(&out) > ramp_width(&a) + 5,
            "sortante non floutée"
        );
        crossfade_into(&a, &b, 0.02, &mut out);
        assert!(ramp_width(&out) <= ramp_width(&a) + 3);
    }

    #[test]
    fn reveal_from_white_goes_from_blurred_white_to_sharp_image() {
        let img = edge(640, 360);
        assert!(
            reveal_from_white(&img, 0.0)
                .pixels()
                .all(|p| p.0 == BACKGROUND)
        );
        assert_eq!(reveal_from_white(&img, 1.0), img);
        // À mi-parcours : éclaircie (noir → gris) et floue.
        let half = reveal_from_white(&img, 0.5);
        let p = half.get_pixel(10, 180)[0];
        assert!((120..=135).contains(&p), "gris attendu, obtenu {p}");
        assert!(ramp_width(&half) > ramp_width(&img));
    }

    /// Lignes d'encre d'une page sur le fond `bg`.
    fn ink_rows_on(img: &RgbImage, bg: Background) -> Vec<(u32, u32)> {
        let mut bands = Vec::new();
        let mut current: Option<(u32, u32)> = None;
        for y in 0..img.height() {
            let ink = (0..img.width()).any(|x| img.get_pixel(x, y).0 != bg.color());
            current = match (ink, current) {
                (true, None) => Some((y, y)),
                (true, Some((y0, _))) => Some((y0, y)),
                (false, Some(band)) => {
                    bands.push(band);
                    None
                }
                (false, None) => None,
            };
        }
        bands.extend(current);
        bands
    }

    const CREDIT: &str = "Musique : Titre — Artiste";

    /// Page de fin : texte seul, crédit seul (sans filet), les deux (texte, filet, crédit), rien.
    #[test]
    fn end_page_text_credit_both_or_nothing() {
        let (w, h) = (1920u32, 1080u32);
        let bg = Background::White;
        assert!(compose_end_page("", None, bg, w, h).is_none());
        assert!(compose_end_page(" \n  ", Some("  "), bg, w, h).is_none());

        let text = compose_end_page("Merci de votre attention", None, bg, w, h).unwrap();
        let text_bands = ink_rows_on(&text, bg);
        assert_eq!(text_bands.len(), 1, "texte seul : une ligne");

        let credit = compose_end_page("", Some(CREDIT), bg, w, h).unwrap();
        let credit_bands = ink_rows_on(&credit, bg);
        assert_eq!(credit_bands.len(), 1, "crédit seul : pas de filet");
        assert!(
            credit_bands[0].1 - credit_bands[0].0 < text_bands[0].1 - text_bands[0].0,
            "le crédit est plus petit que le texte"
        );

        let both = compose_end_page("Merci de votre attention", Some(CREDIT), bg, w, h).unwrap();
        let bands = ink_rows_on(&both, bg);
        assert_eq!(bands.len(), 3, "texte, filet, crédit : {bands:?}");
        assert!(bands[1].1 - bands[1].0 < 8, "le filet est mince");
        // Le filet est centré horizontalement.
        let y = bands[1].0;
        let xs: Vec<u32> = (0..w)
            .filter(|&x| both.get_pixel(x, y).0 != bg.color())
            .collect();
        let (x0, x1) = (xs[0], *xs.last().unwrap());
        assert!((x0 as i32 + x1 as i32 + 1 - w as i32).abs() <= 2);
        // Bloc centré verticalement.
        let (top, bottom) = (bands[0].0, bands[2].1);
        assert!((top as i32 + bottom as i32 + 1 - h as i32).abs() <= 3);
    }

    /// Jusqu'à trois lignes : les suivantes sont ignorées, les lignes vides aussi.
    #[test]
    fn end_page_keeps_three_lines_at_most() {
        let lines = end_text_lines("Un\n\n  Deux \nTrois\nQuatre");
        assert_eq!(lines, ["Un", "Deux", "Trois"]);
        let page =
            compose_end_page("Un\nDeux\nTrois\nQuatre", None, Background::White, 960, 540).unwrap();
        assert_eq!(ink_rows_on(&page, Background::White).len(), 3);
    }

    /// Fond noir : fond, texte blanc, filet clair sur la page de fin.
    #[test]
    fn end_page_on_black_has_white_text_on_black() {
        let bg = Background::Black;
        let page = compose_end_page("Fin", Some(CREDIT), bg, 960, 540).unwrap();
        assert_eq!(*page.get_pixel(0, 0), Rgb([0, 0, 0]));
        let bands = ink_rows_on(&page, bg);
        assert_eq!(bands.len(), 3);
        let max = |y0: u32, y1: u32| {
            (y0..=y1)
                .flat_map(|y| (0..960).map(move |x| (x, y)))
                .map(|(x, y)| page.get_pixel(x, y)[0])
                .max()
                .unwrap()
        };
        assert_eq!(max(bands[0].0, bands[0].1), 255, "texte blanc");
        assert_eq!(max(bands[1].0, bands[1].1), 230, "filet clair");
        assert!(max(bands[2].0, bands[2].1) >= 200, "crédit clair");
    }

    /// Clôture : fond hors de la page de fin (pas de logo), fond seul sans texte ni crédit.
    #[test]
    fn outro_frames_show_end_page_then_background() {
        let (w, h) = (960, 540);
        let fps = 25;
        let f = fps as u64;
        let outro = crate::timeline::OutroSpec::default();
        assert_eq!(outro.total_s(), 9);
        for bg in [Background::White, Background::Black] {
            let value = bg.color()[0];
            let cards = OutroCards::new("Merci", Some(CREDIT), bg, w, h);
            let mut out = vec![0u8; (w * h * 3) as usize];
            for frame in [0, 2 * f - 1, 7 * f, 8 * f, 9 * f - 1] {
                render_outro_frame_into(&cards, &outro, frame, fps, &mut out);
                assert!(out.iter().all(|&v| v == value), "trame {frame} sans page");
            }
            render_outro_frame_into(&cards, &outro, 4 * f, fps, &mut out);
            let img = RgbImage::from_raw(w, h, out.clone()).unwrap();
            assert_eq!(ink_rows_on(&img, bg).len(), 3, "page de fin visible");
            // Première trame de la page : presque au fond (flou maximal), jamais d'un autre ton.
            render_outro_frame_into(&cards, &outro, 2 * f, fps, &mut out);
            let near = (value as i32 - out[0] as i32).abs();
            assert!(near < 3);

            let empty = OutroCards::new(" ", Some("  "), bg, w, h);
            render_outro_frame_into(&empty, &outro, 4 * f, fps, &mut out);
            assert!(out.iter().all(|&v| v == value));
        }
    }

    /// Fond noir : photo entourée d'un liseré blanc discret, aucune ombre portée.
    #[test]
    fn black_slide_has_hairline_and_no_shadow() {
        let photo = solid(1920, 1080, [200, 40, 40]);
        let corner = PhotoTitleCorner::TopLeft;
        let frame = compose_slide_on(&photo, None, corner, 1920, 1080, Background::Black);
        for (x, y) in [(0, 0), (1919, 0), (0, 1079), (1919, 1079), (960, 10)] {
            assert_eq!(*frame.get_pixel(x, y), Rgb([0, 0, 0]));
        }
        // Photo 90 % : 1728 × 972 en (96, 54). Liseré de 2 px juste à l'extérieur.
        let edge = frame.get_pixel(95, 540)[0];
        assert!((30..=42).contains(&edge), "liseré ≈ 14 % de blanc : {edge}");
        assert_eq!(frame.get_pixel(95, 540), frame.get_pixel(94, 540));
        assert_eq!(*frame.get_pixel(93, 540), Rgb([0, 0, 0]));
        assert_eq!(*frame.get_pixel(96, 540), Rgb([200, 40, 40]));
        // Là où l'ombre blanche tomberait (en bas à droite), rien : noir pur.
        for (x, y) in [(1830, 1030), (1830, 1040), (1790, 1045)] {
            assert_eq!(
                *frame.get_pixel(x, y),
                Rgb([0, 0, 0]),
                "ombre en ({x}, {y})"
            );
        }
        // Sur blanc, l'ombre existe toujours.
        let white = compose_slide_on(&photo, None, corner, 1920, 1080, Background::White);
        assert!(white.get_pixel(1830, 1030)[0] < 250);
    }

    /// Fond noir : titre en texte blanc nu (D-39 amendée le 2026-12-11) ; ni cartouche ni
    /// liseré : seuls des gris (encre antialiasée) apparaissent, aucun pixel plus sombre que
    /// le fond n'est possible et l'essentiel de la boîte du texte reste noir pur.
    #[test]
    fn black_photo_title_is_bare_white_text() {
        let mut frame = solid(1920, 1080, [0, 0, 0]);
        draw_photo_title_on(
            &mut frame,
            "Aurore",
            1.0,
            PhotoTitleCorner::TopLeft,
            Background::Black,
        );
        let changed: Vec<_> = frame.pixels().filter(|p| p.0 != [0, 0, 0]).collect();
        assert!(!changed.is_empty());
        assert!(changed.iter().all(|p| p[0] == p[1] && p[1] == p[2]));
        assert!(changed.iter().any(|p| p[0] > 240), "texte blanc attendu");
        let (x0, y0, x1, y1) = changed_bbox(&frame, &solid(1920, 1080, [0, 0, 0])).unwrap();
        let area = ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
        assert!(
            changed.len() * 4 < area * 3,
            "fond uniforme autour du texte ?"
        );
    }

    /// Apparition depuis le fond noir : opacité 0 = noir pur, 1 = image intacte.
    #[test]
    fn reveal_from_black_starts_from_black() {
        let img = solid(192, 108, [200, 100, 50]);
        let zero = reveal_from_background(&img, 0.0, Background::Black);
        assert!(zero.pixels().all(|p| p.0 == [0, 0, 0]));
        assert_eq!(reveal_from_background(&img, 1.0, Background::Black), img);
        let half = reveal_from_background(&img, 0.5, Background::Black);
        assert!((half.get_pixel(96, 54)[0] as i32 - 100).abs() <= 1);
    }

    /// Titre, filet, auteur, puis sous-titre, de haut en bas, centrés ; bloc centré verticalement.
    #[test]
    fn intro_card_stacks_title_rule_author_subtitle_centered() {
        let (w, h) = (1920u32, 1080u32);
        let card = compose_intro_card("Travaux routiers", "Jean Dupont", "Concours 2026", w, h);
        let bands = ink_rows(&card);
        assert_eq!(
            bands.len(),
            4,
            "titre, filet, auteur et sous-titre : {bands:?}"
        );
        assert!(bands.windows(2).all(|p| p[0].1 < p[1].0));
        // Le filet est mince : 10 % de la largeur, 0,5 % de la hauteur, sombre.
        let (ry0, ry1) = bands[1];
        let (rx0, rx1) = ink_columns(&card, ry0, ry1);
        assert_eq!(ry1 - ry0 + 1, 5);
        assert_eq!(rx1 - rx0 + 1, 192);
        assert_eq!(card.get_pixel(w / 2, ry0).0, TEXT_COLOR);
        // Le titre est le plus grand.
        assert!(bands[0].1 - bands[0].0 > bands[2].1 - bands[2].0);
        // Centrage horizontal de chaque bande (à 2 px près).
        for &(y0, y1) in &bands {
            let (x0, x1) = ink_columns(&card, y0, y1);
            let mid = (x0 + x1) as i32 / 2;
            assert!(
                (mid - w as i32 / 2).abs() <= 2,
                "bande {y0}..{y1} décentrée : {x0}..{x1}"
            );
        }
        // Centrage vertical du bloc.
        let mid = (bands[0].0 + bands[3].1) as i32 / 2;
        assert!((mid - h as i32 / 2).abs() <= 3, "bloc décentré : {mid}");
    }

    /// Sur fond noir, le filet de la page titre est clair.
    #[test]
    fn intro_card_rule_is_light_on_black() {
        let card = compose_intro_card_on("Titre", "Auteur", "", 1920, 1080, Background::Black);
        let mid = (0..1080)
            .filter(|&y| card.get_pixel(960, y).0 == Background::Black.rule())
            .count();
        assert!(mid >= 5, "filet clair attendu, {mid} lignes");
    }

    /// Sous-titre vide : non dessiné ; sans auteur, pas de filet.
    #[test]
    fn intro_card_without_subtitle_or_author_drops_those_lines() {
        let card = compose_intro_card("Travaux routiers", "Jean Dupont", "  ", 1920, 1080);
        assert_eq!(ink_rows(&card).len(), 3, "titre, filet, auteur");
        let card = compose_intro_card("Travaux routiers", "", "", 1920, 1080);
        assert_eq!(ink_rows(&card).len(), 1, "titre seul, sans filet");
    }

    /// Un « é » décomposé (e + accent combinant) donne exactement le même dessin qu'un « é » NFC.
    #[test]
    fn intro_card_normalizes_text_to_nfc() {
        let composed = compose_intro_card("Été", "Gérard", "", 640, 360);
        let decomposed = compose_intro_card("E\u{301}te\u{301}", "Ge\u{301}rard", "", 640, 360);
        assert_eq!(composed, decomposed);
    }

    #[test]
    fn intro_frames_are_white_outside_the_card_window() {
        let card = compose_intro_card("Titre", "Auteur", "Sous-titre", 192, 108);
        let intro = crate::timeline::IntroSpec::default();
        let mut out = vec![0u8; 192 * 108 * 3];
        for frame in [0, 89, 240, 299] {
            render_intro_frame_into(&card, &intro, frame, 30, &mut out);
            assert!(out.iter().all(|&v| v == 255), "trame {frame} non blanche");
        }
        render_intro_frame_into(&card, &intro, 150, 30, &mut out);
        assert_eq!(out, card.as_raw().as_slice());
    }

    /// Plages de lignes `(y0, y1)` contenant de l'encre, séparées par au moins une ligne blanche.
    fn ink_rows(img: &RgbImage) -> Vec<(u32, u32)> {
        let mut bands = Vec::new();
        let mut current: Option<(u32, u32)> = None;
        for y in 0..img.height() {
            let ink = (0..img.width()).any(|x| img.get_pixel(x, y).0 != BACKGROUND);
            current = match (ink, current) {
                (true, None) => Some((y, y)),
                (true, Some((y0, _))) => Some((y0, y)),
                (false, Some(band)) => {
                    bands.push(band);
                    None
                }
                (false, None) => None,
            };
        }
        bands.extend(current);
        bands
    }

    fn ink_columns(img: &RgbImage, y0: u32, y1: u32) -> (u32, u32) {
        let ink = |x: u32| (y0..=y1).any(|y| img.get_pixel(x, y).0 != BACKGROUND);
        let x0 = (0..img.width()).find(|&x| ink(x)).unwrap();
        let x1 = (0..img.width()).rev().find(|&x| ink(x)).unwrap();
        (x0, x1)
    }

    const CORNERS: [PhotoTitleCorner; 4] = [
        PhotoTitleCorner::TopLeft,
        PhotoTitleCorner::TopRight,
        PhotoTitleCorner::BottomLeft,
        PhotoTitleCorner::BottomRight,
    ];
    const LONG_TITLE: &str = "Été à Québec, juste avant l'orage : reflets, ÉGLISE et quais \
         déserts, une très longue légende de concours qui ne tient pas sur une seule ligne, \
         même en 1080p, et qui doit donc être tronquée par des points de suspension";

    /// Boîte `(x0, y0, x1, y1)` (bornes incluses) des pixels qui diffèrent entre `a` et `b`.
    fn changed_bbox(a: &RgbImage, b: &RgbImage) -> Option<(u32, u32, u32, u32)> {
        let mut bbox: Option<(u32, u32, u32, u32)> = None;
        for (x, y, p) in a.enumerate_pixels() {
            if p != b.get_pixel(x, y) {
                bbox = Some(match bbox {
                    None => (x, y, x, y),
                    Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                });
            }
        }
        bbox
    }

    /// Le titre est dans la bande de marge du coin choisi, à 1,5 % du bord gauche ou droit, et
    /// sa ligne y est centrée.
    #[test]
    fn photo_title_lands_in_the_expected_corner() {
        for (w, h) in [(1920u32, 1080u32), (960, 540)] {
            let margin = (h as f32 * PHOTO_TITLE_MARGIN_X_FRACTION).round() as u32;
            let band = photo_title_band(h);
            assert_eq!(band, h / 20, "bande = marge minimale de 5 %");
            for corner in CORNERS {
                let blank = solid(w, h, BACKGROUND);
                let mut frame = blank.clone();
                draw_photo_title_at(&mut frame, "Aurore", 1.0, corner);
                let (x0, y0, x1, y1) = changed_bbox(&frame, &blank).expect("rien dessiné");
                let dx = if corner.is_right() { w - 1 - x1 } else { x0 };
                assert!(
                    dx + 1 >= margin && dx <= margin + 1,
                    "{w}x{h} {corner:?}: {dx}"
                );
                let (band_top, band_bottom) = if corner.is_bottom() {
                    (h - band, h)
                } else {
                    (0, band)
                };
                assert!(y0 > band_top && y1 + 1 < band_bottom, "{w}x{h} {corner:?}");
                // Centrage de la ligne : la marge au-dessus du « A » majuscule et celle sous la
                // ligne de base restent du même ordre (pas de texte collé à un bord).
                let (above, below) = (y0 - band_top, band_bottom - 1 - y1);
                assert!(
                    above.abs_diff(below) <= band / 4,
                    "{w}x{h} {corner:?}: {above} / {below}"
                );
            }
        }
    }

    /// M-5 : ajuster le titre une fois (par créneau) donne exactement la même trame que de le
    /// laisser à `draw_photo_title_on`.
    #[test]
    fn pre_fitted_title_renders_identically() {
        let title = "Un très long titre de photographie ".repeat(40);
        let (w, h) = (960, 540);
        let fitted = fit_photo_title(&title, w, h);
        assert_eq!(fit_photo_title(&fitted, w, h), fitted);
        let mut a = RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
        let mut b = a.clone();
        draw_photo_title_at(&mut a, &title, 1.0, PhotoTitleCorner::TopLeft);
        draw_photo_title_at(&mut b, &fitted, 1.0, PhotoTitleCorner::TopLeft);
        assert_eq!(a, b);
    }

    /// La ligne de base ne dépend pas du texte (centrage de la ligne, pas de l'encre).
    #[test]
    fn photo_title_baseline_does_not_depend_on_the_text() {
        let blank = solid(1920, 1080, BACKGROUND);
        let bottom_of = |text: &str| {
            let mut frame = blank.clone();
            draw_photo_title_at(&mut frame, text, 1.0, PhotoTitleCorner::TopLeft);
            changed_bbox(&frame, &blank).unwrap().3
        };
        assert!(bottom_of("ace").abs_diff(bottom_of("ÉTÉ")) <= 1);
    }

    /// Un titre trop long est tronqué par « … » et tient entre les deux marges horizontales.
    #[test]
    fn long_photo_title_is_ellipsized_within_the_margins() {
        for (w, h) in [(1920u32, 1080u32), (960, 540)] {
            let margin = h as f32 * PHOTO_TITLE_MARGIN_X_FRACTION;
            let font_size = h as f32 * PHOTO_TITLE_FONT_FRACTION;
            let max = (w as f32 - 2.0 * margin) as u32;
            let shown = crate::text::ellipsize(LONG_TITLE, font_size, max);
            assert!(
                shown.ends_with('…') && shown.chars().count() > 10,
                "{shown}"
            );
            for corner in CORNERS {
                let blank = solid(w, h, BACKGROUND);
                let mut frame = blank.clone();
                draw_photo_title_at(&mut frame, LONG_TITLE, 1.0, corner);
                let (x0, _, x1, _) = changed_bbox(&frame, &blank).unwrap();
                let margin = margin.round() as u32;
                assert!(x0 + 1 >= margin, "{w}x{h} {corner:?}: x0={x0}");
                assert!(x1 + margin <= w, "{w}x{h} {corner:?}: x1={x1}");
            }
        }
    }

    fn luminance(p: &Rgb<u8>) -> f32 {
        let lin = |v: u8| {
            let c = v as f32 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(p[0]) + 0.7152 * lin(p[1]) + 0.0722 * lin(p[2])
    }

    fn contrast(a: &Rgb<u8>, b: &Rgb<u8>) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// Garde-fou géométrique (contrat commun du 2026-12-11) : quels que soient le format de la
    /// photo (portrait, carré, 3:2, 16:9, panoramique), le coin, le fond et la longueur du
    /// titre, **aucun pixel d'encre n'est dans le rectangle de la photo**, l'encre reste dans
    /// le cadre (jamais sur ses bords), contraste ≥ 4,5:1 avec ce qui est dessous, et aucun
    /// rectangle uniforme (pastille, cartouche) n'entoure le texte.
    #[test]
    fn photo_title_never_touches_the_photo() {
        let photo_color = [200u8, 40, 40];
        let formats = [
            (800u32, 1200u32), // portrait 2:3
            (1000, 1000),      // carré
            (1500, 1000),      // 3:2
            (1920, 1080),      // 16:9
            (3000, 1000),      // panoramique 3:1
            (4000, 1000),      // panoramique 4:1
        ];
        for (w, h) in [(1920u32, 1080u32), (960, 540)] {
            for (pw, ph) in formats {
                let photo = solid(pw, ph, photo_color);
                for bg in [Background::White, Background::Black] {
                    let without = compose_slide_on(&photo, None, CORNERS[0], w, h, bg);
                    // Rectangle de la photo, relevé sur l'image (indépendamment du code).
                    let mut rect: Option<(u32, u32, u32, u32)> = None;
                    for (x, y, p) in without.enumerate_pixels() {
                        if p.0 == photo_color {
                            rect = Some(match rect {
                                None => (x, y, x, y),
                                Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x), d.max(y)),
                            });
                        }
                    }
                    let (px0, py0, px1, py1) = rect.expect("photo visible");
                    let expected = photo_rect(pw, ph, w, h).unwrap();
                    assert_eq!((px0 as i32, py0 as i32), (expected.0, expected.1));
                    for corner in CORNERS {
                        for title in ["Aurore", LONG_TITLE] {
                            let case =
                                format!("{w}x{h} photo {pw}x{ph} {bg:?} {corner:?} {title:.6}");
                            let with = compose_slide_on(&photo, Some(title), corner, w, h, bg);
                            let (x0, y0, x1, y1) =
                                changed_bbox(&with, &without).unwrap_or_else(|| panic!("{case}"));
                            // Jamais dans le rectangle de la photo (ni dessus, ni dessous).
                            assert!(
                                y1 < py0 || y0 > py1,
                                "{case}: encre {x0},{y0}..{x1},{y1}, photo {px0},{py0}..{px1},{py1}"
                            );
                            // Jamais sur les bords du cadre.
                            assert!(x0 > 0 && y0 > 0 && x1 < w - 1 && y1 < h - 1, "{case}");
                            // Contraste : le pixel d'encre le plus marqué contre son fond.
                            let mut best = 1.0f32;
                            let mut changed = 0usize;
                            for y in y0..=y1 {
                                for x in x0..=x1 {
                                    let (a, b) = (with.get_pixel(x, y), without.get_pixel(x, y));
                                    if a != b {
                                        changed += 1;
                                        best = best.max(contrast(a, b));
                                    }
                                }
                            }
                            assert!(best >= 4.5, "{case}: contraste {best:.2}");
                            // Pas de fond : une bonne part de la boîte du texte est intacte.
                            let area = ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
                            assert!(changed * 4 < area * 3, "{case}: {changed}/{area}");
                        }
                    }
                }
            }
        }
    }

    /// Sur la marge blanche, seuls des gris (encre antialiasée) diffèrent du blanc.
    #[test]
    fn photo_title_on_white_margin_is_bare_gray_ink() {
        let mut frame = solid(640, 360, BACKGROUND);
        draw_photo_title_at(&mut frame, "Aurore", 1.0, PhotoTitleCorner::TopLeft);
        assert!(frame.pixels().all(|p| p[0] == p[1] && p[1] == p[2]));
    }

    fn overlays() -> Overlays {
        Overlays {
            slideshow_title: "Titre".into(),
            slideshow_author: "Auteur".into(),
            subtitle: String::new(),
            music_credit: None,
            end_text: String::new(),
            background: Background::White,
            show_photo_titles: true,
            photo_title_corner: PhotoTitleCorner::default(),
        }
    }

    /// Seul le titre de la photo est affiché : jamais l'auteur, jamais le nom de fichier ; pas de
    /// titre (ou titre vide) : aucun titre.
    #[test]
    fn overlays_title_for_shows_only_the_title() {
        let mut o = overlays();
        assert_eq!(o.title_for(Some("Aurore")).as_deref(), Some("Aurore"));
        assert_eq!(o.title_for(Some("  Aurore  ")).as_deref(), Some("Aurore"));
        assert_eq!(o.title_for(None), None);
        assert_eq!(o.title_for(Some("   ")), None);
        // NFC.
        assert_eq!(
            o.title_for(Some("e\u{301}te\u{301}")).as_deref(),
            Some("été")
        );
        o.show_photo_titles = false;
        assert_eq!(o.title_for(Some("Aurore")), None);
    }

    #[test]
    fn overlays_deserialize_with_defaults() {
        let o: Overlays =
            serde_json::from_str(r#"{"slideshow_title":"T","slideshow_author":"A"}"#).unwrap();
        assert!(o.show_photo_titles && o.subtitle.is_empty() && o.music_credit.is_none());
        assert_eq!(o.photo_title_corner, PhotoTitleCorner::TopLeft);
    }

    #[test]
    fn intro_card_without_title_recentres_author() {
        let (w, h) = (960u32, 540u32);
        let card = compose_intro_card("", "Jean Dupont", "", w, h);
        let (mut y0, mut y1) = (h, 0);
        for y in 0..h {
            if (0..w).any(|x| card.get_pixel(x, y).0 != BACKGROUND) {
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
        assert!(y0 < y1, "contenu attendu");
        let (top, bottom) = (y0 as i32, h as i32 - 1 - y1 as i32);
        assert!(
            (top - bottom).abs() <= 3,
            "bloc centré : haut {top}, bas {bottom}"
        );
    }

    #[test]
    fn default_corner_is_top_left_and_matches_legacy_function() {
        assert_eq!(PhotoTitleCorner::default(), PhotoTitleCorner::TopLeft);
        let mut a = solid(640, 360, BACKGROUND);
        let mut b = a.clone();
        draw_photo_title(&mut a, "Aurore", 1.0);
        draw_photo_title_at(&mut b, "Aurore", 1.0, PhotoTitleCorner::TopLeft);
        assert_eq!(a, b);
    }

    #[test]
    fn corner_serializes_snake_case() {
        assert_eq!(
            serde_json::to_string(&PhotoTitleCorner::BottomRight).unwrap(),
            "\"bottom_right\""
        );
        let c: PhotoTitleCorner = serde_json::from_str("\"top_right\"").unwrap();
        assert_eq!(c, PhotoTitleCorner::TopRight);
    }

    #[test]
    fn compose_slide_at_draws_title_in_chosen_corner() {
        let photo = solid(200, 100, [10, 10, 10]);
        let with = compose_slide_at(
            &photo,
            Some("Aurore"),
            PhotoTitleCorner::BottomRight,
            1920,
            1080,
        );
        let without = compose_slide(&photo, None, 1920, 1080);
        assert_ne!(
            with.view(1500, 1030, 420, 50).to_image(),
            without.view(1500, 1030, 420, 50).to_image()
        );
        assert_eq!(
            with.view(0, 0, 400, 40).to_image(),
            without.view(0, 0, 400, 40).to_image()
        );
    }
}
