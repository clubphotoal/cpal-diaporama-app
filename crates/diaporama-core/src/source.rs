//! Lecture du dossier d'images source (E10, plan §5.1 et §9.3) : JPEG réguliers du dossier, sans
//! sous-dossiers ni liens symboliques, triés par numéro de séquence (`0001.jpg`…), fichiers hors
//! séquence à la fin, fichiers non JPEG ignorés et comptés. Plus « Relire le dossier ».
//!
//! Rien n'est écrit dans le dossier source.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::project::{Project, ProjectPhoto};

/// Nombre maximal de photos d'un diaporama (§9.3).
pub const MAX_PHOTOS: usize = 2_000;

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("Dossier illisible : {0}")]
    Io(#[from] std::io::Error),
    #[error("« {0} » n'est pas un dossier.")]
    NotADirectory(PathBuf),
    #[error(
        "Ce dossier ne contient aucune photo JPEG. Exportez votre collection depuis Lightroom avec le paramètre « CPAL Diaporama »."
    )]
    NoPhotos,
    #[error(
        "Ce dossier contient {count} photos JPEG ; la limite est de {max}. Retirez des photos du dossier."
    )]
    TooManyPhotos { count: usize, max: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePhoto {
    /// Chemin réel (tel que le système de fichiers le nomme).
    pub path: PathBuf,
    /// Nom affiché, en NFC.
    pub file_name: String,
    /// Numéro de séquence (`0001.jpg` → 1) si le nom suit le paramètre prédéfini.
    pub sequence: Option<u32>,
    /// Le nom ne suit pas la numérotation du paramètre prédéfini : photo placée à la fin.
    pub out_of_sequence: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceScan {
    pub folder: PathBuf,
    /// Photos : d'abord celles de la séquence (par numéro), puis les autres (ordre naturel).
    pub photos: Vec<SourcePhoto>,
    /// Fichiers non JPEG (ou JPEG non réguliers) ignorés.
    pub ignored_count: usize,
}

impl SourceScan {
    /// Photos hors séquence, dans leur ordre d'affichage.
    pub fn out_of_sequence(&self) -> Vec<&SourcePhoto> {
        self.photos.iter().filter(|p| p.out_of_sequence).collect()
    }
}

fn has_jpeg_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"))
}

/// Numéro de séquence d'un nom `^\d{4,5}\.jpe?g$` (insensible à la casse), sinon `None`.
pub fn sequence_number(file_name: &str) -> Option<u32> {
    let (stem, ext) = file_name.rsplit_once('.')?;
    if !(ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg")) {
        return None;
    }
    if !(4..=5).contains(&stem.len()) || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    stem.parse().ok()
}

/// Lit `folder` (sans récursion). Les fichiers cachés (`.DS_Store`, `._0001.jpg` de macOS) sont
/// ignorés sans être comptés.
pub fn scan(folder: &Path) -> Result<SourceScan, SourceError> {
    let meta = std::fs::metadata(folder)?;
    if !meta.is_dir() {
        return Err(SourceError::NotADirectory(folder.to_path_buf()));
    }

    let mut photos: Vec<SourcePhoto> = Vec::new();
    let mut ignored_count = 0usize;

    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let raw_name = entry.file_name();
        let name = crate::text::nfc(&raw_name.to_string_lossy());
        if name.starts_with('.') {
            continue;
        }
        // `DirEntry::file_type` ne suit pas les liens symboliques.
        // F-14 : une entrée dont le type est illisible est comptée comme ignorée, sans faire
        // échouer tout le scan.
        let Ok(file_type) = entry.file_type() else {
            ignored_count += 1;
            continue;
        };
        if file_type.is_dir() {
            continue;
        }
        if !file_type.is_file() || !has_jpeg_extension(&name) {
            ignored_count += 1;
            continue;
        }
        let sequence = sequence_number(&name);
        photos.push(SourcePhoto {
            path: entry.path(),
            file_name: name,
            sequence,
            out_of_sequence: sequence.is_none(),
        });
    }

    if photos.is_empty() {
        return Err(SourceError::NoPhotos);
    }
    if photos.len() > MAX_PHOTOS {
        return Err(SourceError::TooManyPhotos {
            count: photos.len(),
            max: MAX_PHOTOS,
        });
    }

    photos.sort_by(|a, b| match (a.sequence, b.sequence) {
        (Some(x), Some(y)) => x.cmp(&y).then_with(|| a.file_name.cmp(&b.file_name)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => crate::photos::natural_cmp(&a.file_name, &b.file_name)
            .then_with(|| a.file_name.cmp(&b.file_name)),
    });

    Ok(SourceScan {
        folder: folder.to_path_buf(),
        photos,
        ignored_count,
    })
}

/// Résultat de « Relire le dossier ».
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RereadReport {
    /// Nouvelles photos, ajoutées à la fin.
    pub added: Vec<String>,
    /// Photos disparues du dossier, retirées du projet.
    pub removed: Vec<String>,
    pub ignored_count: usize,
}

/// « Relire le dossier » : renvoie le projet mis à jour. Les photos connues gardent leur place,
/// leurs titres modifiés et leur exclusion ; les nouvelles sont ajoutées à la fin et marquées
/// `new` ; les disparues sont retirées. Les titres non modifiés suivent les fichiers (mode
/// Lightroom).
pub fn reread(previous: &Project, folder: &Path) -> Result<(Project, RereadReport), SourceError> {
    let scan = scan(folder)?;
    let on_disk: HashMap<&str, &SourcePhoto> = scan
        .photos
        .iter()
        .map(|p| (p.file_name.as_str(), p))
        .collect();

    let mut project = previous.clone();
    project.source_folder = folder.to_path_buf();
    let mut report = RereadReport {
        ignored_count: scan.ignored_count,
        ..RereadReport::default()
    };

    let known: std::collections::HashSet<String> = previous
        .photos
        .iter()
        .map(|p| crate::text::nfc(&p.file))
        .collect();

    project.photos.retain(|p| {
        let keep = on_disk.contains_key(crate::text::nfc(&p.file).as_str());
        if !keep {
            report.removed.push(p.file.clone());
        }
        keep
    });
    for photo in &mut project.photos {
        photo.new = false;
    }

    for source in &scan.photos {
        if !known.contains(&source.file_name) {
            report.added.push(source.file_name.clone());
            let mut photo = ProjectPhoto::from_source(source);
            photo.new = true;
            project.photos.push(photo);
        }
    }

    for (i, photo) in project.photos.iter_mut().enumerate() {
        photo.order = i as u32 + 1;
    }
    project.refresh_from_files();
    Ok((project, report))
}
