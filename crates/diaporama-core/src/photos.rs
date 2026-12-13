//! Inventaire des photos, EXIF, ordre automatique et chargement orienté.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use image::{ImageReader, RgbImage, RgbaImage, imageops};
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum PhotosError {
    #[error("Aucune photo trouvée dans ce dossier.")]
    NoPhotos,
    #[error("Dossier illisible : {0}")]
    Io(#[from] std::io::Error),
    #[error("Photo illisible : {0}")]
    Decode(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderSource {
    /// Ordre fourni par l'appelant (liste de fichiers déjà ordonnée), conservé tel quel.
    Given,
    /// `DateTimeOriginal` EXIF (≥ 80 % des photos datées).
    ExifDate,
    /// Tri naturel des noms de fichiers.
    FileName,
    /// Réordonnancement manuel.
    Manual,
}

#[derive(Debug, Clone, Serialize)]
pub struct PhotoItem {
    pub path: PathBuf,
    /// Dimensions **après** application de l'orientation EXIF.
    pub width: u32,
    pub height: u32,
    /// Orientation EXIF 1..=8 (1 si absente).
    pub orientation: u16,
    /// `DateTimeOriginal` en secondes depuis l'époque (heure locale naïve), si présente.
    pub taken: Option<i64>,
    /// Identifiant de la photo, si connu.
    pub id: Option<String>,
    /// Auteur et titre, si connus.
    pub author: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkippedPhoto {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PhotoSet {
    pub dir: PathBuf,
    pub photos: Vec<PhotoItem>,
    pub skipped: Vec<SkippedPhoto>,
    pub order: OrderSource,
    /// Titre proposé pour la vidéo : nom du dossier.
    pub suggested_title: String,
}

/// Extensions prises en charge en v1 (HEIC/RAW exclus, signalés comme ignorés).
pub const SUPPORTED_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "webp", "tif", "tiff"];

/// Formats image reconnus mais non pris en charge en v1 (signalés « format non pris en charge »).
const RAW_LIKE_EXTENSIONS: [&str; 15] = [
    "heic", "heif", "cr2", "cr3", "nef", "arw", "dng", "orf", "raf", "rw2", "srw", "raw", "3fr",
    "erf", "pef",
];

const SKIP_UNREADABLE: &str = "fichier illisible";
const SKIP_UNSUPPORTED_FORMAT: &str = "format non pris en charge";

// ---------------------------------------------------------------------------------------------
// Utilitaires de bas niveau (noms de fichiers, extensions, EXIF, dimensions).
// ---------------------------------------------------------------------------------------------

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.starts_with('.'))
        .unwrap_or(true)
}

fn extension_lower(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
}

fn is_supported_extension(ext: &str) -> bool {
    SUPPORTED_EXTENSIONS.contains(&ext)
}

fn is_raw_like_extension(ext: &str) -> bool {
    RAW_LIKE_EXTENSIONS.contains(&ext)
}

/// Décodage d'une donnée Exif `DateTime` (jamais de fuseau horaire : heure locale naïve) en
/// secondes depuis l'époque Unix, en traitant le calendrier comme s'il était UTC (c'est un
/// identifiant d'ordre et de comparaison local, pas un horodatage absolu).
fn naive_epoch_seconds(dt: &exif::DateTime) -> i64 {
    days_from_civil(dt.year as i64, dt.month as u32, dt.day as u32) * 86_400
        + dt.hour as i64 * 3600
        + dt.minute as i64 * 60
        + dt.second as i64
}

/// Nombre de jours depuis 1970-01-01 pour une date civile (algorithme de Howard Hinnant, valide
/// sur le calendrier grégorien proleptique). `m` ∈ 1..=12, `d` ∈ 1..=31.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = (m as i64 + 9) % 12; // mars=0 .. février=11
    let doy = (153 * mp + 2) / 5 + d as i64 - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe - 719_468
}

/// Lit l'orientation et la date de prise de vue EXIF (tolérant : toute erreur de lecture ou
/// absence de données donne `(1, None)`, ce n'est pas une raison de rejeter la photo).
fn read_exif(path: &Path) -> (u16, Option<i64>) {
    let Ok(file) = std::fs::File::open(path) else {
        return (1, None);
    };
    let mut reader = std::io::BufReader::new(file);
    let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) else {
        return (1, None);
    };

    let orientation = exif
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .map(|v| v as u16)
        .filter(|v| (1..=8).contains(v))
        .unwrap_or(1);

    let taken = exif
        .get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
        .and_then(|f| match &f.value {
            exif::Value::Ascii(v) => v.first(),
            _ => None,
        })
        .and_then(|bytes| exif::DateTime::from_ascii(bytes).ok())
        .map(|dt| naive_epoch_seconds(&dt));

    (orientation, taken)
}

