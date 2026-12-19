//! Projet (E13, plan §5.3) : un projet par dossier source, dans
//! `<données>/CPAL Diaporama/projects/<id>/project.json`. Modèle serde, validation stricte,
//! écriture atomique, mise en quarantaine d'un fichier corrompu, propositions de titre et
//! d'auteur (§4.6, D-33), problèmes bloquants et avertissements, passage au rendu.
//!
//! Rien n'est écrit dans le dossier source.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::compose::{Background, END_MAX_CHARS, END_MAX_LINES, Overlays, PhotoTitleCorner};
use crate::metadata::{self, MAX_STRING_CHARS};
use crate::photos::{ExternalPhoto, PhotoItem, SkippedPhoto};
use crate::source::{self, MAX_PHOTOS, SourcePhoto, SourceScan};
use crate::timeline::OutroSpec;

pub const FORMAT: &str = "cpal-diaporama/project";
pub const VERSION: u32 = 1;
const PROJECT_FILE: &str = "project.json";

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("Dossier des données de l'application introuvable.")]
    NoDataDir,
    #[error("Erreur d'accès au projet : {0}")]
    Io(#[from] std::io::Error),
    #[error("Projet illisible : {0}")]
    Corrupt(String),
    #[error("Ce fichier n'est pas un projet CPAL Diaporama.")]
    WrongFormat,
    #[error(
        "Ce projet a été créé par une version plus récente de CPAL Diaporama (format {0}). Mettez l'application à jour pour l'ouvrir."
    )]
    UnsupportedVersion(u64),
    #[error("Projet invalide : {0}")]
    Invalid(String),
    #[error("Le projet ne contient aucune photo à utiliser.")]
    NoPhotos,
    #[error(transparent)]
    Photos(#[from] crate::photos::PhotosError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreditsSource {
    /// Titres et auteur lus dans les fichiers exportés par Lightroom.
    #[default]
    Lightroom,
    /// « Saisir moi-même » (D-33) : les titres de Lightroom sont mis de côté.
    Manual,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Slideshow {
    pub title: String,
    pub author: String,
    pub subtitle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPhoto {
    /// Nom du fichier (NFC), dans le dossier source.
    pub file: String,
    /// Rang d'affichage, à partir de 1.
    #[serde(default)]
    pub order: u32,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub creator: Option<String>,
    /// Titre saisi ou modifié par le membre : jamais écrasé par Lightroom.
    #[serde(default)]
    pub title_edited: bool,
    /// Titre proposé par l'application à partir des métadonnées (D-41), à valider par le
    /// membre ; remis à faux dès que le membre le modifie ou le valide.
    #[serde(default)]
    pub title_suggested: bool,
    #[serde(default)]
    pub excluded: bool,
    /// Non enregistré : ajoutée par « Relire le dossier ».
    #[serde(skip)]
    pub new: bool,
    /// Non enregistré : profil colorimétrique ICC qui n'est pas sRGB.
    #[serde(skip)]
    pub non_srgb: bool,
}

impl ProjectPhoto {
    /// Photo issue de la lecture du dossier, sans titre ni auteur (voir
    /// [`Project::refresh_from_files`]).
    pub fn from_source(source: &SourcePhoto) -> Self {
        Self {
            file: source.file_name.clone(),
            order: 0,
            title: None,
            creator: None,
            title_edited: false,
            title_suggested: false,
            excluded: false,
            new: false,
            non_srgb: false,
        }
    }

    /// Hors de la numérotation du paramètre prédéfini (dérivé du nom).
    pub fn out_of_sequence(&self) -> bool {
        source::sequence_number(&self.file).is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Music {
    pub path: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
}

/// Texte proposé par défaut pour la page de fin (D-38).
pub const DEFAULT_END_TEXT: &str = "Merci de votre attention";

/// Page de fin (D-38) : texte du membre (jusqu'à [`END_MAX_LINES`] lignes, [`END_MAX_CHARS`]
/// caractères) puis, après un filet, le crédit musical s'il est confirmé. Jamais bloquante.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EndPage {
    /// Case « Ajouter une page de fin », cochée par défaut.
    pub enabled: bool,
    pub text: String,
}

impl Default for EndPage {
    fn default() -> Self {
        Self {
            enabled: true,
            text: DEFAULT_END_TEXT.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presentation {
    pub photo_title_corner: PhotoTitleCorner,
    pub show_photo_titles: bool,
    /// Fond de toute la vidéo (D-39) ; blanc par défaut.
    pub background: Background,
    /// Page de fin (D-38) ; absente d'un `project.json` plus ancien : activée, texte par défaut.
    pub end_page: EndPage,
}

impl Default for Presentation {
    fn default() -> Self {
        Self {
            photo_title_corner: PhotoTitleCorner::default(),
            show_photo_titles: true,
            background: Background::default(),
            end_page: EndPage::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub format: String,
    pub version: u32,
    pub source_folder: PathBuf,
    /// Date de lecture du dossier, ISO 8601 en UTC.
    #[serde(default)]
    pub read_at: String,
    #[serde(default)]
    pub credits_source: CreditsSource,
    #[serde(default)]
    pub slideshow: Slideshow,
    #[serde(default)]
    pub photos: Vec<ProjectPhoto>,
    #[serde(default)]
    pub music: Option<Music>,
    #[serde(default)]
    pub presentation: Presentation,
}

// ---------------------------------------------------------------------------------------------
// Propositions de titre et d'auteur (§4.6)

/// Titre proposé : le nom du dossier (NFC).
pub fn propose_title(folder: &Path) -> String {
    let name = folder.file_name().map(|n| n.to_os_string()).or_else(|| {
        std::fs::canonicalize(folder)
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_os_string()))
    });
    name.map(|n| crate::text::nfc(&n.to_string_lossy()))
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthorProposal {
    /// Aucune photo n'a d'auteur : champ à saisir.
    None,
    /// Toutes les photos qui ont un auteur ont le même.
    Single(String),
    /// Plusieurs auteurs : le plus fréquent (à égalité, le premier dans l'ordre) est proposé et
    /// le membre confirme.
    Majority {
        name: String,
        count: usize,
        others: Vec<(String, usize)>,
    },
}

impl AuthorProposal {
    /// Nom proposé, s'il y en a un.
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Single(name) | Self::Majority { name, .. } => Some(name),
        }
    }
}

/// Auteur proposé d'après les photos non exclues, dans l'ordre du diaporama.
pub fn propose_author(photos: &[ProjectPhoto]) -> AuthorProposal {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for photo in photos.iter().filter(|p| !p.excluded) {
        let Some(name) = photo
            .creator
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        match counts.iter_mut().find(|(n, _)| n == name) {
            Some((_, c)) => *c += 1,
            None => counts.push((name.to_string(), 1)),
        }
    }
    match counts.len() {
        0 => AuthorProposal::None,
        1 => AuthorProposal::Single(counts.remove(0).0),
        _ => {
            // Tri stable : à égalité, le premier rencontré reste devant.
            counts.sort_by_key(|entry| std::cmp::Reverse(entry.1));
            let (name, count) = counts.remove(0);
            AuthorProposal::Majority {
                name,
                count,
                others: counts,
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Problèmes bloquants et avertissements

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockingIssue {
    EmptyTitle,
    EmptyAuthor,
    NoPhotos,
}

impl std::fmt::Display for BlockingIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::EmptyTitle => "Le titre du diaporama est vide.",
            Self::EmptyAuthor => "L'auteur du diaporama est vide.",
            Self::NoPhotos => "Aucune photo n'est retenue pour le diaporama.",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectWarning {
    /// Photos sans titre (aucun titre affiché ; jamais le nom de fichier).
    PhotosWithoutTitle { count: usize },
    /// Photos hors de la numérotation du paramètre prédéfini, placées à la fin.
    OutOfSequence { files: Vec<String> },
    /// Photos dont le profil colorimétrique n'est pas sRGB.
    NonSrgb { files: Vec<String> },
}

impl std::fmt::Display for ProjectWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let plural = |n: usize| if n > 1 { "photos" } else { "photo" };
        match self {
            Self::PhotosWithoutTitle { count } => {
                write!(
                    f,
                    "{count} {} sans titre (aucun titre affiché).",
                    plural(*count)
                )
            }
            Self::OutOfSequence { files } => write!(
                f,
                "{} {} hors numérotation, placée(s) à la fin : {}.",
                files.len(),
                plural(files.len()),
                files.join(", ")
            ),
            Self::NonSrgb { files } => write!(
                f,
                "{} {} dont le profil colorimétrique n'est pas sRGB : {}.",
                files.len(),
                plural(files.len()),
                files.join(", ")
            ),
        }
    }
}

/// Ce que le moteur de rendu reçoit.
pub struct RenderInputs {
    pub photos: Vec<PhotoItem>,
    /// Photos illisibles : signalées, pas fatales (§9.3).
    pub skipped: Vec<SkippedPhoto>,
    pub overlays: Overlays,
    pub outro: OutroSpec,
}

impl Project {
    /// Nouveau projet pour un dossier lu. `credits` : `Lightroom` lit titres et auteurs dans les
    /// fichiers ; `Manual` les laisse vides. Titre et auteur du diaporama sont proposés (§4.6).
    pub fn from_scan(scan: &SourceScan, read_at: String, credits: CreditsSource) -> Self {
        let photos = scan
            .photos
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut photo = ProjectPhoto::from_source(s);
                photo.order = i as u32 + 1;
                photo
            })
            .collect();
        let mut project = Self {
            format: FORMAT.to_string(),
            version: VERSION,
            source_folder: scan.folder.clone(),
            read_at,
            credits_source: credits,
            slideshow: Slideshow {
                title: propose_title(&scan.folder),
                ..Slideshow::default()
            },
            photos,
            music: None,
            presentation: Presentation::default(),
        };
        project.refresh_from_files();
        if credits == CreditsSource::Lightroom
            && let Some(name) = propose_author(&project.photos).name()
        {
            project.slideshow.author = name.to_string();
        }
        project
    }

    /// Chemin d'une photo du projet (voir `resolve_photo_path`).
    pub fn photo_path(&self, photo: &ProjectPhoto) -> PathBuf {
        resolve_photo_path(&self.source_folder, &photo.file)
    }

    /// Relit les en-têtes des fichiers pour marquer les profils non sRGB seulement (titres et
    /// auteurs du projet inchangés).
    pub fn refresh_color_flags(&mut self) {
        let metas = read_all(&self.source_folder, &self.photos);
        for (photo, meta) in self.photos.iter_mut().zip(metas) {
            photo.non_srgb = meta.non_srgb;
        }
    }

    /// Relit les en-têtes des fichiers : marque les profils non sRGB ; en mode Lightroom,
    /// remet titre et auteur des photos dont le titre n'a pas été modifié par le membre.
    pub fn refresh_from_files(&mut self) {
        let metas = read_all(&self.source_folder, &self.photos);
        let lightroom = self.credits_source == CreditsSource::Lightroom;
        for (photo, meta) in self.photos.iter_mut().zip(metas) {
            photo.non_srgb = meta.non_srgb;
            if lightroom && !photo.title_edited {
                // Une suggestion (D-41) est gardée, sauf si le fichier porte maintenant un
                // vrai titre.
                if photo.title_suggested && meta.title.is_none() {
                    photo.creator = meta.creator;
                    continue;
                }
                photo.title = meta.title;
                photo.title_suggested = false;
                photo.creator = meta.creator;
            }
        }
    }

    /// Propose un titre (D-41, voir [`crate::suggest`]) aux photos retenues qui n'en ont pas, y
    /// compris celles dont le membre a effacé le titre : la demande est explicite et chaque
    /// suggestion reste à valider. Ne touche jamais un titre existant.
    /// Retourne le nombre de suggestions posées.
    pub fn suggest_missing_titles(&mut self) -> usize {
        let wanted: Vec<usize> = self
            .photos
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.excluded && p.title.as_deref().is_none_or(|t| t.trim().is_empty()))
            .map(|(i, _)| i)
            .collect();
        if wanted.is_empty() {
            return 0;
        }
        let subset: Vec<ProjectPhoto> = wanted.iter().map(|&i| self.photos[i].clone()).collect();
        let metas = read_all(&self.source_folder, &subset);
        let mut count = 0;
        for (&i, meta) in wanted.iter().zip(&metas) {
            if let Some(title) = crate::suggest::suggest_title(meta, &self.photos[i].file) {
                let photo = &mut self.photos[i];
                photo.title = Some(title);
                photo.title_suggested = true;
                photo.title_edited = false;
                count += 1;
            }
        }
        count
    }

    /// Valide le titre suggéré d'une photo : il devient le titre du membre. `false` si la
    /// photo n'existe pas ou n'a pas de suggestion.
    pub fn accept_suggested_title(&mut self, file: &str) -> bool {
        match self
            .photos
            .iter_mut()
            .find(|p| p.file == file && p.title_suggested)
        {
            Some(photo) => {
                photo.title_suggested = false;
                photo.title_edited = true;
                true
            }
            None => false,
        }
    }

    /// Valide tous les titres suggérés. Retourne leur nombre.
    pub fn accept_all_suggested_titles(&mut self) -> usize {
        let mut count = 0;
        for photo in self.photos.iter_mut().filter(|p| p.title_suggested) {
            photo.title_suggested = false;
            photo.title_edited = true;
            count += 1;
        }
        count
    }

    /// Titres suggérés en attente de validation, parmi les photos retenues.
    pub fn suggested_titles_count(&self) -> usize {
        self.included().filter(|p| p.title_suggested).count()
    }

    /// Choix « Utiliser les titres et l'auteur de Lightroom » / « Saisir moi-même » (D-33).
    /// `Manual` met de côté les titres et auteurs de Lightroom (les titres saisis par le membre
    /// restent) ; `Lightroom` les relit dans les fichiers.
    pub fn set_credits_source(&mut self, mode: CreditsSource) {
        self.credits_source = mode;
        match mode {
            CreditsSource::Manual => {
                for photo in &mut self.photos {
                    photo.creator = None;
                    if !photo.title_edited && !photo.title_suggested {
                        photo.title = None;
                    }
                }
            }
            CreditsSource::Lightroom => self.refresh_from_files(),
        }
    }

    /// Photos retenues (non exclues), dans l'ordre.
    pub fn included(&self) -> impl Iterator<Item = &ProjectPhoto> {
        self.photos.iter().filter(|p| !p.excluded)
    }

    /// « Musique : Titre — Artiste » ; seulement le titre ou seulement l'artiste si un seul est
    /// connu ; `None` si aucun. Les étiquettes du projet sont celles que le membre a confirmées.
    pub fn music_credit(&self) -> Option<String> {
        let music = self.music.as_ref()?;
        let known = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let credit = match (known(&music.title), known(&music.artist)) {
            (Some(t), Some(a)) => format!("{t} — {a}"),
            (Some(x), None) | (None, Some(x)) => x,
            (None, None) => return None,
        };
        Some(format!("Musique : {credit}"))
    }

    /// Texte de la page de fin tel qu'il sera dessiné : vide si la page est désactivée.
    pub fn end_text(&self) -> String {
        if !self.presentation.end_page.enabled {
            return String::new();
        }
        crate::compose::end_text_lines(&self.presentation.end_page.text).join("\n")
    }

    /// Crédit musical de la page de fin : `None` si la page est désactivée.
    pub fn end_credit(&self) -> Option<String> {
        self.presentation
            .end_page
            .enabled
            .then(|| self.music_credit())
            .flatten()
    }

    /// Vrai si la clôture montre une page de fin (activée, avec un texte ou un crédit).
    pub fn has_end_page(&self) -> bool {
        !self.end_text().is_empty() || self.end_credit().is_some()
    }

    /// Ce qui empêche de générer la vidéo.
    pub fn blocking_issues(&self) -> Vec<BlockingIssue> {
        let mut issues = Vec::new();
        if self.slideshow.title.trim().is_empty() {
            issues.push(BlockingIssue::EmptyTitle);
        }
        if self.slideshow.author.trim().is_empty() {
            issues.push(BlockingIssue::EmptyAuthor);
        }
        if self.included().next().is_none() {
            issues.push(BlockingIssue::NoPhotos);
        }
        issues
    }

    /// Avertissements non bloquants.
    pub fn warnings(&self) -> Vec<ProjectWarning> {
        let mut warnings = Vec::new();
        if self.presentation.show_photo_titles {
            let count = self
                .included()
                .filter(|p| p.title.as_deref().is_none_or(|t| t.trim().is_empty()))
                .count();
            if count > 0 {
                warnings.push(ProjectWarning::PhotosWithoutTitle { count });
            }
        }
        let files_where = |pred: &dyn Fn(&ProjectPhoto) -> bool| -> Vec<String> {
            self.included()
                .filter(|p| pred(p))
                .map(|p| p.file.clone())
                .collect()
        };
        let out = files_where(&|p| p.out_of_sequence());
        if !out.is_empty() {
            warnings.push(ProjectWarning::OutOfSequence { files: out });
        }
        let non_srgb = files_where(&|p| p.non_srgb);
        if !non_srgb.is_empty() {
            warnings.push(ProjectWarning::NonSrgb { files: non_srgb });
        }
        warnings
    }

    /// Photos retenues (avec leur titre), textes de la vidéo et clôture, pour le rendu.
    pub fn render_inputs(&self) -> Result<RenderInputs, ProjectError> {
        let resolver = PhotoPathResolver::new(&self.source_folder);
        let files: Vec<ExternalPhoto> = self
            .included()
            .map(|p| ExternalPhoto {
                path: resolver.resolve(&p.file),
                id: Some(p.file.clone()),
                author: p.creator.clone(),
                title: p.title.clone(),
            })
            .collect();
        if files.is_empty() {
            return Err(ProjectError::NoPhotos);
        }
        let set = crate::photos::from_files(&self.source_folder, files, &self.slideshow.title)?;
        let outro = OutroSpec::for_page(self.has_end_page());
        Ok(RenderInputs {
            photos: set.photos,
            skipped: set.skipped,
            overlays: Overlays {
                slideshow_title: self.slideshow.title.clone(),
                slideshow_author: self.slideshow.author.clone(),
                subtitle: self.slideshow.subtitle.clone(),
                music_credit: self.end_credit(),
                end_text: self.end_text(),
                background: self.presentation.background,
                show_photo_titles: self.presentation.show_photo_titles,
                photo_title_corner: self.presentation.photo_title_corner,
            },
            outro,
        })
    }

    // -----------------------------------------------------------------------------------------
    // Lecture, validation, écriture

    /// Analyse et valide le texte d'un `project.json`. Version majeure inconnue refusée ; champs
    /// inconnus ignorés.
    pub fn parse(text: &str) -> Result<Self, ProjectError> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|e| ProjectError::Corrupt(e.to_string()))?;
        let object = value.as_object().ok_or(ProjectError::WrongFormat)?;
        if object.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
            return Err(ProjectError::WrongFormat);
        }
        match object.get("version") {
            Some(v) => match v.as_u64() {
                Some(n) if n == u64::from(VERSION) => {}
                Some(n) => return Err(ProjectError::UnsupportedVersion(n)),
                None => return Err(ProjectError::Invalid("version illisible".into())),
            },
            None => return Err(ProjectError::Invalid("version absente".into())),
        }
        let mut project: Self =
            serde_json::from_value(value).map_err(|e| ProjectError::Corrupt(e.to_string()))?;
        project.validate()?;
        Ok(project)
    }

    /// Validation stricte et normalisation (NFC, longueurs, ordre).
    fn validate(&mut self) -> Result<(), ProjectError> {
        if self.photos.len() > MAX_PHOTOS {
            return Err(ProjectError::Invalid(format!(
                "plus de {MAX_PHOTOS} photos"
            )));
        }
        let clean = |s: &mut String| {
            *s = metadata::clean_string(s).unwrap_or_default();
        };
        clean(&mut self.slideshow.title);
        clean(&mut self.slideshow.author);
        clean(&mut self.slideshow.subtitle);
        self.presentation.end_page.text = limit_end_text(&self.presentation.end_page.text);

        let mut seen = std::collections::HashSet::new();
        for photo in &mut self.photos {
            photo.file = crate::text::nfc(&photo.file);
            let f = &photo.file;
            // F-8 : un seul composant de nom, sans `:` (Windows : `C:x.jpg` remplace la base du
            // chemin, `0001.jpg:flux` désigne un flux de données alternatif).
            let single_component = {
                let mut components = Path::new(f).components();
                matches!(components.next(), Some(std::path::Component::Normal(_)))
                    && components.next().is_none()
            };
            if f.is_empty()
                || f.chars().count() > 255
                || f == "."
                || f == ".."
                || f.contains(['/', '\\', '\0', ':'])
                || !single_component
            {
                return Err(ProjectError::Invalid(format!(
                    "nom de fichier invalide : « {f} »"
                )));
            }
            if !seen.insert(photo.file.clone()) {
                return Err(ProjectError::Invalid(format!(
                    "photo en double : « {} »",
                    photo.file
                )));
            }
            photo.title = photo.title.take().and_then(|t| metadata::clean_string(&t));
            photo.creator = photo
                .creator
                .take()
                .and_then(|t| metadata::clean_string(&t));
        }
        // Ordre : par rang (stable), puis renumérotation 1..n.
        self.photos.sort_by_key(|p| p.order);
        for (i, photo) in self.photos.iter_mut().enumerate() {
            photo.order = i as u32 + 1;
        }
        if let Some(music) = &mut self.music {
            music.title = music.title.take().and_then(|t| metadata::clean_string(&t));
            music.artist = music.artist.take().and_then(|t| metadata::clean_string(&t));
            if music.path.chars().count() > 4 * MAX_STRING_CHARS {
                return Err(ProjectError::Invalid("chemin de musique trop long".into()));
            }
        }
        Ok(())
    }
}

/// Texte de la page de fin normalisé : NFC, fins de ligne `\n`, [`END_MAX_LINES`] lignes et
/// [`END_MAX_CHARS`] caractères au plus.
pub fn limit_end_text(text: &str) -> String {
    let text = crate::text::nfc(&text.replace('\r', ""));
    let lines: Vec<&str> = text.split('\n').take(END_MAX_LINES).collect();
    lines
        .join("\n")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(END_MAX_CHARS)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// Métadonnées de toutes les photos (en parallèle) ; illisible : valeurs vides.
fn read_all(folder: &Path, photos: &[ProjectPhoto]) -> Vec<metadata::PhotoMetadata> {
    let resolver = PhotoPathResolver::new(folder);
    photos
        .par_iter()
        .map(|photo| metadata::read_file(&resolver.resolve(&photo.file)).unwrap_or_default())
        .collect()
}

/// Résout les noms de photos du dossier. Si le nom NFC enregistré n'existe pas tel quel (système
/// de fichiers sensible à la normalisation Unicode), cherche le fichier de même nom NFC dans un
/// index construit **une seule fois** (F-13 : un `read_dir` par photo absente était quadratique).
struct PhotoPathResolver<'a> {
    folder: &'a Path,
    nfc_index: std::sync::OnceLock<std::collections::HashMap<String, PathBuf>>,
}

impl<'a> PhotoPathResolver<'a> {
    fn new(folder: &'a Path) -> Self {
        Self {
            folder,
            nfc_index: std::sync::OnceLock::new(),
        }
    }

    fn resolve(&self, file: &str) -> PathBuf {
        let direct = self.folder.join(file);
        if direct.exists() {
            return direct;
        }
        let index = self.nfc_index.get_or_init(|| {
            std::fs::read_dir(self.folder)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| {
                    (
                        crate::text::nfc(&entry.file_name().to_string_lossy()),
                        entry.path(),
                    )
                })
                .collect()
        });
        index.get(file).cloned().unwrap_or(direct)
    }
}

