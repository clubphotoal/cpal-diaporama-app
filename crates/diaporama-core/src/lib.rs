//! Logique de CPAL Diaporama, sans interface : de « photos + musique » à une vidéo synchronisée.
//!
//! Chaîne : [`audio`] (durée exacte, forme d'onde) → [`tags`] (musique) → [`photos`]
//! (inventaire, ordre) → [`timeline`] (répartition en trames entières) → [`compose`] (rendu
//! d'une trame) → [`render`] (ffmpeg, vérification) ; [`loudness`] : niveau sonore du club
//! (mesure, gain, étiquette, anomalies).
//!
//! Dossier source et projet : [`source`] (lecture du dossier exporté), [`metadata`] (XMP/IPTC/ICC
//! des JPEG), [`suggest`] (titres suggérés, D-41), [`project`] (modèle, validation,
//! `project.json`).
//!
//! Réseau : aucun. Ce crate ne fait aucun accès réseau.

pub mod audio;
pub mod compose;
pub mod loudness;
pub mod metadata;
pub mod output;
pub mod photos;
pub mod project;
pub mod render;
pub mod settings;
pub mod source;
pub mod suggest;
pub mod tags;
pub mod text;
pub mod timeline;

/// Définition de sortie (projection : 1080p).
pub const OUTPUT_WIDTH: u32 = 1920;
pub const OUTPUT_HEIGHT: u32 = 1080;
/// Définition de l'aperçu (MP4 dans le cache).
pub const PREVIEW_WIDTH: u32 = 960;
pub const PREVIEW_HEIGHT: u32 = 540;
/// Cadence fixe : 30 i/s (1080p30 ; ni choix de cadence ni MOV, décision E8).
pub const FPS: u32 = 30;

/// Nom et version, pour l'écran « À propos ».
pub const APP_NAME: &str = "cpal-diaporama";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Nom du dossier des données de l'application (plan §5.2).
pub const DATA_DIR_NAME: &str = "CPAL Diaporama";

/// Racine unique des fichiers de l'application : `<dirs::data_dir()>/CPAL Diaporama/`
/// (`settings.json`, `projects/`, `cache/`, `logs/`).
pub fn data_root() -> Option<std::path::PathBuf> {
    dirs::data_dir().map(|dir| dir.join(DATA_DIR_NAME))
}