/// Dimensions (après orientation) et métadonnées EXIF d'une photo, sans décoder les pixels.
/// `Err` seulement si le fichier est réellement illisible (format, en-tête corrompu, etc.).
fn probe_photo(path: &Path) -> Result<(u32, u32, u16, Option<i64>), String> {
    let (orientation, taken) = read_exif(path);
    let (mut w, mut h) = ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    if (5..=8).contains(&orientation) {
        std::mem::swap(&mut w, &mut h);
    }
    Ok((w, h, orientation, taken))
}

/// Date de modification du fichier, en secondes depuis l'époque (repli quand l'EXIF est absent).
fn file_mtime_epoch(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Comparaison « naturelle » de noms de fichiers (`IMG_2` < `IMG_10`), insensible à la casse.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    let a = a.to_lowercase();
    let b = b.to_lowercase();
    let mut ac = a.chars().peekable();
    let mut bc = b.chars().peekable();

    loop {
        match (ac.peek().copied(), bc.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ca), Some(cb)) => {
                if ca.is_ascii_digit() && cb.is_ascii_digit() {
                    let mut na = String::new();
                    while let Some(&c) = ac.peek() {
                        if c.is_ascii_digit() {
                            na.push(c);
                            ac.next();
                        } else {
                            break;
                        }
                    }
                    let mut nb = String::new();
                    while let Some(&c) = bc.peek() {
                        if c.is_ascii_digit() {
                            nb.push(c);
                            bc.next();
                        } else {
                            break;
                        }
                    }
                    let na_trim = na.trim_start_matches('0');
                    let nb_trim = nb.trim_start_matches('0');
                    let ord = na_trim
                        .len()
                        .cmp(&nb_trim.len())
                        .then_with(|| na_trim.cmp(nb_trim));
                    if ord != Ordering::Equal {
                        return ord;
                    }
                    // Valeurs numériques égales (p. ex. "007" vs "7") : on continue la comparaison.
                } else {
                    let ord = ca.cmp(&cb);
                    if ord != Ordering::Equal {
                        return ord;
                    }
                    ac.next();
                    bc.next();
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Dossier de photos.
// ---------------------------------------------------------------------------------------------

fn scan_plain_dir(dir: &Path) -> Result<PhotoSet, PhotosError> {
    let entries = std::fs::read_dir(dir)?;

    let mut photos: Vec<PhotoItem> = Vec::new();
    let mut skipped: Vec<SkippedPhoto> = Vec::new();

    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && !is_hidden(p))
        .collect();
    // Ordre de parcours stable et déterministe (le tri final par date/nom est fait plus bas).
    paths.sort();

    for path in paths {
        let Some(ext) = extension_lower(&path) else {
            continue;
        };
        if is_raw_like_extension(&ext) {
            skipped.push(SkippedPhoto {
                path,
                reason: SKIP_UNSUPPORTED_FORMAT.to_string(),
            });
            continue;
        }
        if !is_supported_extension(&ext) {
            continue; // fichier non lié aux photos (mp3, txt, ...) : ignoré silencieusement
        }
        match probe_photo(&path) {
            Ok((width, height, orientation, taken)) => {
                photos.push(PhotoItem {
                    path,
                    width,
                    height,
                    orientation,
                    taken,
                    id: None,
                    author: None,
                    title: None,
                });
            }
            Err(_) => skipped.push(SkippedPhoto {
                path,
                reason: SKIP_UNREADABLE.to_string(),
            }),
        }
    }

    if photos.is_empty() {
        return Err(PhotosError::NoPhotos);
    }

    let dated = photos.iter().filter(|p| p.taken.is_some()).count();
    let order = if (dated as f64) / (photos.len() as f64) >= 0.8 {
        photos.sort_by_key(|p| p.taken.unwrap_or_else(|| file_mtime_epoch(&p.path)));
        OrderSource::ExifDate
    } else {
        photos.sort_by(|a, b| {
            let an = a
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            let bn = b
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            natural_cmp(an, bn)
        });
        OrderSource::FileName
    };

    let suggested_title = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("vidéo")
        .to_string();

    Ok(PhotoSet {
        dir: dir.to_path_buf(),
        photos,
        skipped,
        order,
        suggested_title,
    })
}

// ---------------------------------------------------------------------------------------------
// API publique.
// ---------------------------------------------------------------------------------------------

/// Inventorie `dir` (non récursif), lit les en-têtes et l'EXIF (sans décoder les pixels),
/// écarte les fichiers illisibles dans `skipped`, et ordonne (date EXIF, sinon nom naturel).
pub fn scan(dir: &Path) -> Result<PhotoSet, PhotosError> {
    scan_plain_dir(dir)
}

/// Une photo déjà sur disque, avec ses crédits éventuels.
#[derive(Debug, Clone)]
pub struct ExternalPhoto {
    pub path: PathBuf,
    pub id: Option<String>,
    pub author: Option<String>,
    pub title: Option<String>,
}

/// Construit un [`PhotoSet`] à partir de fichiers listés **dans l'ordre voulu** (conservé tel quel :
/// `OrderSource::Given`). Même lecture d'en-tête / EXIF que
/// [`scan`] ; les fichiers illisibles ou de format non pris en charge vont dans `skipped`.
pub fn from_files(
    dir: &Path,
    files: Vec<ExternalPhoto>,
    suggested_title: &str,
) -> Result<PhotoSet, PhotosError> {
    let mut photos = Vec::with_capacity(files.len());
    let mut skipped: Vec<SkippedPhoto> = Vec::new();
    for f in files {
        if extension_lower(&f.path).is_some_and(|e| is_raw_like_extension(&e)) {
            skipped.push(SkippedPhoto {
                path: f.path,
                reason: SKIP_UNSUPPORTED_FORMAT.to_string(),
            });
            continue;
        }
        match probe_photo(&f.path) {
            Ok((width, height, orientation, taken)) => photos.push(PhotoItem {
                path: f.path,
                width,
                height,
                orientation,
                taken,
                id: f.id,
                author: f.author,
                title: f.title,
            }),
            Err(_) => skipped.push(SkippedPhoto {
                path: f.path,
                reason: SKIP_UNREADABLE.to_string(),
            }),
        }
    }
    if photos.is_empty() {
        return Err(PhotosError::NoPhotos);
    }
    Ok(PhotoSet {
        dir: dir.to_path_buf(),
        photos,
        skipped,
        order: OrderSource::Given,
        suggested_title: suggested_title.to_string(),
    })
}

/// Vrai si `dir` contient au moins une photo prise en charge.
pub fn contains_photos(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let path = e.path();
        if !path.is_file() || is_hidden(&path) {
            return false;
        }
        extension_lower(&path)
            .map(|e| is_supported_extension(&e))
            .unwrap_or(false)
    })
}