/// Chemin d'une photo du dossier (voir [`PhotoPathResolver`]).
fn resolve_photo_path(folder: &Path, file: &str) -> PathBuf {
    PhotoPathResolver::new(folder).resolve(file)
}

/// Lit un `project.json` (sans mise en quarantaine : l'erreur est renvoyée telle quelle).
pub fn load_file(path: &Path) -> Result<Project, ProjectError> {
    let text = std::fs::read_to_string(path)?;
    Project::parse(&text)
}

#[derive(Debug, PartialEq)]
pub enum LoadOutcome {
    /// Pas encore de projet pour ce dossier.
    Missing,
    Loaded(Box<Project>),
    /// Fichier illisible ou invalide : renommé `project.json.corrupt`.
    Quarantined,
}

/// Charge `dir/project.json`. Un fichier corrompu est renommé `project.json.corrupt` (comme
/// `settings.json`). Une version plus récente n'est **pas** mise de côté : l'erreur est
/// renvoyée et le fichier reste intact.
pub fn load_or_quarantine(dir: &Path) -> Result<LoadOutcome, ProjectError> {
    let path = dir.join(PROJECT_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(LoadOutcome::Missing),
        Err(err) => return Err(ProjectError::Io(err)),
    };
    match Project::parse(&text) {
        Ok(project) => Ok(LoadOutcome::Loaded(Box::new(project))),
        Err(err @ ProjectError::UnsupportedVersion(_)) => Err(err),
        Err(_) => {
            let _ = std::fs::rename(&path, dir.join("project.json.corrupt"));
            Ok(LoadOutcome::Quarantined)
        }
    }
}

