//! Pilotage d'ffmpeg (processus externe, jamais lié) : trames RGB24 brutes sur stdin + audio
//! d'origine → MP4 1080p30 (final) ou MP4 960×540 (aperçu). Plan §6.1, E2, E5, E8, E9, E11.
//!
//! - MP4 seul (`-f mp4`, `+faststart`), 1920×1080 à 30 i/s fixes ; aucun MOV, aucun choix de
//!   cadence (E8).
//! - Écriture dans `<sortie>.cpal-part` ([`part_path`]), vérification par ffprobe, puis
//!   renommage (3 essais sur ~2 s : verrous OneDrive/iCloud, E11) ; en cas d'annulation ou
//!   d'échec, le `.part` est supprimé (critère A-10), **sauf** si seul le renommage final échoue :
//!   la vidéo vérifiée est alors conservée et son chemin figure dans l'erreur
//!   ([`RenderError::RenameFailed`], M-1). Le renommage remplace l'ancienne vidéo de façon
//!   atomique, sans suppression préalable.
//! - Garde-fous de sortie dans le moteur ([`crate::output::check_output`], E1) : `.mp4`
//!   obligatoire, jamais la musique, une photo, le dossier source ni un fichier qui n'est pas un
//!   MP4.
//! - Espace disque contrôlé avant le rendu final dans le dossier de destination
//!   ([`check_disk_space`], E11).
//! - Ouverture avant les photos, clôture après : [`IntroSpec`] et [`OutroSpec`] du
//!   [`RenderJob`] (par défaut fond 3 s → page titre 5 s → fond 2 s ; fond 2 s → page de fin
//!   5 s → fond 2 s, ou un simple fond de 2 s sans page de fin ; **pas de logo**). Le fond est
//!   blanc ou noir pour toute la vidéo ([`Overlays::background`]). La
//!   musique démarre exactement à la fin de l'ouverture (`adelay`), la vidéo compte
//!   `ouverture + n + clôture` trames et `apad` complète la musique par du silence.
//! - Silences des extrémités : seule la partie audible de la musique est utilisée (début repéré
//!   par ffmpeg, longueur [`RenderJob::audio_end`] − [`RenderJob::audio_start`] détectée par
//!   [`crate::audio::analyze`], voir [`audio_filter`]) : la première photo démarre avec le
//!   premier son audible et la dernière s'achève avec le dernier, avant la clôture. Le fichier
//!   d'origine n'est pas modifié.
//! - Mémoire bornée (E5) : les diapositives (photo chargée, redimensionnée, ombrée) sont
//!   préparées dans une fenêtre glissante ([`SlideWindow`]) : seules celles du lot courant de
//!   [`BATCH_SIZE`] trames et du suivant sont résidentes, les plus anciennes sont libérées.
//! - Audio : réencodé AAC-LC 256 kb/s 48 kHz, complété par `apad` jusqu'à la fin de la vidéo ;
//!   **`-shortest` interdit**.
//! - Niveau sonore du club (D-40, [`crate::loudness`]) : la portion jouée de la musique est
//!   mesurée avant le lancement d'ffmpeg (annulable), un gain statique `volume=` est inséré
//!   après `atrim` et l'étiquette `cpal-loudness=v1;…` est posée (`-metadata comment=…`). Après la
//!   vérification ffprobe, l'audio du `.part` (aperçu comme final) est mesuré (symphonia, sinon
//!   ffmpeg) : ce contrôle enrichit [`VerifyReport::sound`] mais **ne renvoie jamais d'erreur, ne supprime jamais le `.part`
//!   et ne bloque jamais le renommage** (échec = « non contrôlé »).
//! - Vidéo finale : libx264 `-preset slow -crf 18 -profile:v high -pix_fmt yuv420p`, BT.709
//!   (conversion explicite et marquage), `-movflags +faststart`, 1920×1080.
//! - Aperçu : 960×540, `-preset ultrafast -crf 30`, MP4.
//! - ffmpeg est cherché à côté de l'exécutable (sidecar), puis dans les réglages, puis dans le
//!   `PATH` ([`locate_ffmpeg`]) ; lancé sans fenêtre console sous Windows.
//!
//! Conversion couleur et marquage BT.709 (vérifié empiriquement avec l'ffmpeg 7.1.5 de Debian
//! 13, voir le rapport de l'agent) : le filtre `scale=out_color_matrix=bt709:out_range=tv`
//! applique la conversion RGB→YUV avec les coefficients BT.709 (plutôt que BT.601, utilisé par
//! défaut) ; `-colorspace/-color_primaries/-color_trc/-color_range` seuls ne suffisent **pas**
//! à faire écrire par ce build de libx264 les indicateurs `colour_primaries`/`transfer` dans le
//! VUI H.264 (`color_space` l'est, mais `color_primaries`/`color_transfer` restent "unknown" à
//! la vérification ffprobe) : `-x264-params colorprim=bt709:transfer=bt709:colormatrix=bt709`
//! est nécessaire pour que les trois indicateurs soient effectivement présents dans le flux.

