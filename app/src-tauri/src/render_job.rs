//! Rendu : construction du travail du moteur à partir du projet et de la musique, exécution
//! (bloquante, dans un fil dédié), progression et traduction des erreurs en français.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use diaporama_core::FPS;
use diaporama_core::audio::AudioInfo;
use diaporama_core::photos::{self, PhotosError, SkippedPhoto};
use diaporama_core::project::{Project, ProjectError};
use diaporama_core::render::{self, FfmpegTools, Quality, RenderError, RenderJob};
use diaporama_core::timeline::{self, IntroSpec};
use tokio_util::sync::CancellationToken;

use crate::views::{JobName, ProgressEvent};

/// Ce qui empêche de lancer, en une phrase (un seul message, le premier problème).
pub fn blocking_message(project: &Project, author_confirmed: bool) -> Option<String> {
    if let Some(issue) = project.blocking_issues().first() {
        return Some(issue.to_string());
    }
    (!author_confirmed).then(|| "Confirmez l'auteur du diaporama avant de créer la vidéo.".into())
}

/// Travail du moteur : photos retenues, chronologie (E4 : jamais de photo retirée en silence),
/// musique audible. `preview` : définition 540p.
pub fn build_job(
    project: &Project,
    music: Option<&AudioInfo>,
    author_confirmed: bool,
    preview: bool,
    output: PathBuf,
) -> Result<RenderJob, String> {
    if let Some(message) = blocking_message(project, author_confirmed) {
        return Err(message);
    }
    let info = music.ok_or("Choisissez une musique avant de créer la vidéo.")?;
    if !info.path.is_file() {
        return Err("Le fichier de musique est introuvable : choisissez-le de nouveau.".into());
    }
    if !project.source_folder.is_dir() {
        return Err("Le dossier d'images est introuvable : il a été déplacé, renommé ou débranché. Choisissez-le de nouveau.".into());
    }
    let inputs = project.render_inputs().map_err(|e| match e {
        ProjectError::Photos(PhotosError::NoPhotos) => {
            "Aucune des photos retenues n'est lisible. Relisez le dossier d'images ou choisissez-le de nouveau.".to_string()
        }
        other => other.to_string(),
    })?;
    // Jamais de photo retirée en silence : une photo disparue ou illisible arrête la création.
    if let Some(message) = skipped_message(&inputs.skipped) {
        tracing::warn!(
            "{} photo(s) illisible(s) ou disparue(s)",
            inputs.skipped.len()
        );
        return Err(message);
    }
    // M-11 : une photo tronquée (export Lightroom en cours, copie interrompue) est refusée tout
    // de suite, avec son nom, et non après de longues minutes de rendu.
    let undecodable = photos::find_undecodable(&inputs.photos);
    if let Some(message) = undecodable_message(&inputs.photos, &undecodable) {
        for (_, e) in &undecodable {
            tracing::warn!("photo illisible : {e}");
        }
        return Err(message);
    }
    let params = timeline::TimelineParams {
        fps: FPS,
        ..timeline::TimelineParams::default()
    };
    let tl = timeline::plan(info.slideshow_frames(FPS), inputs.photos.len(), &params)
        .map_err(|e| e.to_string())?;
    Ok(RenderJob {
        audio_path: info.path.clone(),
        audio_start: info.audible_start,
        audio_end: info.audible_end,
        audio_duration_s: info.audible_duration_s(),
        photos: inputs.photos,
        timeline: tl,
        overlays: inputs.overlays,
        intro: IntroSpec::default(),
        outro: inputs.outro,
        quality: if preview {
            Quality::Preview
        } else {
            Quality::Final
        },
        output,
    })
}