/// Écriture atomique de `dir/project.json` (fichier temporaire puis renommage).
pub fn save(dir: &Path, project: &Project) -> Result<(), ProjectError> {
    std::fs::create_dir_all(dir)?;
    let json =
        serde_json::to_vec_pretty(project).map_err(|e| ProjectError::Corrupt(e.to_string()))?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&json)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join(PROJECT_FILE))
        .map_err(|err| ProjectError::Io(err.error))?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Chemins (§5.2)

/// Racine des données de l'application (`<data_dir>/CPAL Diaporama`), la même que les réglages.
pub fn default_data_dir() -> Result<PathBuf, ProjectError> {
    crate::data_root().ok_or(ProjectError::NoDataDir)
}

/// FNV-1a 64 bits.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Identifiant stable d'un projet : FNV-1a 64 du chemin canonique du dossier, en hexadécimal
/// (16 chiffres).
pub fn project_id(source_folder: &Path) -> String {
    let canonical = std::fs::canonicalize(source_folder).unwrap_or_else(|_| source_folder.into());
    format!("{:016x}", fnv1a64(canonical.to_string_lossy().as_bytes()))
}

/// `<racine>/projects/<id>/` pour un dossier source (`racine` = [`default_data_dir`]).
pub fn project_dir(data_root: &Path, source_folder: &Path) -> PathBuf {
    data_root.join("projects").join(project_id(source_folder))
}