fn flatten_to_white(rgba: &RgbaImage) -> RgbImage {
    let (w, h) = rgba.dimensions();
    let mut out = RgbImage::new(w, h);
    for (dst, src) in out.pixels_mut().zip(rgba.pixels()) {
        let [r, g, b, a] = src.0;
        let af = a as f32 / 255.0;
        let blend = |c: u8| -> u8 {
            ((c as f32) * af + 255.0 * (1.0 - af))
                .round()
                .clamp(0.0, 255.0) as u8
        };
        *dst = image::Rgb([blend(r), blend(g), blend(b)]);
    }
    out
}

fn apply_orientation(img: RgbImage, orientation: u16) -> RgbImage {
    match orientation {
        2 => imageops::flip_horizontal(&img),
        3 => imageops::rotate180(&img),
        4 => imageops::flip_vertical(&img),
        5 => imageops::rotate270(&imageops::flip_horizontal(&img)),
        6 => imageops::rotate90(&img),
        7 => imageops::rotate90(&imageops::flip_horizontal(&img)),
        8 => imageops::rotate270(&img),
        _ => img,
    }
}

/// Fenêtre de fin de fichier examinée pour le marqueur de fin de JPEG.
const JPEG_TAIL_WINDOW: u64 = 64 * 1024;

/// Vrai si `path` est un JPEG dont la fin est présente (marqueur EOI `FF D9`).
///
/// Le décodeur du moteur est indulgent : un JPEG tronqué (export Lightroom en cours, copie
/// interrompue) se « décode » en une image à moitié grise sans erreur. Dans les données
/// compressées, `FF` est toujours suivi de `00` ou d'un marqueur de redémarrage, donc `FF D9`
/// n'y apparaît jamais : sa présence en fin de fichier prouve que le flux est complet. Un
/// fichier qui n'est pas un JPEG (pas de `FF D8` au début) n'est pas examiné ici.
fn jpeg_is_complete(path: &Path) -> std::io::Result<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let mut magic = [0u8; 2];
    if file.read_exact(&mut magic).is_err() || magic != [0xFF, 0xD8] {
        return Ok(true);
    }
    let window = len.min(JPEG_TAIL_WINDOW);
    file.seek(SeekFrom::Start(len - window))?;
    let mut tail = Vec::with_capacity(window as usize);
    file.read_to_end(&mut tail)?;
    let trimmed_len = tail.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    if tail[..trimmed_len].ends_with(&[0xFF, 0xD9]) {
        return Ok(true);
    }
    // Données ajoutées après la fin (rare) : toléré seulement pour un gros fichier, où un `FF D9`
    // tout près de la fin ne peut pas venir de la miniature EXIF du début.
    Ok(len > 2 * JPEG_TAIL_WINDOW && tail.windows(2).any(|w| w == [0xFF, 0xD9]))
}