/// Message en français pour les photos qui ne se décodent pas (au plus trois noms cités).
pub fn undecodable_message(
    items: &[photos::PhotoItem],
    bad: &[(usize, PhotosError)],
) -> Option<String> {
    if bad.is_empty() {
        return None;
    }
    let mut indexes: Vec<usize> = bad.iter().map(|(i, _)| *i).collect();
    indexes.sort_unstable();
    let names: Vec<String> = indexes
        .iter()
        .take(3)
        .filter_map(|&i| items.get(i)?.path.file_name())
        .map(|n| format!("« {} »", n.to_string_lossy()))
        .collect();
    let more = indexes.len().saturating_sub(names.len());
    let list = if more > 0 {
        format!("{} et {more} autre(s)", names.join(", "))
    } else {
        names.join(", ")
    };
    let (subject, verb) = if indexes.len() == 1 {
        ("Une photo", "est illisible ou incomplète")
    } else {
        ("Des photos", "sont illisibles ou incomplètes")
    };
    Some(format!(
        "{subject} {verb} : {list}. L'export de Lightroom est peut-être encore en cours : attendez qu'il soit terminé, puis relisez le dossier d'images. Vous pouvez aussi retirer la photo du diaporama (la croix sur chaque photo)."
    ))
}

const MSG_DISK_FULL: &str = "Le disque est plein. Libérez de la place ou choisissez un autre dossier d'enregistrement, puis recommencez.";

/// Message en français quand des photos retenues ont disparu ou sont illisibles (jamais ignorées
/// en silence). Au plus trois noms de fichiers sont cités.
pub fn skipped_message(skipped: &[SkippedPhoto]) -> Option<String> {
    if skipped.is_empty() {
        return None;
    }
    let names: Vec<String> = skipped
        .iter()
        .take(3)
        .filter_map(|s| s.path.file_name())
        .map(|n| format!("« {} »", n.to_string_lossy()))
        .collect();
    let more = skipped.len().saturating_sub(names.len());
    let list = if more > 0 {
        format!("{} et {more} autre(s)", names.join(", "))
    } else {
        names.join(", ")
    };
    let (subject, verb) = if skipped.len() == 1 {
        ("Une photo", "est illisible ou a disparu du dossier")
    } else {
        ("Des photos", "sont illisibles ou ont disparu du dossier")
    };
    Some(format!(
        "{subject} {verb} : {list}. Relisez le dossier d'images, ou retirez-les du diaporama (la croix sur chaque photo), puis recommencez."
    ))
}

/// Message en français d'une erreur du moteur. Les détails d'ffmpeg vont dans les journaux.
pub fn map_render_error(error: &RenderError) -> String {
    match error {
        RenderError::Ffmpeg(detail) => {
            tracing::error!("ffmpeg : {detail}");
            "La création de la vidéo a échoué (erreur d'ffmpeg). Ouvrez les journaux depuis « À propos » pour les détails.".into()
        }
        RenderError::Verification(detail) => {
            tracing::error!("vérification : {detail}");
            "La vidéo produite n'a pas passé la vérification (durées ou images incohérentes). Aucun fichier n'a été laissé ; réessayez, ou ouvrez les journaux depuis « À propos ».".into()
        }
        RenderError::DiskFull => MSG_DISK_FULL.into(),
        RenderError::RenameFailed { part, source } => {
            tracing::error!("renommage final : {source}");
            format!(
                "La vidéo est terminée et vérifiée, mais n'a pas pu recevoir son nom définitif (un autre programme tient peut-être le fichier). Elle est conservée sous le nom « {} », dans le dossier d'enregistrement. Fermez l'autre programme, puis recommencez, ou renommez ce fichier en .mp4 vous-même.",
                part.display()
            )
        }
        RenderError::Io(e) => {
            tracing::error!("écriture : {e}");
            match e.kind() {
                std::io::ErrorKind::StorageFull => MSG_DISK_FULL.into(),
                std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
                    "Le dossier d'enregistrement n'est pas accessible en écriture. Choisissez-en un autre.".into()
                }
                std::io::ErrorKind::NotFound => {
                    "Le dossier d'enregistrement a disparu. Choisissez-en un autre.".into()
                }
                _ => "La vidéo n'a pas pu être écrite. Vérifiez le dossier d'enregistrement et l'espace disque, puis recommencez.".into(),
            }
        }
        other => other.to_string(),
    }
}