/// Date et heure actuelles en ISO 8601 UTC (`2026-11-29T19:03:00Z`).
pub fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    rfc3339_from_unix(secs)
}

pub fn rfc3339_from_unix(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Jour civil depuis l'époque (algorithme de H. Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a_known_vectors() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a64(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn rfc3339_known_dates() {
        assert_eq!(rfc3339_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_from_unix(1_795_964_580), "2026-11-29T15:03:00Z");
        assert_eq!(rfc3339_from_unix(951_782_400), "2000-02-29T00:00:00Z");
    }

    fn photo(file: &str, creator: Option<&str>) -> ProjectPhoto {
        ProjectPhoto {
            file: file.into(),
            order: 0,
            title: None,
            creator: creator.map(Into::into),
            title_edited: false,
            title_suggested: false,
            excluded: false,
            new: false,
            non_srgb: false,
        }
    }

    #[test]
    fn propose_author_cases() {
        assert_eq!(propose_author(&[]), AuthorProposal::None);
        assert_eq!(propose_author(&[photo("a", None)]), AuthorProposal::None);
        assert_eq!(
            propose_author(&[
                photo("a", Some("X")),
                photo("b", None),
                photo("c", Some("X"))
            ]),
            AuthorProposal::Single("X".into())
        );
        // Majorité, autres triés par fréquence.
        let p = propose_author(&[
            photo("a", Some("A")),
            photo("b", Some("B")),
            photo("c", Some("B")),
            photo("d", Some("C")),
            photo("e", Some("B")),
            photo("f", Some("C")),
        ]);
        assert_eq!(
            p,
            AuthorProposal::Majority {
                name: "B".into(),
                count: 3,
                others: vec![("C".into(), 2), ("A".into(), 1)]
            }
        );
        // Égalité : le premier dans l'ordre.
        let p = propose_author(&[photo("a", Some("Z")), photo("b", Some("Y"))]);
        assert_eq!(p.name(), Some("Z"));
        // Les photos exclues ne comptent pas.
        let mut excluded = photo("a", Some("Z"));
        excluded.excluded = true;
        assert_eq!(
            propose_author(&[excluded, photo("b", Some("Y"))]),
            AuthorProposal::Single("Y".into())
        );
    }
}