/// Vérifie qu'une photo se décode entièrement (M-11) ; l'erreur nomme le fichier fautif.
pub fn check_decodable(item: &PhotoItem) -> Result<(), PhotosError> {
    let complete = match jpeg_is_complete(&item.path) {
        Ok(true) => Ok(()),
        Ok(false) => Err(PhotosError::Decode(
            "fichier incomplet (fin du JPEG absente : export en cours ou copie interrompue ?)"
                .to_string(),
        )),
        Err(e) => Err(PhotosError::Decode(e.to_string())),
    };
    complete
        .and_then(|()| load_oriented(item, 16, 16).map(|_| ()))
        .map_err(|e| {
            let name = item
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| item.path.display().to_string());
            match e {
                PhotosError::Decode(reason) => PhotosError::Decode(format!("{name} ({reason})")),
                other => other,
            }
        })
}

/// Décode toutes les photos (en parallèle) **avant** le rendu et renvoie, dans l'ordre, l'indice
/// et l'erreur de chacune de celles qui ne se décodent pas (M-11) : un export Lightroom encore en
/// cours ou un JPEG tronqué doit échouer tout de suite, avec son nom, et non après de longues
/// minutes de rendu.
pub fn find_undecodable(items: &[PhotoItem]) -> Vec<(usize, PhotosError)> {
    use rayon::prelude::*;
    items
        .par_iter()
        .enumerate()
        .filter_map(|(i, item)| check_decodable(item).err().map(|e| (i, e)))
        .collect()
}

/// Comme [`find_undecodable`], mais renvoie la première erreur (la photo fautive est nommée).
pub fn verify_decodable(items: &[PhotoItem]) -> Result<(), PhotosError> {
    match find_undecodable(items).into_iter().next() {
        Some((_, e)) => Err(e),
        None => Ok(()),
    }
}

/// Décode la photo, applique l'orientation EXIF et la réduit (échelle uniforme, jamais
/// d'agrandissement) pour tenir dans `max_w × max_h`.
pub fn load_oriented(item: &PhotoItem, max_w: u32, max_h: u32) -> Result<RgbImage, PhotosError> {
    use fast_image_resize::images::Image as FirImage;
    use fast_image_resize::{IntoImageView, ResizeAlg, ResizeOptions, Resizer};

    let dynamic = ImageReader::open(&item.path)
        .map_err(|e| PhotosError::Decode(e.to_string()))?
        .with_guessed_format()
        .map_err(|e| PhotosError::Decode(e.to_string()))?
        .decode()
        .map_err(|e| PhotosError::Decode(e.to_string()))?;

    // Toujours passer par RGBA8 (gère 16 bits, palettes, niveaux de gris...), puis aplatir la
    // transparence sur blanc : RGB8 systématiquement en sortie.
    let rgba = dynamic.to_rgba8();
    let flattened = flatten_to_white(&rgba);
    let oriented = apply_orientation(flattened, item.orientation);

    let (w, h) = oriented.dimensions();
    if w == 0 || h == 0 {
        return Err(PhotosError::Decode(
            "image de dimensions nulles".to_string(),
        ));
    }

    let scale = (max_w as f64 / w as f64)
        .min(max_h as f64 / h as f64)
        .min(1.0); // jamais d'agrandissement
    let dst_w = ((w as f64 * scale).round() as u32).max(1);
    let dst_h = ((h as f64 * scale).round() as u32).max(1);

    if dst_w == w && dst_h == h {
        return Ok(oriented);
    }

    let mut dst = FirImage::new(
        dst_w,
        dst_h,
        oriented.pixel_type().expect("RgbImage a un PixelType"),
    );
    let mut resizer = Resizer::new();
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(
        fast_image_resize::FilterType::Lanczos3,
    ));
    resizer
        .resize(&oriented, &mut dst, &options)
        .map_err(|e| PhotosError::Decode(format!("redimensionnement impossible : {e}")))?;

    RgbImage::from_raw(dst_w, dst_h, dst.into_vec())
        .ok_or_else(|| PhotosError::Decode("tampon redimensionné invalide".to_string()))
}