use std::collections::{BTreeMap, VecDeque};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rayon::prelude::*;
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::compose::{
    OutroCards, Overlays, PhotoTitleCorner, compose_intro_card_on, compose_slide_on,
    crossfade_into, crossfade_title_opacities, draw_photo_title_on, render_intro_frame_on,
    render_outro_frame_into, reveal_from_background,
};
use crate::timeline::{FrameContent, IntroSpec, OutroSpec, Timeline};
use image::RgbImage;

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("ffmpeg est introuvable ou incomplet (libx264 requis). Réinstallez CPAL Diaporama.")]
    FfmpegNotFound,
    #[error("Rendu annulé.")]
    Cancelled,
    #[error("Échec d'ffmpeg : {0}")]
    Ffmpeg(String),
    #[error("La vérification de la vidéo a échoué : {0}")]
    Verification(String),
    #[error("Espace disque insuffisant.")]
    DiskFull,
    /// Contrôle préalable (E11) : le dossier de destination n'a pas la place pour la vidéo.
    #[error(
        "Espace disque insuffisant : environ {} nécessaires dans le dossier de destination, {} disponibles. Libérez de la place ou choisissez un autre dossier.",
        format_bytes(*needed_bytes),
        format_bytes(*available_bytes)
    )]
    InsufficientDisk {
        needed_bytes: u64,
        available_bytes: u64,
    },
    #[error(transparent)]
    Photos(#[from] crate::photos::PhotosError),
    #[error("Erreur d'écriture : {0}")]
    Io(#[from] std::io::Error),
    /// Sortie refusée par les garde-fous du moteur (E1) : rien n'a été écrit.
    #[error("{0}")]
    OutputRefused(#[from] crate::output::OutputRefused),
    /// Le renommage final a échoué après la vérification (M-1) : la vidéo complète et vérifiée
    /// est conservée sous `part`.
    #[error(
        "La vidéo est terminée mais n'a pas pu être renommée ({source}). Elle est conservée sous : {}",
        part.display()
    )]
    RenameFailed {
        part: PathBuf,
        source: std::io::Error,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FfmpegTools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    /// Première ligne de `ffmpeg -version`.
    pub version: String,
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Construit une `Command` qui ne fera jamais apparaître de fenêtre console sous Windows.
fn new_command(exe: &Path) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn exe_names() -> (&'static str, &'static str) {
    if cfg!(windows) {
        ("ffmpeg.exe", "ffprobe.exe")
    } else {
        ("ffmpeg", "ffprobe")
    }
}

/// Exécute `exe args...` et renvoie sa sortie texte (stdout + stderr concaténés), ou `None` si
/// l'exécutable est introuvable ou n'a pas pu être lancé.
fn run_capture(exe: &Path, args: &[&str]) -> Option<String> {
    let output = new_command(exe).args(args).output().ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Some(text)
}

/// Vérifie que `ffmpeg`/`ffprobe` sont exécutables et que `libx264` est disponible ; renvoie la
/// première ligne de `ffmpeg -version` en cas de succès.
fn probe_ffmpeg(ffmpeg: &Path, ffprobe: &Path) -> Option<String> {
    let version_out = run_capture(ffmpeg, &["-hide_banner", "-version"])?;
    let first_line = version_out.lines().next().unwrap_or("").trim().to_string();
    if first_line.is_empty() {
        return None;
    }

    let encoders_out = run_capture(ffmpeg, &["-hide_banner", "-encoders"])?;
    if !encoders_out.contains("libx264") {
        return None;
    }

    run_capture(ffprobe, &["-version"])?;

    Some(first_line)
}

/// Candidats `(ffmpeg, ffprobe)` dans l'ordre de recherche (E9) : (1) sidecar dans `exe_dir`
/// (dossier de l'exécutable ; sous macOS `Contents/MacOS`, où l'application embarque ffmpeg),
/// (2) chemin des réglages (dossier ou exécutable), (3) `PATH`.
fn ffmpeg_candidates(configured: Option<&Path>, exe_dir: Option<&Path>) -> Vec<(PathBuf, PathBuf)> {
    let (ffmpeg_name, ffprobe_name) = exe_names();
    let mut candidates: Vec<(PathBuf, PathBuf)> = Vec::new();

    if let Some(dir) = exe_dir {
        candidates.push((dir.join(ffmpeg_name), dir.join(ffprobe_name)));
    }

    if let Some(configured) = configured.filter(|c| !c.as_os_str().is_empty()) {
        if configured.is_dir() {
            candidates.push((configured.join(ffmpeg_name), configured.join(ffprobe_name)));
        } else {
            if let Some(dir) = configured.parent() {
                candidates.push((dir.join(ffmpeg_name), dir.join(ffprobe_name)));
            }
            candidates.push((
                configured.to_path_buf(),
                configured.with_file_name(ffprobe_name),
            ));
        }
    }

    candidates.push((PathBuf::from(ffmpeg_name), PathBuf::from(ffprobe_name)));
    candidates
}

/// Cherche ffmpeg/ffprobe : à côté de l'exécutable courant (sidecar embarqué), puis chemin des
/// réglages (dossier ou exécutable), puis `PATH`. Vérifie la présence de l'encodeur `libx264`.
pub fn locate_ffmpeg(configured: Option<&Path>) -> Result<FfmpegTools, RenderError> {
    let exe = std::env::current_exe().ok();
    locate_ffmpeg_in(configured, exe.as_deref().and_then(Path::parent))
}

/// Cœur de [`locate_ffmpeg`] avec le dossier de l'exécutable en paramètre (testable).
fn locate_ffmpeg_in(
    configured: Option<&Path>,
    exe_dir: Option<&Path>,
) -> Result<FfmpegTools, RenderError> {
    for (ffmpeg, ffprobe) in ffmpeg_candidates(configured, exe_dir) {
        if let Some(version) = probe_ffmpeg(&ffmpeg, &ffprobe) {
            return Ok(FfmpegTools {
                ffmpeg,
                ffprobe,
                version,
            });
        }
    }

    Err(RenderError::FfmpegNotFound)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    Final,
    Preview,
}

impl Quality {
    pub fn size(self) -> (u32, u32) {
        match self {
            Quality::Final => (crate::OUTPUT_WIDTH, crate::OUTPUT_HEIGHT),
            Quality::Preview => (crate::PREVIEW_WIDTH, crate::PREVIEW_HEIGHT),
        }
    }
}

pub struct RenderJob {
    pub audio_path: PathBuf,
    /// Partie audible utilisée, en échantillons par canal à la fréquence d'origine
    /// (`audio::AudioInfo::audible_start` / `audible_end`).
    pub audio_start: u64,
    pub audio_end: u64,
    /// Durée de cette partie audible (`audio::AudioInfo::audible_duration_s`) : référence de la
    /// vérification et de la chronologie.
    pub audio_duration_s: f64,
    /// Photos dans l'ordre de la vidéo.
    pub photos: Vec<crate::photos::PhotoItem>,
    pub timeline: crate::timeline::Timeline,
    pub overlays: crate::compose::Overlays,
    /// Ouverture : la musique démarre exactement à sa fin.
    pub intro: IntroSpec,
    /// Clôture : [`OutroSpec::for_page`] selon qu'il y a une page de fin à montrer.
    pub outro: OutroSpec,
    pub quality: Quality,
    /// Chemin final (`.mp4`) ; l'écriture se fait dans `<output>.cpal-part`.
    pub output: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RenderProgress {
    pub frame: u64,
    pub total: u64,
    /// Temps restant estimé, en secondes (`None` au début).
    pub eta_s: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VerifyReport {
    pub video_duration_s: f64,
    pub audio_duration_s: f64,
    pub video_frames: u64,
    /// Bilan sonore (mesure de la musique, gain, contrôle du fichier produit, anomalies) :
    /// rempli par [`render`], `None` pour une simple vérification ffprobe ([`verify`]). Jamais
    /// une cause d'échec (D-40).
    pub sound: Option<crate::loudness::SoundReport>,
}

/// Réglages sonores d'un rendu, décidés avant l'encodage : filtre `volume` éventuel et
/// étiquette `cpal-loudness` posée dans le fichier (`-metadata comment=…`).
struct SoundPlan {
    volume: Option<String>,
    tag: String,
}

impl SoundPlan {
    fn new(source: Option<&crate::loudness::SourceLoudness>) -> Self {
        let gain =
            source.and_then(|s| crate::loudness::compute_gain(s.integrated_lufs, s.true_peak_dbtp));
        Self {
            volume: gain.as_ref().and_then(crate::loudness::volume_filter),
            tag: crate::loudness::LoudnessTag::from_source(source).format(),
        }
    }
}

/// L'ffmpeg utilisé connaît-il le filtre `volume` ? (Build macOS à liste blanche : un sidecar
/// trop ancien ne l'aurait pas ; on ne risque alors pas un échec du rendu pour le son.)
fn has_volume_filter(tools: &FfmpegTools) -> bool {
    run_capture(&tools.ffmpeg, &["-hide_banner", "-filters"]).is_some_and(|out| {
        out.lines()
            .any(|l| l.split_whitespace().nth(1) == Some("volume"))
    })
}

/// Nombre de trames composées et envoyées à ffmpeg par lot (parallélisé avec rayon).
const BATCH_SIZE: usize = 16;
/// Nombre de lignes de stderr d'ffmpeg conservées pour les messages d'erreur.
const STDERR_TAIL_LINES: usize = 60;

pub use crate::output::{part_path, remove_part_file};

/// Accès aux diapositives (sans titre) par indice de créneau : la fenêtre glissante en rendu, un
/// simple `Vec` pour la référence des tests.
trait SlideSource: Sync {
    fn slide(&self, slot: usize) -> &RgbImage;
}

impl SlideSource for Vec<RgbImage> {
    fn slide(&self, slot: usize) -> &RgbImage {
        &self[slot]
    }
}

/// Fenêtre glissante de diapositives (E5) : au plus les créneaux utiles au lot courant et au
/// suivant sont résidents (≈ 6,2 Mo chacun en 1080p) ; les précédents sont libérés. Une
/// diapositive = photo décodée, redimensionnée, ombrée, **sans** titre (le titre est dessiné par
/// trame, voir [`render_frame_into`]).
struct SlideWindow {
    slides: BTreeMap<usize, RgbImage>,
    width: u32,
    height: u32,
    /// Plus grand nombre de diapositives résidentes à un instant donné.
    peak: usize,
}

impl SlideWindow {
    fn new(width: u32, height: u32) -> Self {
        Self {
            slides: BTreeMap::new(),
            width,
            height,
            peak: 0,
        }
    }

    /// Libère ce qui sort de `keep` (`None` : tout) puis prépare, en parallèle (rayon), les
    /// créneaux manquants de `keep = (premier, dernier)` inclus.
    fn advance(
        &mut self,
        job: &RenderJob,
        keep: Option<(usize, usize)>,
        cancel: &CancellationToken,
    ) -> Result<(), RenderError> {
        let Some((lo, hi)) = keep else {
            self.slides.clear();
            return Ok(());
        };
        self.slides.retain(|&k, _| (lo..=hi).contains(&k));
        let missing: Vec<usize> = (lo..=hi).filter(|k| !self.slides.contains_key(k)).collect();
        let (width, height) = (self.width, self.height);
        let prepared = missing
            .par_iter()
            .map(|&slot| prepare_slide(job, slot, width, height, cancel).map(|img| (slot, img)))
            .collect::<Result<Vec<_>, RenderError>>()?;
        self.slides.extend(prepared);
        self.peak = self.peak.max(self.slides.len());
        Ok(())
    }
}

impl SlideSource for SlideWindow {
    fn slide(&self, slot: usize) -> &RgbImage {
        &self.slides[&slot]
    }
}

/// Page titre et page de fin de la vidéo, composées une fois par rendu sur le fond choisi.
fn build_cards(job: &RenderJob, width: u32, height: u32) -> (RgbImage, OutroCards) {
    let o = &job.overlays;
    let intro_card = compose_intro_card_on(
        &o.slideshow_title,
        &o.slideshow_author,
        &o.subtitle,
        width,
        height,
        o.background,
    );
    let outro_cards = OutroCards::new(
        &o.end_text,
        o.music_credit.as_deref(),
        o.background,
        width,
        height,
    );
    (intro_card, outro_cards)
}

/// Taille cible (90 % du cadre) passée à [`crate::photos::load_oriented`].
fn slide_target(width: u32, height: u32) -> (u32, u32) {
    let w = ((width as f32) * crate::compose::PHOTO_FRACTION)
        .ceil()
        .max(1.0) as u32;
    let h = ((height as f32) * crate::compose::PHOTO_FRACTION)
        .ceil()
        .max(1.0) as u32;
    (w, h)
}

/// Prépare la diapositive du créneau `slot` : décodage + redimensionnement + ombre, sans titre.
/// Seule étape coûteuse, faite une fois par photo. Annulation possible pendant la préparation
/// (plusieurs secondes avec de grandes photos).
fn prepare_slide(
    job: &RenderJob,
    slot: usize,
    width: u32,
    height: u32,
    cancel: &CancellationToken,
) -> Result<RgbImage, RenderError> {
    if cancel.is_cancelled() {
        return Err(RenderError::Cancelled);
    }
    let (target_w, target_h) = slide_target(width, height);
    let slot = job.timeline.slots.get(slot).ok_or_else(|| {
        crate::photos::PhotosError::Decode(format!("créneau hors limites : {slot}"))
    })?;
    let item = job.photos.get(slot.photo_index).ok_or_else(|| {
        crate::photos::PhotosError::Decode(format!(
            "indice de photo hors limites : {}",
            slot.photo_index
        ))
    })?;
    let img = crate::photos::load_oriented(item, target_w, target_h)?;
    Ok(compose_slide_on(
        &img,
        None,
        PhotoTitleCorner::TopLeft,
        width,
        height,
        job.overlays.background,
    ))
}

/// Titre à afficher par créneau (jamais l'auteur ni le nom de fichier : voir
/// [`Overlays::title_for`]).
///
/// Chaque titre est ellipsé **une fois** ici pour le cadre `width × height` (M-5) : le dessin de
/// chaque trame ne refait alors qu'une mesure.
fn slot_titles(job: &RenderJob, width: u32, height: u32) -> Vec<Option<String>> {
    job.timeline
        .slots
        .iter()
        .map(|slot| {
            let title = job
                .photos
                .get(slot.photo_index)
                .and_then(|p| p.title.as_deref());
            job.overlays
                .title_for(title)
                .map(|t| crate::compose::fit_photo_title(&t, width, height))
        })
        .collect()
}

/// Compose la trame `frame` (relative au début des photos) à partir des diapositives (sans
/// titre) et des titres par créneau, directement dans `out` (RGB24, `width × height × 3`
/// octets). Pure (aucun état partagé mutable) : appelable depuis plusieurs threads en parallèle.
#[allow(clippy::too_many_arguments)]
fn render_frame_into(
    slides: &dyn SlideSource,
    titles: &[Option<String>],
    timeline: &Timeline,
    overlays: &Overlays,
    frame: u64,
    width: u32,
    height: u32,
    out: &mut [u8],
) {
    let content = timeline.frame_at(frame);
    // Première et dernière photo : apparition depuis le blanc et disparition vers le blanc, du
    // flou vers la netteté et retour.
    let reveal_opacity = timeline.reveal_opacity(frame);
    let mut composed = match content {
        FrameContent::Single { slot } if reveal_opacity < 1.0 => {
            reveal_from_background(slides.slide(slot), reveal_opacity, overlays.background)
        }
        FrameContent::Single { slot } => slides.slide(slot).clone(),
        FrameContent::Fade { from, to, alpha } => {
            let mut blended = RgbImage::new(width, height);
            crossfade_into(slides.slide(from), slides.slide(to), alpha, &mut blended);
            blended
        }
    };

    // Titre de la photo, dessiné par trame plutôt que par diapositive : jamais deux titres
    // visibles en même temps pendant un fondu enchaîné.
    let corner = overlays.photo_title_corner;
    let bg = overlays.background;
    match content {
        FrameContent::Single { slot } => {
            if let Some(title) = &titles[slot] {
                draw_photo_title_on(&mut composed, title, reveal_opacity, corner, bg);
            }
        }
        FrameContent::Fade { from, to, alpha } => {
            let (from_opacity, to_opacity) = crossfade_title_opacities(alpha);
            if let Some(title) = &titles[from] {
                draw_photo_title_on(&mut composed, title, from_opacity, corner, bg);
            }
            if let Some(title) = &titles[to] {
                draw_photo_title_on(&mut composed, title, to_opacity, corner, bg);
            }
        }
    }

    out.copy_from_slice(composed.as_raw());
}

/// Créneaux (premier, dernier) touchés par les trames `[first, last]` des photos.
fn slot_range(timeline: &Timeline, first: u64, last: u64) -> (usize, usize) {
    let lo = match timeline.frame_at(first) {
        FrameContent::Single { slot } => slot,
        FrameContent::Fade { from, .. } => from,
    };
    let hi = match timeline.frame_at(last) {
        FrameContent::Single { slot } => slot,
        FrameContent::Fade { to, .. } => to,
    };
    (lo, hi)
}

/// Chaîne `-af` : partie audible seule, placée à `audio_delay_ms` (première photo), complétée
/// par du silence jusqu'à la fin de la vidéo.
///
/// - Début : repéré par ffmpeg **dans son propre flux décodé** (`silenceremove`, même critère que
///   [`crate::audio::SILENCE_THRESHOLD`] : crête par échantillon, n'importe quel canal), et non
///   par l'indice `audio_start` de symphonia : les deux décodeurs ne numérotent pas les
///   échantillons pareil (ffmpeg retire l'amorce AAC de 2112 échantillons d'un `.m4a` via la
///   liste d'édition, symphonia non). Seul le silence initial est retiré, jamais les pauses.
/// - Longueur : exactement `audio_end − audio_start` échantillons (`atrim`), celle qui a servi
///   à planifier les photos : la musique s'arrête avec la dernière photo.
/// - Niveau du club (D-40) : `volume` (gain statique, [`crate::loudness::volume_filter`]) juste
///   après `atrim`/`asetpts`, avant `adelay`/`apad` ; ne change pas le nombre d'échantillons.
///   Absent si la mesure est invalide ou le gain négligeable. Jamais `loudnorm` ni limiteur.
/// - Horodatages : `asetpts=N/SR/TB` (compte d'échantillons) après le découpage **et** après
///   `adelay` : avec ffmpeg 7.1, `adelay` placé après `atrim` émet son silence avec des PTS
///   dérivés de `AV_NOPTS_VALUE` (≈ −9,2·10¹⁸) ; selon la source, l'encodeur jetait alors ce
///   silence et la musique démarrait à 0 s, pendant la page de présentation.
fn audio_filter(
    job: &RenderJob,
    audio_delay_ms: u64,
    video_duration_s: f64,
    volume: Option<&str>,
) -> String {
    let lead = if job.audio_start > 0 {
        format!(
            "silenceremove=start_periods=1:start_threshold={}:detection=peak:window=0,",
            crate::audio::SILENCE_THRESHOLD
        )
    } else {
        String::new()
    };
    // M-2 : coupe en **secondes** (arrondies vers le bas au µs, résolution de l'option) et non
    // en nombre d'échantillons : si symphonia et ffmpeg ne comptent pas les mêmes échantillons
    // (HE-AAC/SBR, délais d'encodeur), une coupe en échantillons tronquerait la musique que
    // `apad` comblerait en silence sans que rien ne le signale. La vérification finale mesure
    // en plus l'énergie de la plage audible ([`verify_audible_energy`]).
    let audible_end_s = (job.audio_duration_s * 1e6).floor() / 1e6;
    // D-40 : gain statique du niveau du club, appliqué après la coupe.
    let volume = volume.map(|v| format!("{v},")).unwrap_or_default();
    format!(
        "{lead}atrim=end={audible_end_s:.6},asetpts=N/SR/TB,{volume}adelay=delays={audio_delay_ms}:all=1,\
         asetpts=N/SR/TB,apad=whole_dur={video_duration_s}"
    )
}

/// Nombre maximal de threads donnés à ffmpeg/x264.
///
/// Mémoire (mesure V-11b, 1080p, `-preset slow`, trames RGB24 sur stdin) : chaque thread de
/// trame x264 retient ses trames de référence et d'analyse. Sans plafond, ffmpeg monte à
/// ~700 Mo sur 2 cœurs et ~900 Mo avec 12 threads. Plafonné à 3 threads, il reste à ~410 Mo
/// (même durée de rendu mesurée sur 2 cœurs) ; avec le moteur (~175 Mo) le total reste
/// sous 600 Mo quelle que soit la machine.
const X264_MAX_THREADS: usize = 3;

/// Réglages x264 de la vidéo finale qui bornent la mémoire (V-11b).
///
/// `rc-lookahead=10` (défaut `slow` : 50) : la file d'anticipation de x264 est la plus grosse
/// consommation (~3 Mo par trame 1080p plus ses données d'analyse) ; 50 -> 10 fait passer ffmpeg
/// de ~690 Mo à ~410 Mo. `sync-lookahead=0` retire la file synchronisée supplémentaire
/// (~-30 Mo). Coût mesuré sur 40 s de diaporama 1080p, par rapport à une référence sans perte :
/// SSIM 0,9969 -> 0,9915 et PSNR 50,5 -> 47,1 dB à CRF 18 (fichier 22 % plus petit), c'est-à-dire
/// sans différence visible ; le CRF et les images de référence (`refs`, `bframes`) restent ceux
/// du préréglage `slow`.
const X264_FINAL_MEMORY_PARAMS: &str = "rc-lookahead=10:sync-lookahead=0";

/// Threads ffmpeg à utiliser pour `cores` cœurs disponibles : au moins 1, au plus
/// [`X264_MAX_THREADS`].
fn x264_threads(cores: usize) -> usize {
    cores.clamp(1, X264_MAX_THREADS)
}

/// Chemin passé à ffmpeg/ffprobe (F-9) : toujours **absolu**. Un chemin relatif contenant
/// « mot: » serait pris pour un protocole (`http:`, `concat:`…) et un nom commençant par `-`
/// pour une option.
fn ffmpeg_path_arg(path: &Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

/// Arguments d'ffmpeg (jamais `-shortest` : la durée vient de `-t` et de `apad`).
#[allow(clippy::too_many_arguments)]
fn build_ffmpeg_args(
    job: &RenderJob,
    part: &Path,
    width: u32,
    height: u32,
    fps: u32,
    video_duration_s: f64,
    audio_delay_ms: u64,
    sound: &SoundPlan,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-y".into(),
        // Sortie d'ffmpeg réduite (E3, M-4) : ni bannière, ni compteur de progression sur
        // stderr (la progression vient des trames envoyées), seulement avertissements et erreurs.
        "-hide_banner".into(),
        "-nostats".into(),
        "-loglevel".into(),
        "warning".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "rgb24".into(),
        "-s".into(),
        format!("{width}x{height}"),
        "-r".into(),
        fps.to_string(),
        "-i".into(),
        "-".into(),
        "-i".into(),
        ffmpeg_path_arg(&job.audio_path),
        "-map".into(),
        "0:v:0".into(),
        "-map".into(),
        "1:a:0".into(),
        "-vf".into(),
        "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p".into(),
        "-colorspace".into(),
        "bt709".into(),
        "-color_primaries".into(),
        "bt709".into(),
        "-color_trc".into(),
        "bt709".into(),
        "-color_range".into(),
        "tv".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
    ];

    let threads = x264_threads(
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
    );
    let color_params = "colorprim=bt709:transfer=bt709:colormatrix=bt709:fullrange=off";
    match job.quality {
        Quality::Final => {
            args.extend(
                [
                    "-x264-params",
                    &format!("{color_params}:{X264_FINAL_MEMORY_PARAMS}"),
                    "-threads",
                    &threads.to_string(),
                    "-c:v",
                    "libx264",
                    "-preset",
                    "slow",
                    "-crf",
                    "18",
                    "-profile:v",
                    "high",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "256k",
                ]
                .map(String::from),
            );
        }
        Quality::Preview => {
            args.extend(
                [
                    "-x264-params",
                    color_params,
                    "-threads",
                    &threads.to_string(),
                    "-c:v",
                    "libx264",
                    "-preset",
                    "ultrafast",
                    "-crf",
                    "30",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "128k",
                ]
                .map(String::from),
            );
        }
    }

    args.extend([
        "-ar".into(),
        "48000".into(),
        "-af".into(),
        audio_filter(
            job,
            audio_delay_ms,
            video_duration_s,
            sound.volume.as_deref(),
        ),
        "-t".into(),
        format!("{video_duration_s}"),
        "-metadata".into(),
        format!("comment={}", sound.tag),
        "-movflags".into(),
        "+faststart".into(),
        "-f".into(),
        "mp4".into(),
        ffmpeg_path_arg(part),
    ]);

    args
}

/// Longueur maximale conservée d'une ligne de stderr (le reste de la ligne est jeté).
const STDERR_MAX_LINE_BYTES: usize = 8192;

/// Lit `reader` jusqu'à la fin et appelle `on_line` pour chaque ligne, scindée sur `\n` **et**
/// `\r` (ffmpeg rafraîchit sa progression avec `\r`). Tolérant aux octets non UTF-8
/// (`from_utf8_lossy`) : une étiquette Latin-1 de la musique, recopiée par ffmpeg sur stderr,
/// ne doit jamais interrompre la lecture, sinon le tube se ferme et ffmpeg est tué par SIGPIPE
/// (E3). Ne cesse de vider le tube qu'à la fin du flux ou sur une vraie erreur d'E/S.
fn read_lines_lossy(mut reader: impl Read, mut on_line: impl FnMut(String)) {
    let mut chunk = [0u8; 4096];
    let mut line: Vec<u8> = Vec::new();
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                for &byte in &chunk[..n] {
                    if byte == b'\n' || byte == b'\r' {
                        if !line.is_empty() {
                            on_line(String::from_utf8_lossy(&line).into_owned());
                            line.clear();
                        }
                    } else if line.len() < STDERR_MAX_LINE_BYTES {
                        line.push(byte);
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    if !line.is_empty() {
        on_line(String::from_utf8_lossy(&line).into_owned());
    }
}

fn spawn_stderr_reader(
    stderr: ChildStderr,
    lines: Arc<Mutex<VecDeque<String>>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        read_lines_lossy(stderr, |line| {
            let mut guard = lines.lock().unwrap_or_else(|e| e.into_inner());
            if guard.len() >= STDERR_TAIL_LINES {
                guard.pop_front();
            }
            guard.push_back(line);
        });
    })
}

fn join_tail(handle: std::thread::JoinHandle<()>, lines: &Arc<Mutex<VecDeque<String>>>) -> String {
    let _ = handle.join();
    lines
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

fn classify_error(tail: &str, io_err: Option<&std::io::Error>) -> RenderError {
    if tail.to_lowercase().contains("no space left on device") {
        return RenderError::DiskFull;
    }
    match io_err {
        Some(e) if tail.is_empty() => RenderError::Ffmpeg(e.to_string()),
        Some(e) => RenderError::Ffmpeg(format!("{tail}\n({e})")),
        None => RenderError::Ffmpeg(tail.to_string()),
    }
}

fn kill_and_wait(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Garde RAII du processus ffmpeg et de son `.part` (F-11) : quelle que soit la sortie de
/// `render()` (erreur, annulation, **panique** pendant la composition des trames), ffmpeg est
/// tué puis attendu (jamais orphelin) et le `.part` est supprimé, sauf si [`Self::keep_part`] a
/// été appelé (vidéo vérifiée, dont seul le renommage reste à faire).
struct FfmpegGuard {
    child: Child,
    part: PathBuf,
    remove_part: bool,
}

impl FfmpegGuard {
    fn new(child: Child, part: PathBuf) -> Self {
        Self {
            child,
            part,
            remove_part: true,
        }
    }

    fn keep_part(&mut self) {
        self.remove_part = false;
    }
}

impl Drop for FfmpegGuard {
    fn drop(&mut self) {
        kill_and_wait(&mut self.child);
        if self.remove_part {
            let _ = remove_part_file(&self.part);
        }
    }
}

enum WriteOutcome {
    Finished,
    Cancelled,
    /// Préparation d'une diapositive impossible (photo illisible, par exemple).
    Failed(RenderError),
    IoError(std::io::Error),
}

/// Fenêtre de créneaux utile aux trames absolues `[first, first + count)` : `None` hors des
/// photos (ouverture, clôture).
fn photo_slot_range(
    timeline: &Timeline,
    intro: u64,
    outro_start: u64,
    first: u64,
    count: u64,
) -> Option<(usize, usize)> {
    let s0 = first.max(intro);
    let s1 = (first + count).min(outro_start);
    (s0 < s1).then(|| slot_range(timeline, s0 - intro, s1 - 1 - intro))
}

#[allow(clippy::too_many_arguments)]
fn write_frames(
    stdin: &mut dyn Write,
    intro_card: &RgbImage,
    outro_cards: &OutroCards,
    window: &mut SlideWindow,
    titles: &[Option<String>],
    job: &RenderJob,
    width: u32,
    height: u32,
    cancel: &CancellationToken,
    on_progress: &(dyn Fn(RenderProgress) + Send + Sync),
) -> WriteOutcome {
    let fps = job.timeline.fps;
    let intro = job.intro.frames(fps);
    let outro_start = intro + job.timeline.n_frames;
    let n_frames = outro_start + job.outro.frames(fps);
    let frame_bytes = (width as usize) * (height as usize) * 3;
    let mut batch_buf = vec![0u8; BATCH_SIZE * frame_bytes];
    let start = Instant::now();
    let mut frame = 0u64;
    let mut last_reported = 0u64;

    while frame < n_frames {
        if cancel.is_cancelled() {
            return WriteOutcome::Cancelled;
        }

        let this_batch = (BATCH_SIZE as u64).min(n_frames - frame);
        let next_batch = (BATCH_SIZE as u64).min(n_frames - frame - this_batch);

        // Fenêtre glissante : lot courant + lot suivant ; le reste est libéré.
        let current = photo_slot_range(&job.timeline, intro, outro_start, frame, this_batch);
        let next = photo_slot_range(
            &job.timeline,
            intro,
            outro_start,
            frame + this_batch,
            next_batch,
        );
        let keep = match (current, next) {
            (Some(c), Some(n)) => Some((c.0.min(n.0), c.1.max(n.1))),
            (Some(r), None) | (None, Some(r)) => Some(r),
            (None, None) => None,
        };
        if let Err(e) = window.advance(job, keep, cancel) {
            return match e {
                RenderError::Cancelled => WriteOutcome::Cancelled,
                other => WriteOutcome::Failed(other),
            };
        }

        let this_batch = this_batch as usize;
        let slice = &mut batch_buf[..this_batch * frame_bytes];
        let slides: &SlideWindow = window;
        slice
            .par_chunks_mut(frame_bytes)
            .enumerate()
            .for_each(|(i, chunk)| {
                let f = frame + i as u64;
                if f < intro {
                    render_intro_frame_on(
                        intro_card,
                        &job.intro,
                        f,
                        fps,
                        job.overlays.background,
                        chunk,
                    );
                } else if f >= outro_start {
                    render_outro_frame_into(outro_cards, &job.outro, f - outro_start, fps, chunk);
                } else {
                    render_frame_into(
                        slides,
                        titles,
                        &job.timeline,
                        &job.overlays,
                        f - intro,
                        width,
                        height,
                        chunk,
                    );
                }
            });

        if let Err(e) = stdin.write_all(slice) {
            return WriteOutcome::IoError(e);
        }

        frame += this_batch as u64;
        if frame - last_reported >= 10 || frame == n_frames {
            let elapsed = start.elapsed().as_secs_f64();
            let eta = if frame > 0 {
                Some(elapsed / frame as f64 * (n_frames - frame) as f64)
            } else {
                None
            };
            on_progress(RenderProgress {
                frame,
                total: n_frames,
                eta_s: eta,
            });
            last_reported = frame;
        }
    }

    WriteOutcome::Finished
}

/// Débit vidéo estimé de la sortie finale (CRF 18, 1080p30, photos) : 8 Mb/s, volontairement
/// prudent (ce contenu, surtout statique, reste en pratique en dessous).
pub const VIDEO_BITRATE_ESTIMATE_BPS: u64 = 8_000_000;
/// Débit audio de la sortie (AAC 256 kb/s).
pub const AUDIO_BITRATE_BPS: u64 = 256_000;
/// Marge multiplicative de l'estimation d'espace disque.
pub const DISK_SAFETY_FACTOR: f64 = 1.5;

/// Taille estimée du fichier final : `(débit vidéo + débit audio) × durée × 1,5`, en octets.
pub fn estimate_output_bytes(duration_s: f64) -> u64 {
    let bits_per_s = (VIDEO_BITRATE_ESTIMATE_BPS + AUDIO_BITRATE_BPS) as f64;
    (bits_per_s * duration_s.max(0.0) / 8.0 * DISK_SAFETY_FACTOR).ceil() as u64
}

/// Contrôle d'espace disque, avec l'espace disponible **injecté** (testable) : erreur
/// [`RenderError::InsufficientDisk`] si `available_bytes` < estimation pour `duration_s`.
pub fn check_disk_space(duration_s: f64, available_bytes: u64) -> Result<(), RenderError> {
    let needed_bytes = estimate_output_bytes(duration_s);
    if available_bytes < needed_bytes {
        return Err(RenderError::InsufficientDisk {
            needed_bytes,
            available_bytes,
        });
    }
    Ok(())
}

/// Espace libre (octets) du volume qui contient `dir`, ou `None` s'il n'est pas déterminable
/// (le contrôle est alors ignoré plutôt que de bloquer le rendu).
pub fn available_space(dir: &Path) -> Option<u64> {
    fs4::available_space(dir).ok()
}

/// « 1,2 Go », « 340 Mo » : taille lisible en français (unités décimales).
fn format_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 1000.0 {
        format!("{:.1} Go", mb / 1000.0).replace('.', ",")
    } else {
        format!("{:.0} Mo", mb.max(1.0))
    }
}

/// Nombre d'essais du renommage final et pause entre deux essais : 3 essais sur ≈ 2 s, pour les
/// dossiers synchronisés (OneDrive, iCloud) qui verrouillent brièvement un fichier neuf.
const RENAME_ATTEMPTS: u32 = 3;
const RENAME_RETRY_DELAY: Duration = Duration::from_secs(1);

/// Exécute `op` jusqu'à `attempts` fois, avec `delay` entre deux essais ; renvoie la dernière
/// erreur si tous échouent.
fn retry_io(
    attempts: u32,
    delay: Duration,
    mut op: impl FnMut() -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut attempt = 1;
    loop {
        match op() {
            Ok(()) => return Ok(()),
            Err(e) if attempt >= attempts => return Err(e),
            Err(_) => {
                attempt += 1;
                std::thread::sleep(delay);
            }
        }
    }
}

/// Renomme `part` en `output`, avec nouvelles tentatives. **Sans suppression préalable** de la
/// cible (M-1) : `std::fs::rename` remplace une cible existante de façon atomique (POSIX ;
/// `MOVEFILE_REPLACE_EXISTING` sous Windows). Si tous les essais échouent, l'ancienne vidéo est
/// intacte **et** le `.part` vérifié est conservé : l'erreur en donne le chemin.
fn finalize_rename(part: &Path, output: &Path, delay: Duration) -> Result<(), RenderError> {
    retry_io(RENAME_ATTEMPTS, delay, || std::fs::rename(part, output)).map_err(|source| {
        RenderError::RenameFailed {
            part: part.to_path_buf(),
            source,
        }
    })
}

/// Rendu bloquant (à lancer dans `spawn_blocking`). La composition des trames est parallélisée
/// (rayon) par petits lots, écrits dans l'ordre sur stdin d'ffmpeg ; les diapositives sont
/// préparées dans une fenêtre glissante (mémoire bornée). Contrôle l'espace disque (rendu
/// final), vérifie (§6.1) puis renomme.
pub fn render(
    tools: &FfmpegTools,
    job: &RenderJob,
    on_progress: &(dyn Fn(RenderProgress) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<VerifyReport, RenderError> {
    let (width, height) = job.quality.size();
    let fps = job.timeline.fps;
    let n_frames = job.intro.frames(fps) + job.timeline.n_frames + job.outro.frames(fps);
    let video_duration_s = n_frames as f64 / fps as f64;
    let intro_duration_s = job.intro.total_s() as f64;

    // E1 : garde-fous de sortie dans le moteur, avant toute écriture.
    crate::output::check_output(&job.output, &job.audio_path, &job.photos)?;

    let part = part_path(&job.output);
    if let Some(parent) = part.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }

    if job.quality == Quality::Final {
        let dir = part
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if let Some(available) = available_space(dir) {
            check_disk_space(video_duration_s, available)?;
        }
    }

    // Indices de photos vérifiés avant de lancer ffmpeg (la préparation est paresseuse).
    if let Some(slot) = job
        .timeline
        .slots
        .iter()
        .find(|s| s.photo_index >= job.photos.len())
    {
        return Err(crate::photos::PhotosError::Decode(format!(
            "indice de photo hors limites : {}",
            slot.photo_index
        ))
        .into());
    }

    // Niveau du club (D-40) : mesure de la portion réellement jouée, avant l'encodage. Une mesure
    // invalide ne bloque rien (aucun gain, étiquette « unmeasured »).
    let mut source =
        crate::audio::measure_range(&job.audio_path, job.audio_start, job.audio_end, &|| {
            cancel.is_cancelled()
        });
    if cancel.is_cancelled() {
        return Err(RenderError::Cancelled);
    }
    let mut sound = SoundPlan::new(source.as_ref());
    if sound.volume.is_some() && !has_volume_filter(tools) {
        // ffmpeg sans `volume` (build macOS à liste blanche) : musique telle quelle, étiquette
        // « unmeasured », jamais un échec du rendu pour le son.
        source = None;
        sound = SoundPlan::new(None);
    }

    let titles = slot_titles(job, width, height);
    let mut window = SlideWindow::new(width, height);
    let (intro_card, outro_cards) = build_cards(job, width, height);

    let args = build_ffmpeg_args(
        job,
        &part,
        width,
        height,
        fps,
        video_duration_s,
        job.intro.total_s() as u64 * 1000,
        &sound,
    );
    let mut child = new_command(&tools.ffmpeg)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stdin = child.stdin.take().expect("stdin configuré en pipe");
    let stderr = child.stderr.take().expect("stderr configuré en pipe");
    // Dès ici, ffmpeg et le `.part` appartiennent à la garde (F-11).
    let mut guard = FfmpegGuard::new(child, part.clone());
    let stderr_lines = Arc::new(Mutex::new(VecDeque::<String>::with_capacity(
        STDERR_TAIL_LINES,
    )));
    let reader_handle = spawn_stderr_reader(stderr, stderr_lines.clone());

    let outcome = write_frames(
        &mut stdin,
        &intro_card,
        &outro_cards,
        &mut window,
        &titles,
        job,
        width,
        height,
        cancel,
        on_progress,
    );
    drop(stdin);

    match outcome {
        WriteOutcome::Finished => {}
        WriteOutcome::Cancelled => {
            kill_and_wait(&mut guard.child);
            let _ = join_tail(reader_handle, &stderr_lines);
            return Err(RenderError::Cancelled);
        }
        WriteOutcome::Failed(e) => {
            kill_and_wait(&mut guard.child);
            let _ = join_tail(reader_handle, &stderr_lines);
            return Err(e);
        }
        WriteOutcome::IoError(e) => {
            kill_and_wait(&mut guard.child);
            let tail = join_tail(reader_handle, &stderr_lines);
            return Err(classify_error(&tail, Some(&e)));
        }
    }

    let status = guard.child.wait()?;
    let tail = join_tail(reader_handle, &stderr_lines);

    if !status.success() {
        return Err(classify_error(&tail, None));
    }

    // La musique commence après l'ouverture : elle doit durer au moins jusqu'à `ouverture + durée`.
    let audio_reference_s = intro_duration_s + job.audio_duration_s;
    let mut report = verify(tools, &part, n_frames, fps, audio_reference_s)?;
    verify_audible_energy(tools, &part, intro_duration_s, job.audio_duration_s)?;

    // Contrôle du son du fichier produit (aperçu comme final) : NON bloquant. Aucun résultat de
    // cette mesure ne renvoie d'erreur, ne supprime le `.cpal-part` ni n'empêche le renommage ; un
    // échec donne « non contrôlé ». Seule une annulation demandée par le membre pendant cette
    // mesure (quelques secondes au plus) abandonne le rendu, comme à toute autre étape (la garde
    // supprime alors le `.cpal-part`).
    let output = measure_output(tools, &part, Some("mp4"), &|| cancel.is_cancelled());
    if cancel.is_cancelled() {
        return Err(RenderError::Cancelled);
    }
    report.sound = Some(crate::loudness::SoundReport::new(source, output));

    // Vidéo complète et vérifiée : on ne la supprime plus, quoi qu'il arrive au renommage (M-1).
    guard.keep_part();
    finalize_rename(&part, &job.output, RENAME_RETRY_DELAY)?;

    Ok(report)
}

/// Fenêtre de mesure de l'énergie en début et en fin de musique audible.
const ENERGY_WINDOW_S: f64 = 0.25;
/// Seuil de présence de son : 12 dB sous le seuil de silence de l'analyse (−40 dBFS), pour
/// absorber le réencodage AAC et la résolution de `volumedetect` (1 dB).
const ENERGY_FLOOR_DB: f64 = -52.0;

/// Volume maximal (dB) de la fenêtre `[start_s, start_s + duration_s)` de l'audio de `path`
/// (`volumedetect`) ; `None` si ffmpeg ne répond pas ou si la mesure est introuvable.
fn max_volume_db(tools: &FfmpegTools, path: &Path, start_s: f64, duration_s: f64) -> Option<f64> {
    let output = new_command(&tools.ffmpeg)
        .args(["-hide_banner", "-nostats", "-ss"])
        .arg(format!("{start_s:.6}"))
        .arg("-t")
        .arg(format!("{duration_s:.6}"))
        .arg("-i")
        .arg(ffmpeg_path_arg(path))
        .args(["-vn", "-af", "volumedetect", "-f", "null", "-"])
        .output()
        .ok()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    stderr
        .lines()
        .find_map(|l| l.split("max_volume:").nth(1))
        .and_then(|v| v.trim().trim_end_matches("dB").trim().parse::<f64>().ok())
}

/// Vérification de l'énergie de la musique (M-2). `apad=whole_dur` aligne toujours la durée de
/// l'audio sur celle de la vidéo : la comparaison des durées ne peut donc pas détecter une
/// musique coupée trop tôt et comblée par du silence. On mesure donc le son lui-même, au début
/// (`[ouverture, ouverture + 0,25 s]`) et à la fin (`[…, ouverture + durée audible]`) de la
/// plage audible : par construction de l'analyse, la musique y est audible aux deux extrémités.
/// Son au début et silence à la fin (musique tronquée), ou l'inverse (musique décalée), est une
/// erreur. Deux silences (musique entièrement muette, replie sur le fichier entier) passent.
pub fn verify_audible_energy(
    tools: &FfmpegTools,
    path: &Path,
    intro_s: f64,
    audible_s: f64,
) -> Result<(), RenderError> {
    if audible_s <= 0.0 {
        return Ok(());
    }
    let window = ENERGY_WINDOW_S.min(audible_s / 2.0);
    let head = max_volume_db(tools, path, intro_s, window);
    let tail = max_volume_db(tools, path, intro_s + audible_s - window, window);
    let (Some(head), Some(tail)) = (head, tail) else {
        return Err(RenderError::Verification(
            "mesure du volume de la musique impossible".to_string(),
        ));
    };
    let (head_sound, tail_sound) = (head > ENERGY_FLOOR_DB, tail > ENERGY_FLOOR_DB);
    if head_sound && !tail_sound {
        return Err(RenderError::Verification(format!(
            "musique coupée : silence à la fin de la plage audible (volume max {tail:.1} dB, {head:.1} dB au début)"
        )));
    }
    if !head_sound && tail_sound {
        return Err(RenderError::Verification(format!(
            "musique décalée : silence au début de la plage audible (volume max {head:.1} dB, {tail:.1} dB à la fin)"
        )));
    }
    Ok(())
}

/// Vérification §4.5 par ffprobe : durée vidéo = `n/fps` (±1 ms), durée audio ≥ `audio_duration_s`
/// − 1 ms, |vidéo − audio| < 1/fps, nombre de trames = `n`.
pub fn verify(
    tools: &FfmpegTools,
    path: &Path,
    n_frames: u64,
    fps: u32,
    audio_duration_s: f64,
) -> Result<VerifyReport, RenderError> {
    let output = new_command(&tools.ffprobe)
        .args([
            "-v",
            "error",
            "-count_packets",
            "-show_entries",
            "stream=codec_type,nb_read_packets,duration,start_time:format=duration",
            "-of",
            "json",
        ])
        .arg(ffmpeg_path_arg(path))
        .output()?;

    if !output.status.success() {
        return Err(RenderError::Verification(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }

    let json: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| RenderError::Verification(format!("sortie ffprobe illisible : {e}")))?;

    let streams = json
        .get("streams")
        .and_then(|v| v.as_array())
        .ok_or_else(|| RenderError::Verification("ffprobe : aucun flux trouvé".to_string()))?;

    let mut video_duration: Option<f64> = None;
    let mut video_frames: Option<u64> = None;
    let mut audio_duration: Option<f64> = None;
    let mut audio_start: Option<f64> = None;

    for stream in streams {
        let codec_type = stream
            .get("codec_type")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let duration = stream
            .get("duration")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<f64>().ok());
        match codec_type {
            "video" => {
                video_duration = duration;
                video_frames = stream
                    .get("nb_read_packets")
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<u64>().ok());
            }
            "audio" => {
                audio_duration = duration;
                audio_start = stream
                    .get("start_time")
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<f64>().ok());
            }
            _ => {}
        }
    }

    let video_duration = video_duration.ok_or_else(|| {
        RenderError::Verification("durée vidéo manquante dans ffprobe".to_string())
    })?;
    let video_frames = video_frames.ok_or_else(|| {
        RenderError::Verification("nombre de trames manquant dans ffprobe".to_string())
    })?;
    let audio_duration = audio_duration.ok_or_else(|| {
        RenderError::Verification("durée audio manquante dans ffprobe".to_string())
    })?;

    let expected_video_duration = n_frames as f64 / fps as f64;
    let frame_s = 1.0 / fps as f64;

    if (video_duration - expected_video_duration).abs() > 0.001 {
        return Err(RenderError::Verification(format!(
            "durée vidéo {video_duration:.3} s ≠ attendue {expected_video_duration:.3} s"
        )));
    }
    if video_frames != n_frames {
        return Err(RenderError::Verification(format!(
            "nombre de trames {video_frames} ≠ attendu {n_frames}"
        )));
    }
    if audio_duration < audio_duration_s - 0.001 {
        return Err(RenderError::Verification(format!(
            "musique coupée : audio {audio_duration:.3} s < référence {audio_duration_s:.3} s"
        )));
    }
    // M-2 : la musique doit commencer avec la vidéo (le décalage de l'ouverture est un silence
    // *dans* le flux, pas un début tardif) ; `start_time` n'était demandé que pour rien.
    if let Some(start) = audio_start
        && start.abs() >= frame_s
    {
        return Err(RenderError::Verification(format!(
            "l'audio démarre à {start:.3} s au lieu de 0 s (≥ 1 trame, {frame_s:.3} s)"
        )));
    }
    if (video_duration - audio_duration).abs() >= frame_s {
        return Err(RenderError::Verification(format!(
            "désynchronisation : |vidéo {video_duration:.3} s − audio {audio_duration:.3} s| ≥ 1 trame ({frame_s:.3} s)"
        )));
    }

    Ok(VerifyReport {
        sound: None,
        video_duration_s: video_duration,
        audio_duration_s: audio_duration,
        video_frames,
    })
}

// ─── contrôle du son d'un fichier vidéo ─────────────────────────────────────

/// Première piste audio et étiquette `comment` d'un fichier, lues par ffprobe.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SoundProbe {
    /// `(canaux, fréquence)` de la première piste audio ; `None` s'il n'y en a pas.
    pub audio: Option<(u16, u32)>,
    /// Étiquette `comment` du conteneur, telle quelle.
    pub comment: Option<String>,
}

/// Lit la première piste audio et l'étiquette `comment` de `path` (ffprobe). `None` si ffprobe
/// échoue (fichier illisible).
pub fn probe_sound(tools: &FfmpegTools, path: &Path) -> Option<SoundProbe> {
    let output = new_command(&tools.ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=channels,sample_rate:format_tags=comment",
            "-of",
            "json",
        ])
        .arg(ffmpeg_path_arg(path))
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let audio = json
        .get("streams")
        .and_then(|v| v.as_array())
        .and_then(|streams| streams.first())
        .and_then(|stream| {
            let channels = stream.get("channels")?.as_u64()?;
            let rate = stream.get("sample_rate")?.as_str()?.parse::<u32>().ok()?;
            Some((u16::try_from(channels).ok()?, rate))
        });
    let comment = json
        .get("format")
        .and_then(|f| f.get("tags"))
        .and_then(|t| t.get("comment"))
        .and_then(|c| c.as_str())
        .map(str::to_string);
    Some(SoundProbe { audio, comment })
}

/// Mesure de la première piste audio de `path` (fichier produit ou vidéo à vérifier) : décodage
/// par symphonia, sinon par ffmpeg (processus séparé, PCM `f32le` sur stdout, voir
/// [`measure_with_ffmpeg`]). `None` = « non contrôlé » ; jamais d'erreur.
pub fn measure_output(
    tools: &FfmpegTools,
    path: &Path,
    ext_hint: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Option<crate::loudness::OutputLoudness> {
    if let Some(measured) = crate::audio::measure_media(path, ext_hint, cancelled) {
        return Some(measured);
    }
    if cancelled() {
        return None;
    }
    let (channels, rate) = probe_sound(tools, path)?.audio?;
    measure_with_ffmpeg(tools, path, channels, rate, cancelled)
}

/// Repli de [`measure_output`] : `ffmpeg -v error -i <fichier> -vn -map 0:a:0 -f f32le
/// -acodec pcm_f32le -`, lu en flux (mémoire bornée). `channels`/`rate` : ceux de la piste
/// (ffprobe), inchangés par cette conversion. Muxer `f32le` et encodeur `pcm_f32le` : présents
/// dans tout ffmpeg standard (Linux, build Windows embarqué).
fn measure_with_ffmpeg(
    tools: &FfmpegTools,
    path: &Path,
    channels: u16,
    rate: u32,
    cancelled: &dyn Fn() -> bool,
) -> Option<crate::loudness::OutputLoudness> {
    use std::io::Read as _;

    let mut meter = crate::loudness::LoudnessMeter::new(channels, rate)?;
    let mut child = new_command(&tools.ffmpeg)
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(ffmpeg_path_arg(path))
        .args([
            "-vn",
            "-map",
            "0:a:0",
            "-f",
            "f32le",
            "-acodec",
            "pcm_f32le",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let Some(mut stdout) = child.stdout.take() else {
        kill_and_wait(&mut child);
        return None;
    };
    let frame_bytes = 4 * meter.channels();
    let mut bytes = vec![0u8; 64 * 1024];
    // Octets d'une trame incomplète en fin de lecture, complétée à la lecture suivante.
    let mut pending: Vec<u8> = Vec::with_capacity(bytes.len() + frame_bytes);
    let mut samples: Vec<f32> = Vec::with_capacity(bytes.len() / 4 + 1);
    loop {
        if cancelled() {
            kill_and_wait(&mut child);
            return None;
        }
        let n = match stdout.read(&mut bytes) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => {
                kill_and_wait(&mut child);
                return None;
            }
        };
        pending.extend_from_slice(&bytes[..n]);
        let whole = pending.len() / frame_bytes * frame_bytes;
        samples.clear();
        samples.extend(
            pending[..whole]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b)),
        );
        meter.push_interleaved(&samples);
        pending.drain(..whole);
    }
    if !child.wait().ok()?.success() {
        return None;
    }
    meter.finish_output()
}

/// « Vérifier le son de vidéos… » : lit l'étiquette `cpal-loudness` (si présente), mesure le son
/// et rend un verdict en une phrase. Jamais d'erreur : un fichier illisible donne « n'a pas pu
/// être mesuré ».
pub fn check_video_sound(
    tools: &FfmpegTools,
    path: &Path,
    cancelled: &dyn Fn() -> bool,
) -> crate::loudness::VideoVerdict {
    let probe = probe_sound(tools, path).unwrap_or_default();
    let tag = probe
        .comment
        .as_deref()
        .and_then(crate::loudness::LoudnessTag::parse);
    let output = if probe.audio.is_some() {
        let ext = path.extension().and_then(|e| e.to_str());
        measure_output(tools, path, ext, cancelled)
    } else {
        None
    };
    crate::loudness::assess_video(tag, output)
}

/// Remplace les lettres accentuées courantes (français et langues européennes voisines) par
/// leur équivalent ASCII (« é » → « e », « œ » → « oe »…).
fn strip_diacritics(c: char) -> &'static str {
    match c {
        'a' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => "a",
        'c' | 'ç' => "c",
        'e' | 'è' | 'é' | 'ê' | 'ë' => "e",
        'i' | 'ì' | 'í' | 'î' | 'ï' => "i",
        'n' | 'ñ' => "n",
        'o' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' => "o",
        'u' | 'ù' | 'ú' | 'û' | 'ü' => "u",
        'y' | 'ý' | 'ÿ' => "y",
        'œ' => "oe",
        'æ' => "ae",
        _ => "",
    }
}

/// Nom de fichier à partir du titre : NFC, minuscules, sans accents, `[a-z0-9-]`, extension
/// `.mp4` (« Travaux routiers » → `travaux-routiers.mp4`) ; `video.mp4` si vide.
pub fn file_name_from_title(title: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for c in crate::text::nfc(title).to_lowercase().chars() {
        let mapped = if c.is_ascii_alphanumeric() {
            c.to_string()
        } else {
            strip_diacritics(c).to_string()
        };
        let mut appended = false;
        for mc in mapped.chars() {
            if mc.is_ascii_alphanumeric() {
                slug.push(mc);
                appended = true;
            }
        }
        if appended {
            prev_dash = false;
        } else if !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        "video.mp4".to_string()
    } else {
        format!("{slug}.mp4")
    }
}

/// Premier chemin libre parmi `nom.mp4`, `nom (2).mp4`, `nom (3).mp4`…
pub fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }

    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().into_owned());
    let parent = path.parent();

    let mut n = 2u32;
    loop {
        let candidate_name = match &ext {
            Some(e) => format!("{stem} ({n}).{e}"),
            None => format!("{stem} ({n})"),
        };
        let candidate = match parent {
            Some(p) if !p.as_os_str().is_empty() => p.join(&candidate_name),
            _ => PathBuf::from(&candidate_name),
        };
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compose::{compose_slide, draw_photo_title};
    use crate::photos::PhotoItem;
    use crate::timeline::{Slot, TimelineParams, plan};

    /// Pendant un fondu enchaîné, `render_frame_into` ne doit jamais superposer les titres de
    /// photo des deux diapositives. À `alpha < 0,5`, seul le titre du créneau `from` doit
    /// apparaître, à l'opacité attendue.
    #[test]
    fn render_frame_into_never_overlaps_photo_titles_during_crossfade() {
        use image::GenericImageView as _;

        let (width, height) = (960u32, 540u32);
        let photo_a = RgbImage::from_pixel(800, 450, image::Rgb([200, 30, 30]));
        let photo_b = RgbImage::from_pixel(800, 450, image::Rgb([30, 30, 200]));
        let slides = vec![
            compose_slide(&photo_a, None, width, height),
            compose_slide(&photo_b, None, width, height),
        ];
        let titles = vec![Some("Titre A".to_string()), Some("Titre B".to_string())];
        let timeline = Timeline {
            fps: 30,
            n_frames: 16,
            fade: 4,
            slots: vec![
                Slot {
                    photo_index: 0,
                    start: 0,
                    len: 10,
                },
                Slot {
                    photo_index: 1,
                    start: 6,
                    len: 10,
                },
            ],
            warnings: vec![],
        };
        let overlays = test_overlays();

        let frame = 6u64;
        let alpha = match timeline.frame_at(frame) {
            FrameContent::Fade {
                from: 0,
                to: 1,
                alpha,
            } => alpha,
            other => panic!("attendu un fondu 0->1, obtenu {other:?}"),
        };
        assert!(alpha < 0.5);

        let mut out = vec![0u8; (width * height * 3) as usize];
        render_frame_into(
            &slides, &titles, &timeline, &overlays, frame, width, height, &mut out,
        );
        let actual = RgbImage::from_raw(width, height, out).expect("tampon de la bonne taille");
        let actual_region = actual.view(0, 0, 600, 55).to_image();

        let (from_opacity, to_opacity) = crossfade_title_opacities(alpha);
        assert_eq!(to_opacity, 0.0);
        assert!(from_opacity > 0.0);

        let mut expected = RgbImage::new(width, height);
        crossfade_into(&slides[0], &slides[1], alpha, &mut expected);
        draw_photo_title(&mut expected, "Titre A", from_opacity);
        let expected_region = expected.view(0, 0, 600, 55).to_image();
        assert_eq!(actual_region, expected_region);
    }

    #[test]
    fn stderr_reader_tolerates_non_utf8_and_splits_on_cr_and_lf() {
        // E3 : octets Latin-1 (0xE9) au milieu de lignes, progression séparée par `\r`.
        let data: &[u8] =
            b"    title           : caf\xe9 cr\xe8me\nframe=1\rframe=2\r\nfin sans saut";
        let mut lines = Vec::new();
        read_lines_lossy(data, |l| lines.push(l));
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines[0].contains("caf\u{FFFD} cr\u{FFFD}me"));
        assert_eq!(lines[1], "frame=1");
        assert_eq!(lines[2], "frame=2");
        assert_eq!(lines[3], "fin sans saut");
    }

    #[test]
    fn stderr_reader_drains_everything_after_invalid_bytes() {
        // Le lecteur ne s'arrête jamais à la première ligne illisible : tout est vidé.
        let mut data = Vec::new();
        for i in 0..2000 {
            data.extend_from_slice(format!("ligne {i} ").as_bytes());
            data.extend_from_slice(b"\xff\xfe\n");
        }
        let mut count = 0;
        let mut last = String::new();
        read_lines_lossy(&data[..], |l| {
            count += 1;
            last = l;
        });
        assert_eq!(count, 2000);
        assert!(last.starts_with("ligne 1999"));
    }

    #[test]
    fn stderr_reader_bounds_very_long_lines() {
        let data = vec![b'a'; 1_000_000];
        let mut lens = Vec::new();
        read_lines_lossy(&data[..], |l| lens.push(l.len()));
        assert_eq!(lens, [STDERR_MAX_LINE_BYTES]);
    }

    #[test]
    fn failed_final_rename_keeps_the_part_and_the_old_video() {
        // M-1 / test 5 : la cible est un dossier non vide, le renommage échoue à chaque essai.
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("v.mp4.cpal-part");
        std::fs::write(&part, b"video verifiee").unwrap();
        let target = dir.path().join("v.mp4");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("ancien"), b"x").unwrap();
        let err = finalize_rename(&part, &target, Duration::ZERO).unwrap_err();
        match &err {
            RenderError::RenameFailed { part: p, .. } => assert_eq!(p, &part),
            other => panic!("{other:?}"),
        }
        assert!(err.to_string().contains("v.mp4.cpal-part"), "{err}");
        assert_eq!(std::fs::read(&part).unwrap(), b"video verifiee");
        assert!(target.join("ancien").exists());
    }

    #[test]
    fn final_rename_replaces_an_existing_file_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("v.mp4.cpal-part");
        let target = dir.path().join("v.mp4");
        std::fs::write(&part, b"nouvelle").unwrap();
        std::fs::write(&target, b"ancienne").unwrap();
        finalize_rename(&part, &target, Duration::ZERO).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"nouvelle");
        assert!(!part.exists());
    }

    #[test]
    fn retry_gives_up_after_three_attempts() {
        let mut calls = 0;
        let r = retry_io(RENAME_ATTEMPTS, Duration::ZERO, || {
            calls += 1;
            Err(std::io::Error::other("verrouillé"))
        });
        assert!(r.is_err());
        assert_eq!(calls, 3);
    }

    #[test]
    fn ffmpeg_args_are_quiet_absolute_and_never_use_shortest() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = synthetic_job(dir.path(), 2, 300, &TimelineParams::default());
        job.audio_path = PathBuf::from("rel:ative/musique.mp3");
        job.audio_duration_s = 10.0;
        let args = build_ffmpeg_args(
            &job,
            Path::new("sortie.mp4.cpal-part"),
            960,
            540,
            30,
            20.0,
            0,
            &SoundPlan::new(None),
        );
        for flag in ["-nostats", "-hide_banner"] {
            assert!(args.iter().any(|a| a == flag), "{flag}");
        }
        let level = args.iter().position(|a| a == "-loglevel").unwrap();
        assert_eq!(args[level + 1], "warning");
        assert!(!args.iter().any(|a| a == "-shortest"));
        // F-9 : chemins relatifs rendus absolus (« rel: » n'est pas un protocole).
        let audio_in = args.iter().position(|a| a.contains("musique.mp3")).unwrap();
        assert!(
            Path::new(&args[audio_in]).is_absolute(),
            "{}",
            args[audio_in]
        );
        assert!(Path::new(args.last().unwrap()).is_absolute());
        let af = args.iter().position(|a| a == "-af").unwrap();
        assert!(
            args[af + 1].contains("atrim=end=10.000000"),
            "{}",
            args[af + 1]
        );
    }

    fn test_overlays() -> Overlays {
        Overlays {
            slideshow_title: "Titre du diaporama".into(),
            slideshow_author: "Auteur".into(),
            subtitle: "Sous-titre".into(),
            music_credit: Some("Musique : Titre — Artiste".into()),
            end_text: "Merci de votre attention".into(),
            background: Default::default(),
            show_photo_titles: true,
            photo_title_corner: Default::default(),
        }
    }

    /// Photos unies de teintes distinctes écrites en JPEG ; la photo d'indice 2 n'a pas de titre.
    fn synthetic_photos(dir: &Path, n: usize) -> Vec<PhotoItem> {
        (0..n)
            .map(|i| {
                let c = [
                    (i * 40 % 256) as u8,
                    (255 - i * 30 % 256) as u8,
                    (i * 90 % 256) as u8,
                ];
                let img = RgbImage::from_pixel(320, 180, image::Rgb(c));
                let path = dir.join(format!("p{i}.jpg"));
                img.save(&path).unwrap();
                PhotoItem {
                    path,
                    width: 320,
                    height: 180,
                    orientation: 1,
                    taken: None,
                    id: None,
                    author: Some("Auteur".into()),
                    title: (i != 2).then(|| format!("Photo {i}")),
                }
            })
            .collect()
    }

    fn synthetic_job(
        dir: &Path,
        n_photos: usize,
        n_frames: u64,
        params: &TimelineParams,
    ) -> RenderJob {
        RenderJob {
            audio_path: dir.join("inutile.wav"),
            audio_start: 0,
            audio_end: 0,
            audio_duration_s: 0.0,
            photos: synthetic_photos(dir, n_photos),
            timeline: plan(n_frames, n_photos, params).unwrap(),
            overlays: test_overlays(),
            intro: IntroSpec::default(),
            outro: OutroSpec::default(),
            quality: Quality::Preview,
            output: dir.join("sortie.mp4"),
        }
    }

    /// Chemin de référence (ancien comportement) : **toutes** les diapositives en mémoire, puis
    /// chaque trame composée avec les mêmes fonctions de trame.
    fn reference_frames(job: &RenderJob, width: u32, height: u32) -> Vec<u8> {
        let cancel = CancellationToken::new();
        let slides: Vec<RgbImage> = (0..job.timeline.slots.len())
            .map(|i| prepare_slide(job, i, width, height, &cancel).unwrap())
            .collect();
        let titles = slot_titles(job, width, height);
        let fps = job.timeline.fps;
        let intro = job.intro.frames(fps);
        let outro_start = intro + job.timeline.n_frames;
        let total = outro_start + job.outro.frames(fps);
        let (intro_card, outro_cards) = build_cards(job, width, height);
        let fb = (width * height * 3) as usize;
        let mut all = vec![0u8; total as usize * fb];
        for (f, chunk) in all.chunks_mut(fb).enumerate() {
            let f = f as u64;
            if f < intro {
                render_intro_frame_on(
                    &intro_card,
                    &job.intro,
                    f,
                    fps,
                    job.overlays.background,
                    chunk,
                );
            } else if f >= outro_start {
                render_outro_frame_into(&outro_cards, &job.outro, f - outro_start, fps, chunk);
            } else {
                render_frame_into(
                    &slides,
                    &titles,
                    &job.timeline,
                    &job.overlays,
                    f - intro,
                    width,
                    height,
                    chunk,
                );
            }
        }
        all
    }

    fn run_window(job: &RenderJob, width: u32, height: u32, sink: &mut dyn Write) -> usize {
        let fps = job.timeline.fps;
        let (intro_card, outro_cards) = build_cards(job, width, height);
        let mut window = SlideWindow::new(width, height);
        let titles = slot_titles(job, width, height);
        let _ = fps;
        let outcome = write_frames(
            sink,
            &intro_card,
            &outro_cards,
            &mut window,
            &titles,
            job,
            width,
            height,
            &CancellationToken::new(),
            &|_| {},
        );
        assert!(matches!(outcome, WriteOutcome::Finished));
        window.peak
    }

    /// E5 : les trames de la fenêtre glissante sont identiques octet pour octet à celles du
    /// chemin « toutes les diapositives en mémoire » (6 photos, dont une sans titre).
    #[test]
    fn sliding_window_frames_are_byte_identical_to_full_vector_path() {
        let dir = tempfile::tempdir().unwrap();
        let params = TimelineParams {
            min_s: 0.5,
            ..TimelineParams::default()
        };
        // 6 photos sur 6 s (180 trames) : fondus de 14 trames, plusieurs créneaux par lot.
        let mut job = synthetic_job(dir.path(), 6, 180, &params);
        let (w, h) = (192u32, 108u32);
        for background in [
            crate::compose::Background::White,
            crate::compose::Background::Black,
        ] {
            job.overlays.background = background;
            let expected = reference_frames(&job, w, h);
            let mut actual: Vec<u8> = Vec::new();
            run_window(&job, w, h, &mut actual);
            assert_eq!(actual.len(), expected.len());
            assert!(
                actual == expected,
                "trames différentes de la référence ({background:?})"
            );
        }
    }

    /// E5 : jamais plus de quelques diapositives résidentes, quel que soit le nombre de photos.
    #[test]
    fn sliding_window_keeps_resident_slides_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let params = TimelineParams::default();
        let n_photos = 14;
        let job = synthetic_job(dir.path(), n_photos, n_photos as u64 * 130, &params);
        let peak = run_window(&job, 96, 54, &mut std::io::sink());
        assert!(
            (1..=4).contains(&peak),
            "{peak} diapositives résidentes pour {n_photos} photos"
        );
    }

    #[test]
    fn slide_window_drops_old_slides_and_reports_peak() {
        let dir = tempfile::tempdir().unwrap();
        let params = TimelineParams {
            min_s: 0.5,
            ..TimelineParams::default()
        };
        let job = synthetic_job(dir.path(), 5, 150, &params);
        let cancel = CancellationToken::new();
        let mut w = SlideWindow::new(96, 54);
        w.advance(&job, Some((0, 1)), &cancel).unwrap();
        w.advance(&job, Some((1, 2)), &cancel).unwrap();
        assert_eq!(w.slides.keys().copied().collect::<Vec<_>>(), vec![1, 2]);
        w.advance(&job, None, &cancel).unwrap();
        assert!(w.slides.is_empty());
        assert_eq!(w.peak, 2);
    }

    #[test]
    fn ffmpeg_args_are_mp4_and_never_shortest() {
        let dir = tempfile::tempdir().unwrap();
        let params = TimelineParams {
            min_s: 0.5,
            ..TimelineParams::default()
        };
        let mut job = synthetic_job(dir.path(), 3, 100, &params);
        for quality in [Quality::Final, Quality::Preview] {
            job.quality = quality;
            let (w, h) = quality.size();
            let sound = SoundPlan {
                volume: Some("volume=-6.80dB".into()),
                tag: "cpal-loudness=v1;target=-18.0;status=unmeasured".into(),
            };
            let args = build_ffmpeg_args(
                &job,
                Path::new("x.mp4.cpal-part"),
                w,
                h,
                30,
                20.0,
                10_000,
                &sound,
            );
            assert!(!args.iter().any(|a| a == "-shortest"));
            let f = args
                .windows(2)
                .rfind(|p| p[0] == "-f")
                .map(|p| p[1].clone());
            assert_eq!(f.as_deref(), Some("mp4"));
            assert!(args.iter().any(|a| a == "+faststart"));
            let value_of = |flag: &str| {
                let i = args.iter().position(|a| a == flag).unwrap();
                args[i + 1].clone()
            };
            let threads: usize = value_of("-threads").parse().unwrap();
            assert!((1..=X264_MAX_THREADS).contains(&threads));
            let x264 = value_of("-x264-params");
            assert!(x264.starts_with("colorprim=bt709:transfer=bt709:colormatrix=bt709"));
            assert_eq!(
                x264.contains("rc-lookahead=10:sync-lookahead=0"),
                quality == Quality::Final
            );
            let af = &args[args.iter().position(|a| a == "-af").unwrap() + 1];
            assert!(af.contains("adelay=delays=10000:all=1"), "{af}");
            // Gain juste après le découpage, avant le décalage ; jamais loudnorm ni limiteur.
            assert!(
                af.contains("atrim=end=") && af.contains("asetpts=N/SR/TB,volume=-6.80dB,adelay="),
                "{af}"
            );
            assert!(!af.contains("loudnorm") && !af.contains("alimiter"), "{af}");
            assert_eq!(
                value_of("-metadata"),
                "comment=cpal-loudness=v1;target=-18.0;status=unmeasured"
            );
            // L'étiquette précède le fichier de sortie (chemin rendu absolu, F-9).
            assert!(args.last().unwrap().ends_with("x.mp4.cpal-part"));
            let without = build_ffmpeg_args(
                &job,
                Path::new("x.mp4.cpal-part"),
                w,
                h,
                30,
                20.0,
                10_000,
                &SoundPlan::new(None),
            );
            let af = &without[without.iter().position(|a| a == "-af").unwrap() + 1];
            assert!(!af.contains("volume"), "{af}");
            // Sans mesure : aucun gain, mais l'étiquette « unmeasured » est posée.
            let pos = without.iter().position(|a| a == "-metadata").unwrap();
            assert_eq!(
                without[pos + 1],
                "comment=cpal-loudness=v1;target=-18.0;status=unmeasured"
            );
        }
        assert_eq!(Quality::Final.size(), (1920, 1080));
        assert_eq!(Quality::Preview.size(), (960, 540));
    }

    #[test]
    fn x264_threads_is_capped_and_at_least_one() {
        assert_eq!(x264_threads(0), 1);
        assert_eq!(x264_threads(1), 1);
        assert_eq!(x264_threads(2), 2);
        assert_eq!(x264_threads(12), X264_MAX_THREADS);
    }

    #[test]
    fn file_name_from_title_strips_accents_and_spaces() {
        assert_eq!(
            file_name_from_title("Travaux routiers"),
            "travaux-routiers.mp4"
        );
    }

    #[test]
    fn file_name_from_title_handles_accents_and_ligatures() {
        assert_eq!(file_name_from_title("Été à Montréal"), "ete-a-montreal.mp4");
        assert_eq!(file_name_from_title("Chœur en fête"), "choeur-en-fete.mp4");
    }

    /// E11 : un titre en NFD (macOS) donne le même nom que son équivalent NFC.
    #[test]
    fn file_name_from_title_is_nfc_safe() {
        assert_eq!(
            file_name_from_title("E\u{301}te\u{301} a\u{300} Montre\u{301}al"),
            "ete-a-montreal.mp4"
        );
    }

    #[test]
    fn file_name_from_title_collapses_punctuation() {
        assert_eq!(
            file_name_from_title("Un  titre !! -- avec ponctuation..."),
            "un-titre-avec-ponctuation.mp4"
        );
    }

    #[test]
    fn file_name_from_title_falls_back_when_empty() {
        assert_eq!(file_name_from_title(""), "video.mp4");
        assert_eq!(file_name_from_title("   ---   "), "video.mp4");
    }

    #[test]
    fn unique_path_returns_input_when_free() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("video.mp4");
        assert_eq!(unique_path(&path), path);
    }

    #[test]
    fn unique_path_increments_when_taken() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("video.mp4");
        std::fs::write(&path, b"x").unwrap();
        let second = unique_path(&path);
        assert_eq!(second, dir.path().join("video (2).mp4"));

        std::fs::write(&second, b"x").unwrap();
        let third = unique_path(&path);
        assert_eq!(third, dir.path().join("video (3).mp4"));
    }

    /// Test 4 de l'audit (E2) : seul le `.part` précisément désigné, portant le marqueur du
    /// moteur, est supprimé ; les `.part` d'autrui (téléchargement, ancien nom) restent.
    #[test]
    fn remove_part_file_removes_only_the_designated_own_part() {
        let dir = tempfile::tempdir().unwrap();
        let own = part_path(&dir.path().join("a.mp4"));
        let other_render = part_path(&dir.path().join("b.mp4"));
        let download = dir.path().join("archive.zip.part");
        let old_name = dir.path().join("c.mp4.part");
        for p in [&own, &other_render, &download, &old_name] {
            std::fs::write(p, b"x").unwrap();
        }
        assert!(remove_part_file(&own).unwrap());
        assert!(!own.exists());
        // Rien n'est supprimé par motif : le `.part` d'un autre rendu reste tant qu'on ne le
        // désigne pas, et les `.part` d'autrui ne sont jamais supprimés, même désignés.
        assert!(other_render.exists());
        for p in [&download, &old_name] {
            assert!(!remove_part_file(p).unwrap());
            assert!(p.exists(), "{} ne doit pas être supprimé", p.display());
        }
        // Absent : sans erreur.
        assert!(!remove_part_file(&dir.path().join("inexistant.mp4.cpal-part")).unwrap());
    }

    #[test]
    fn locate_ffmpeg_finds_system_ffmpeg_or_reports_absence() {
        match locate_ffmpeg(None) {
            Ok(tools) => {
                assert!(!tools.version.is_empty());
                assert!(!tools.ffmpeg.as_os_str().is_empty());
            }
            Err(RenderError::FfmpegNotFound) => {}
            Err(e) => panic!("erreur inattendue : {e}"),
        }
    }

    /// E9 : ordre de recherche sidecar, puis réglages, puis PATH.
    #[test]
    fn ffmpeg_candidates_order_is_sidecar_then_settings_then_path() {
        let (ffmpeg, _) = exe_names();
        let exe_dir = Path::new("/app/Contents/MacOS");
        let configured = Path::new("/opt/ffmpeg/bin/custom-ffmpeg");
        let c = ffmpeg_candidates(Some(configured), Some(exe_dir));
        assert_eq!(c.first().unwrap().0, exe_dir.join(ffmpeg));
        assert_eq!(c[1].0, Path::new("/opt/ffmpeg/bin").join(ffmpeg));
        assert_eq!(c[2].0, configured);
        assert_eq!(c.last().unwrap().0, PathBuf::from(ffmpeg));
        // Sans réglage (ou réglage vide) : sidecar puis PATH seulement.
        assert_eq!(ffmpeg_candidates(None, Some(exe_dir)).len(), 2);
        assert_eq!(ffmpeg_candidates(Some(Path::new("")), None).len(), 1);
    }

    /// Faux `ffmpeg`/`ffprobe` (scripts shell) : `-encoders` liste `libx264` si `with_x264`.
    /// `tag` apparaît dans la version, ce qui permet de savoir lequel a été retenu.
    #[cfg(unix)]
    fn write_fake_tools(dir: &Path, tag: &str, with_x264: bool) {
        use std::os::unix::fs::PermissionsExt;
        let encoders = if with_x264 {
            "V..... libx264"
        } else {
            "V..... mpeg4"
        };
        let ffmpeg = format!(
            "#!/bin/sh\ncase \"$*\" in\n*-encoders*) echo '{encoders}';;\n*) echo 'ffmpeg version {tag}';;\nesac\n"
        );
        let ffprobe = format!("#!/bin/sh\necho 'ffprobe version {tag}'\n");
        for (name, body) in [("ffmpeg", ffmpeg), ("ffprobe", ffprobe)] {
            let path = dir.join(name);
            std::fs::write(&path, body).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            // ETXTBSY possible si un autre test lance un processus au même instant.
            for _ in 0..50 {
                if new_command(&path).arg("-version").output().is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }

    /// E9 : le sidecar (à côté de l'exécutable) l'emporte sur le réglage ; sans sidecar, le
    /// réglage (dossier ou exécutable) est utilisé.
    #[cfg(unix)]
    #[test]
    fn locate_prefers_sidecar_then_configured_setting() {
        let sidecar = tempfile::tempdir().unwrap();
        let custom = tempfile::tempdir().unwrap();
        write_fake_tools(sidecar.path(), "sidecar", true);
        write_fake_tools(custom.path(), "reglage", true);

        let tools = locate_ffmpeg_in(Some(custom.path()), Some(sidecar.path())).unwrap();
        assert!(tools.version.contains("sidecar"), "{}", tools.version);
        assert_eq!(tools.ffmpeg, sidecar.path().join("ffmpeg"));
        assert_eq!(tools.ffprobe, sidecar.path().join("ffprobe"));

        // Pas de sidecar (dossier vide) : réglage en dossier, puis en chemin d'exécutable.
        let empty = tempfile::tempdir().unwrap();
        let tools = locate_ffmpeg_in(Some(custom.path()), Some(empty.path())).unwrap();
        assert!(tools.version.contains("reglage"), "{}", tools.version);
        let exe = custom.path().join("ffmpeg");
        let tools = locate_ffmpeg_in(Some(&exe), Some(empty.path())).unwrap();
        assert_eq!(tools.ffmpeg, exe);
    }

    /// Un sidecar sans `libx264` est écarté : le réglage prend le relais.
    #[cfg(unix)]
    #[test]
    fn locate_skips_sidecar_without_libx264() {
        let sidecar = tempfile::tempdir().unwrap();
        let custom = tempfile::tempdir().unwrap();
        write_fake_tools(sidecar.path(), "sidecar", false);
        write_fake_tools(custom.path(), "reglage", true);
        let tools = locate_ffmpeg_in(Some(custom.path()), Some(sidecar.path())).unwrap();
        assert!(tools.version.contains("reglage"), "{}", tools.version);
    }

    #[test]
    fn ffmpeg_not_found_message_is_french_without_apt() {
        let msg = RenderError::FfmpegNotFound.to_string();
        assert_eq!(
            msg,
            "ffmpeg est introuvable ou incomplet (libx264 requis). Réinstallez CPAL Diaporama."
        );
        assert!(!msg.contains("apt"));
    }

    #[test]
    fn part_path_appends_suffix_without_losing_extension() {
        let p = Path::new("/tmp/sortie/video.mp4");
        assert_eq!(
            part_path(p),
            PathBuf::from("/tmp/sortie/video.mp4.cpal-part")
        );
    }

    #[test]
    fn classify_error_detects_disk_full_message() {
        let err = classify_error("Error writing trailer: No space left on device", None);
        assert!(matches!(err, RenderError::DiskFull));
    }

    #[test]
    fn classify_error_defaults_to_ffmpeg_error() {
        let err = classify_error("une erreur quelconque", None);
        assert!(matches!(err, RenderError::Ffmpeg(_)));
    }

    /// E11 : estimation `(8 Mb/s + 256 kb/s) × durée × 1,5`.
    #[test]
    fn disk_estimate_follows_the_documented_formula() {
        // 100 s : 8,256 Mb/s × 100 s / 8 × 1,5 = 154 800 000 octets.
        assert_eq!(estimate_output_bytes(100.0), 154_800_000);
        assert_eq!(estimate_output_bytes(0.0), 0);
    }

    #[test]
    fn disk_check_accepts_enough_and_refuses_too_little() {
        let needed = estimate_output_bytes(600.0);
        assert!(check_disk_space(600.0, needed).is_ok());
        let err = check_disk_space(600.0, needed - 1).unwrap_err();
        match &err {
            RenderError::InsufficientDisk {
                needed_bytes,
                available_bytes,
            } => {
                assert_eq!(*needed_bytes, needed);
                assert_eq!(*available_bytes, needed - 1);
            }
            other => panic!("erreur inattendue : {other}"),
        }
        let msg = err.to_string();
        assert!(msg.starts_with("Espace disque insuffisant"), "{msg}");
        assert!(msg.contains("929 Mo"), "{msg}");
    }

    #[test]
    fn format_bytes_uses_french_units() {
        assert_eq!(format_bytes(1_500_000_000), "1,5 Go");
        assert_eq!(format_bytes(340_000_000), "340 Mo");
    }

    #[test]
    fn available_space_of_an_existing_dir_is_known() {
        let dir = tempfile::tempdir().unwrap();
        assert!(available_space(dir.path()).is_some_and(|b| b > 0));
    }

    /// E11 : le renommage final réessaie (3 essais) puis abandonne.
    #[test]
    fn retry_io_retries_up_to_three_attempts() {
        let mut calls = 0;
        let ok = retry_io(3, Duration::ZERO, || {
            calls += 1;
            if calls < 3 {
                Err(std::io::Error::other("verrou"))
            } else {
                Ok(())
            }
        });
        assert!(ok.is_ok());
        assert_eq!(calls, 3);

        let mut calls = 0;
        let err = retry_io(3, Duration::ZERO, || {
            calls += 1;
            Err(std::io::Error::other("verrou"))
        });
        assert!(err.is_err());
        assert_eq!(calls, 3);

        let mut calls = 0;
        retry_io(3, Duration::ZERO, || {
            calls += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, 1);
    }

    #[test]
    fn rename_retry_budget_is_about_two_seconds() {
        assert_eq!(RENAME_ATTEMPTS, 3);
        assert_eq!(
            RENAME_RETRY_DELAY * (RENAME_ATTEMPTS - 1),
            Duration::from_secs(2)
        );
    }

    #[test]
    fn finalize_rename_replaces_an_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("v.mp4");
        let part = dir.path().join("v.mp4.part");
        std::fs::write(&out, b"ancien").unwrap();
        std::fs::write(&part, b"nouveau").unwrap();
        finalize_rename(&part, &out, Duration::ZERO).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"nouveau");
        assert!(!part.exists());
    }
}
