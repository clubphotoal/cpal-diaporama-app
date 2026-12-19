//! Modèle de vue envoyé à l'interface : miroirs de `app/src/lib/types.ts`. Construit à partir du
//! projet du moteur (`diaporama_core::project`) et de ce que la grille affiche en plus (taille de
//! la photo, date de prise de vue).

use std::collections::HashMap;

use diaporama_core::loudness::{Anomaly, Gain, SoundReport, SourceLoudness};
use diaporama_core::photos::PhotoItem;
use diaporama_core::project::{CreditsSource, Presentation, Project, Slideshow};
use serde::Serialize;

use crate::updates::UpdateMode;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PhotoView {
    pub file: String,
    pub order: u32,
    pub title: Option<String>,
    pub creator: Option<String>,
    pub title_edited: bool,
    /// Titre proposé par l'application (D-41), à valider.
    pub title_suggested: bool,
    pub excluded: bool,
    pub is_new: bool,
    pub non_srgb: bool,
    pub out_of_sequence: bool,
    pub width: u32,
    pub height: u32,
    pub taken_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MusicView {
    pub path: String,
    pub file_name: String,
    pub duration_s: f64,
    pub audible_duration_s: f64,
    pub audible_start_s: f64,
    pub waveform: Vec<f32>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub tags_confirmed: bool,
    /// Copie dans le cache, lue par l'interface via le protocole d'asset.
    pub playback_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectView {
    pub source_folder: String,
    pub folder_name: String,
    pub ignored_files: usize,
    pub read_at: String,
    pub credits_source: CreditsSource,
    pub slideshow: Slideshow,
    pub author_confirmed: bool,
    pub photos: Vec<PhotoView>,
    pub music: Option<MusicView>,
    pub presentation: Presentation,
}

/// Résultat de « Suggérer les titres manquants » (D-41).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SuggestResult {
    pub suggested: usize,
    /// Photos retenues encore sans titre après la suggestion.
    pub still_untitled: usize,
    /// Projet relu : les titres suggérés y figurent.
    pub project: ProjectView,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RereadResult {
    pub project: ProjectView,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppInfo {
    pub version: String,
    pub preset_version: String,
    pub os: &'static str,
    pub translocated: bool,
    /// Dossier proposé à l'enregistrement : dernier dossier de sortie, sinon Vidéos / Films.
    pub videos_dir: String,
    pub last_source_folder: Option<String>,
    /// Auteur par défaut des diaporamas (« Paramètres ») ; vide = non configuré.
    pub default_author: String,
    /// Première ligne de `ffmpeg -version`, `None` s'il est introuvable.
    pub ffmpeg: Option<String>,
    /// Message en français quand ffmpeg manque.
    pub ffmpeg_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobName {
    Preview,
    Video,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Running,
    Done,
    Cancelled,
    Error,
}

/// Événement `render-progress`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProgressEvent {
    pub job: JobName,
    pub state: JobState,
    pub percent: f64,
    pub eta_s: Option<f64>,
    pub output: Option<String>,
    pub size_bytes: Option<u64>,
    pub duration_s: Option<f64>,
    pub message: Option<String>,
    /// Aperçu terminé alors que le projet a été modifié depuis son lancement (M-9) : l'interface
    /// ne l'annonce pas « prêt ».
    pub stale: bool,
    /// Bilan sonore de la vidéo produite (état `done`, D-40) : jamais une cause d'échec.
    pub sound: Option<SoundReport>,
}

/// Niveau sonore de la musique choisie (carte Musique, liste de contrôle) : mesure de la plage
/// audible entière, en prévention ; c'est la mesure au rendu qui fait foi pour le gain (D-40).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MusicSound {
    /// Fichier mesuré : l'interface ignore un résultat arrivé après un changement de musique.
    pub path: String,
    /// `None` : non mesurable (la musique sera utilisée telle quelle).
    pub source: Option<SourceLoudness>,
    pub gain: Option<Gain>,
    /// Anomalies de la source (`clipping`, `quieter`, `very_low`, `long_silence`, `unmeasured`).
    pub anomalies: Vec<Anomaly>,
}

/// Verdict d'une vidéo (« Vérifier le son de vidéos… »).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VideoSoundCheck {
    /// Nom du fichier (affiché), jamais réutilisé comme chemin par l'interface.
    pub name: String,
    /// Une phrase.
    pub verdict: String,
    pub anomalies: Vec<Anomaly>,
}

/// Événement `sound://progress` de « Vérifier le son de vidéos… ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SoundProgress {
    pub done: usize,
    pub total: usize,
}

impl ProgressEvent {
    /// Joint le bilan sonore (événement `done`).
    pub fn with_sound(mut self, sound: Option<SoundReport>) -> Self {
        self.sound = sound;
        self
    }

    fn base(job: JobName, state: JobState) -> Self {
        Self {
            job,
            state,
            percent: 0.0,
            eta_s: None,
            output: None,
            size_bytes: None,
            duration_s: None,
            message: None,
            stale: false,
            sound: None,
        }
    }

    pub fn running(job: JobName, percent: f64, eta_s: Option<f64>) -> Self {
        Self {
            percent,
            eta_s,
            ..Self::base(job, JobState::Running)
        }
    }