/// Exécute le rendu (bloquant) et renvoie l'événement final. `emit` reçoit la progression.
pub fn run(
    tools: &FfmpegTools,
    job: &RenderJob,
    name: JobName,
    cancel: &CancellationToken,
    emit: &(dyn Fn(ProgressEvent) + Send + Sync),
) -> ProgressEvent {
    emit(ProgressEvent::running(name, 0.0, None));
    let last = AtomicU64::new(0);
    let on_progress = |p: render::RenderProgress| {
        let percent = p.frame * 100 / p.total.max(1);
        if last.swap(percent, Ordering::Relaxed) != percent {
            emit(ProgressEvent::running(name, percent as f64, p.eta_s));
        }
    };
    match render::render(tools, job, &on_progress, cancel) {
        Ok(report) => {
            let size = std::fs::metadata(&job.output).map_or(0, |m| m.len());
            tracing::info!(duration_s = report.video_duration_s, size, "rendu terminé");
            ProgressEvent::done(
                name,
                job.output.to_string_lossy().into_owned(),
                size,
                report.video_duration_s,
            )
            .with_sound(report.sound)
        }
        Err(RenderError::Cancelled) => {
            tracing::info!("rendu annulé");
            ProgressEvent::cancelled(name)
        }
        Err(e) => ProgressEvent::error(name, map_render_error(&e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_errors_become_french_messages() {
        let disk = RenderError::InsufficientDisk {
            needed_bytes: 3_000_000_000,
            available_bytes: 1_000_000_000,
        };
        assert!(map_render_error(&disk).starts_with("Espace disque insuffisant"));
        assert!(map_render_error(&RenderError::DiskFull).contains("disque"));
        let ffmpeg = map_render_error(&RenderError::Ffmpeg("Error: secret détail".into()));
        assert!(ffmpeg.contains("ffmpeg") && !ffmpeg.contains("secret"));
        assert!(map_render_error(&RenderError::Verification("x".into())).contains("vérification"));
        assert!(map_render_error(&RenderError::FfmpegNotFound).contains("introuvable"));
    }

    #[test]
    fn rename_failure_says_where_the_video_is_kept() {
        let part = PathBuf::from("/v/sortie.mp4.cpal-part");
        let message = map_render_error(&RenderError::RenameFailed {
            part,
            source: std::io::Error::other("Os { code: 5 }"),
        });
        assert!(message.contains("/v/sortie.mp4.cpal-part"), "{message}");
        assert!(
            message.contains("conservée") && !message.contains("Os {"),
            "{message}"
        );
    }

    #[test]
    fn music_too_short_message_names_the_fix() {
        let e = timeline::TimelineError::MusicTooShort {
            n_photos: 180,
            remove: 40,
            min_audio_s: 540,
        };
        let m = e.to_string();
        assert!(
            m.contains("180") && m.contains("40") && m.contains("9:00"),
            "{m}"
        );
    }
}

#[cfg(test)]
mod message_tests {
    use super::*;
    use diaporama_core::photos::SkippedPhoto;

    fn skipped(names: &[&str]) -> Vec<SkippedPhoto> {
        names
            .iter()
            .map(|n| SkippedPhoto {
                path: PathBuf::from("/d").join(n),
                reason: "x".into(),
            })
            .collect()
    }

    #[test]
    fn skipped_photos_are_named_never_silent() {
        assert_eq!(skipped_message(&[]), None);
        let one = skipped_message(&skipped(&["0001.jpg"])).unwrap();
        assert!(
            one.starts_with("Une photo") && one.contains("« 0001.jpg »"),
            "{one}"
        );
        let many =
            skipped_message(&skipped(&["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg"])).unwrap();
        assert!(
            many.contains("« c.jpg » et 2 autre(s)") && !many.contains("d.jpg"),
            "{many}"
        );
    }

    #[test]
    fn io_errors_are_translated() {
        use std::io::{Error, ErrorKind};
        let full = map_render_error(&RenderError::Io(Error::from(ErrorKind::StorageFull)));
        assert!(full.contains("disque est plein"));
        let denied = map_render_error(&RenderError::Io(Error::from(ErrorKind::PermissionDenied)));
        assert!(denied.contains("accessible en écriture"));
        let other = map_render_error(&RenderError::Io(Error::other("Os { code: 5 }")));
        assert!(!other.contains("Os {"));
        assert!(map_render_error(&RenderError::DiskFull).contains("disque est plein"));
    }
}