    pub fn done(job: JobName, output: String, size_bytes: u64, duration_s: f64) -> Self {
        Self {
            percent: 100.0,
            output: Some(output),
            size_bytes: Some(size_bytes),
            duration_s: Some(duration_s),
            ..Self::base(job, JobState::Done)
        }
    }

    pub fn cancelled(job: JobName) -> Self {
        Self::base(job, JobState::Cancelled)
    }

    pub fn error(job: JobName, message: String) -> Self {
        Self {
            message: Some(message),
            ..Self::base(job, JobState::Error)
        }
    }
}

/// Taille de repli d'une photo dont l'en-tête n'a pas pu être lu (affichage 3:2).
const FALLBACK_SIZE: (u32, u32) = (1500, 1000);

pub fn build_project_view(
    project: &Project,
    items: &HashMap<String, PhotoItem>,
    ignored_files: usize,
    author_confirmed: bool,
    music: Option<MusicView>,
) -> ProjectView {
    let photos = project
        .photos
        .iter()
        .map(|p| {
            let item = items.get(&p.file);
            let (width, height) = item.map_or(FALLBACK_SIZE, |i| (i.width, i.height));
            PhotoView {
                file: p.file.clone(),
                order: p.order,
                title: p.title.clone(),
                creator: p.creator.clone(),
                title_edited: p.title_edited,
                title_suggested: p.title_suggested,
                excluded: p.excluded,
                is_new: p.new,
                non_srgb: p.non_srgb,
                out_of_sequence: p.out_of_sequence(),
                width,
                height,
                taken_at: item.and_then(|i| i.taken),
            }
        })
        .collect();
    ProjectView {
        source_folder: project.source_folder.to_string_lossy().into_owned(),
        folder_name: project
            .source_folder
            .file_name()
            .map(|n| diaporama_core::text::nfc(&n.to_string_lossy()))
            .unwrap_or_default(),
        ignored_files,
        read_at: project.read_at.clone(),
        credits_source: project.credits_source,
        slideshow: project.slideshow.clone(),
        author_confirmed,
        photos,
        music,
        presentation: project.presentation.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diaporama_core::project::{CreditsSource, ProjectPhoto};
    use std::path::PathBuf;

    fn project() -> Project {
        let photo = |file: &str, order: u32| ProjectPhoto {
            file: file.into(),
            order,
            title: Some("Titre".into()),
            creator: None,
            title_edited: false,
            title_suggested: order == 1,
            excluded: order == 2,
            new: order == 3,
            non_srgb: false,
        };
        Project {
            format: diaporama_core::project::FORMAT.into(),
            version: diaporama_core::project::VERSION,
            source_folder: PathBuf::from("/photos/Sortie d'automne"),
            read_at: "2026-11-29T00:00:00Z".into(),
            credits_source: CreditsSource::Lightroom,
            slideshow: Slideshow::default(),
            photos: vec![
                photo("0001.jpg", 1),
                photo("0002.jpg", 2),
                photo("hors.jpg", 3),
            ],
            music: None,
            presentation: Presentation::default(),
        }
    }

    #[test]
    fn view_carries_flags_and_json_shape() {
        let view = build_project_view(&project(), &HashMap::new(), 3, false, None);
        assert_eq!(view.folder_name, "Sortie d'automne");
        assert_eq!(view.ignored_files, 3);
        assert!(!view.author_confirmed);
        assert!(view.photos[0].title_suggested && !view.photos[1].title_suggested);
        assert!(view.photos[1].excluded);
        assert!(view.photos[2].is_new);
        assert!(view.photos[2].out_of_sequence);
        assert!(!view.photos[0].out_of_sequence);
        assert_eq!((view.photos[0].width, view.photos[0].height), FALLBACK_SIZE);

        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["credits_source"], "lightroom");
        assert_eq!(json["presentation"]["photo_title_corner"], "top_left");
        assert_eq!(json["photos"][0]["taken_at"], serde_json::Value::Null);
        assert!(json["music"].is_null());
    }

    #[test]
    fn progress_events_serialize_like_the_front_expects() {
        let json = serde_json::to_value(ProgressEvent::done(
            JobName::Video,
            "/v/a.mp4".into(),
            10,
            5.5,
        ))
        .unwrap();
        assert_eq!(json["job"], "video");
        assert_eq!(json["state"], "done");
        assert_eq!(json["percent"], 100.0);
        assert_eq!(json["size_bytes"], 10);
        let json =
            serde_json::to_value(ProgressEvent::error(JobName::Preview, "x".into())).unwrap();
        assert_eq!(json["state"], "error");
        assert_eq!(json["message"], "x");
        assert!(json["output"].is_null());
    }
}

/// Mise à jour trouvée (miroir de `UpdateInfo` dans `types.ts`). Les notes sont du texte brut.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub prerelease: bool,
    pub notes: String,
    pub date: Option<String>,
}

/// État des mises à jour (miroir de `UpdateStatus`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdateStatus {
    pub supported: bool,
    pub mode: UpdateMode,
    pub current_version: String,
    pub last_check: Option<u64>,
    pub available: Option<UpdateInfo>,
    /// Installée : il ne reste qu'à redémarrer (`available` décrit alors la version installée).
    pub restart_required: bool,
}

/// Événement `update://progress` (miroir de `UpdateProgress`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdateProgress {
    /// `download`, `install` ou `done`.
    pub phase: &'static str,
    pub downloaded: u64,
    pub total: Option<u64>,
}
