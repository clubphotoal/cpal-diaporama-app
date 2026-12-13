//! Décodage audio complet (symphonia, *gapless*) : durée exacte et forme d'onde. Plan §4.1.
//!
//! La durée de référence est `total_frames / sample_rate`, mesurée en décodant tout le fichier
//! (délai et remplissage de l'encodeur LAME retirés), jamais estimée à partir du débit.
//!
//! **Retrait du délai/remplissage : fait à la main, pas via `AudioDecoderOptions::gapless`.**
//! symphonia sait retirer le délai et le remplissage d'un encodeur (LAME, iTunes…) quand un
//! en-tête Xing/LAME est présent — mais *en son absence*, le démultiplexeur MP3 de symphonia
//! retombe sur une estimation de la durée totale à partir du débit de la **première** trame
//! (`symphonia_bundle_mp3::demuxer` : « estimating duration from bitrate, may be inaccurate for
//! vbr files »), et utilise ensuite cette estimation pour décider où « couper » la fin du flux.
//! Pour un MP3 **VBR sans en-tête**, cette estimation peut être nettement trop courte : vérifié
//! empiriquement sur le corpus de test (`vbr_44100_stereo_noxing.mp3`), où cela tronquait à tort
//! environ 20 % de la fin d'un fichier de 4 s pourtant entièrement valide (délai/padding
//! « gapless » appliqués à une estimation fausse, pas aux vraies valeurs de l'en-tête). C'est
//! le risque R-02 du plan, documenté ici avec sa cause exacte.
//!
//! Ce module désactive donc `gapless` au niveau du décodeur et retire lui-même, après coup,
//! uniquement le délai/remplissage **réellement lu** dans l'en-tête LAME (`Track::delay` /
//! `Track::padding`, tous deux `None`/0 en son absence) : jamais de troncature devinée. En
//! l'absence d'en-tête (donc sans valeur fiable), aucun retrait n'est fait et la durée décodée
//! peut être légèrement plus longue que la durée réelle (délai + remplissage non retirés, de
//! l'ordre de quelques dizaines de millisecondes au plus) — documenté et testé dans
//! `tests/audio.rs`.

use std::path::{Path, PathBuf};

use serde::Serialize;
use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("Ce fichier audio est illisible ou dans un format non pris en charge.")]
    Unsupported(String),
    #[error("Le fichier audio ne contient aucun échantillon.")]
    Empty,
    #[error("Erreur de lecture : {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioInfo {
    pub path: PathBuf,
    pub sample_rate: u32,
    pub channels: u16,
    /// Nombre d'échantillons par canal après retrait du délai et du remplissage.
    pub total_frames: u64,
    /// `total_frames / sample_rate`, en secondes.
    pub duration_s: f64,
    /// Partie audible `[audible_start, audible_end)` en échantillons par canal (voir
    /// [`audible_range`]) : le diaporama épouse cette plage, les silences de début et de fin
    /// sont retirés au rendu (le fichier d'origine n'est jamais modifié).
    pub audible_start: u64,
    pub audible_end: u64,
    /// Crêtes normalisées 0..=1, `waveform_buckets` valeurs réparties uniformément sur la durée.
    pub waveform: Vec<f32>,
}

impl AudioInfo {
    /// Nombre d'échantillons par canal de la partie audible.
    pub fn audible_frames(&self) -> u64 {
        self.audible_end - self.audible_start
    }

    /// Début de la partie audible, en secondes depuis le début du fichier.
    pub fn audible_start_s(&self) -> f64 {
        self.audible_start as f64 / self.sample_rate as f64
    }

    /// Durée de la partie audible, en secondes : c'est la durée du diaporama.
    pub fn audible_duration_s(&self) -> f64 {
        self.audible_frames() as f64 / self.sample_rate as f64
    }

    /// Nombre de trames vidéo du diaporama à `fps` : `⌈échantillons audibles × fps / fréquence⌉`
    /// ([`crate::timeline::n_frames_for_audio`]). Seul calcul utilisé par l'aperçu et l'export.
    pub fn slideshow_frames(&self, fps: u32) -> u64 {
        crate::timeline::n_frames_for_audio(self.audible_frames(), self.sample_rate, fps)
    }

    /// Silence retiré à la fin, en secondes.
    pub fn trailing_silence_s(&self) -> f64 {
        (self.total_frames - self.audible_end) as f64 / self.sample_rate as f64
    }
}

/// Seuil de silence : −40 dBFS en crête (0,01). Comparé à la **crête** de chaque échantillon
/// (tous canaux), il ne retire que ce qui est réellement inaudible : une introduction douce
/// dépasse ce seuil dès sa première note, et les pauses internes ne sont jamais examinées.
pub const SILENCE_THRESHOLD: f32 = 0.01;

/// Plage audible `[début, fin)` de `peaks` (une crête par échantillon) : du premier au dernier
/// échantillon dont la crête atteint [`SILENCE_THRESHOLD`]. Seuls les silences des **extrémités**
/// sont retirés. Repli sur le fichier entier s'il est entièrement silencieux (on ne bloque pas la
/// génération : la musique est alors utilisée telle quelle).
///
/// Référence en mémoire de ce que calcule [`PeakStream`] en flux (M-6) ; utilisée par les tests.
#[cfg(test)]
fn audible_range(peaks: &[f32]) -> (usize, usize) {
    let audible = |p: &f32| *p >= SILENCE_THRESHOLD;
    match (
        peaks.iter().position(audible),
        peaks.iter().rposition(audible),
    ) {
        (Some(start), Some(last)) => (start, last + 1),
        _ => (0, peaks.len()),
    }
}

/// Conteneur ouvert, décodeur prêt, piste sélectionnée et délai/remplissage **réels** (lus dans
/// un éventuel en-tête LAME ; 0 si absent — jamais estimés).
struct OpenedDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    delay: usize,
    padding: usize,
}

/// Ouvre `path`, sonde le conteneur et prépare un décodeur audio pour la première piste audio
/// lisible. Toute défaillance de cette étape (format non reconnu, pas de piste audio, codec non
/// pris en charge) est une [`AudioError::Unsupported`].
fn open_decoder(path: &Path) -> Result<OpenedDecoder, AudioError> {
    open_decoder_with_hint(path, path.extension().and_then(|e| e.to_str()))
}

/// Comme [`open_decoder`], avec une extension indicative explicite (un `.mp4.part` est un MP4).
fn open_decoder_with_hint(path: &Path, ext: Option<&str>) -> Result<OpenedDecoder, AudioError> {
    let file = std::fs::File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = ext {
        hint.with_extension(ext);
    }

    let format: Box<dyn FormatReader> = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|err| AudioError::Unsupported(err.to_string()))?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| AudioError::Unsupported("aucune piste audio".to_string()))?;
    let track_id = track.id;
    // Valeurs réelles de l'en-tête LAME si présent, sinon 0 (voir la note de module : on ne
    // devine jamais, on ne s'appuie jamais sur l'estimation par débit de symphonia).
    let delay = track.delay.unwrap_or(0) as usize;
    let padding = track.padding.unwrap_or(0) as usize;

    let audio_params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(|| {
            AudioError::Unsupported("paramètres de codec audio manquants".to_string())
        })?;

    // `gapless(false)` : voir la note de module — le retrait du délai/remplissage est fait à la
    // main plus loin, à partir des seules valeurs ci-dessus.
    let decoder = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default().gapless(false))
        .map_err(|err| AudioError::Unsupported(err.to_string()))?;

    Ok(OpenedDecoder {
        format,
        decoder,
        track_id,
        delay,
        padding,
    })
}

/// Caractéristiques du flux, connues dès la première trame décodée.
struct DecodeRun {
    sample_rate: u32,
    channels: u16,
}

/// Décode `opened` trame par trame, appelant `on_frame(échantillons, canaux, fréquence)` pour
/// chaque trame (échantillons `f32`, plage ±1.0, un par canal, dans l'ordre canonique).
/// `on_frame` renvoie `false` pour arrêter le décodage avant la fin du flux (utilisé par
/// [`decode_mono_i16`] pour ne pas décoder plus que `max_seconds`).
///
/// Renvoie `(caractéristiques, vraie_fin_atteinte)` : `vraie_fin_atteinte` n'est vraie que si le
/// flux s'est terminé naturellement (fin de fichier), jamais sur un arrêt anticipé ou une erreur
/// — c'est ce qui permet à l'appelant de savoir si le remplissage de fin (`padding`) s'applique
/// réellement (il ne concerne que la toute fin du flux d'origine).
///
/// **Choix documenté pour les fichiers tronqués ou partiellement corrompus** : une erreur de
/// paquet (IO ou décodage) n'interrompt pas tout l'appel, le paquet fautif est simplement ignoré
/// et la lecture continue avec le suivant (comportement recommandé par symphonia). Si le flux
/// s'arrête complètement (fin de fichier, erreur irrécupérable), on garde ce qui a déjà été
/// décodé : un MP3 tronqué est donc décodé **jusqu'où c'est possible** plutôt que de faire
/// échouer tout l'appel. Seul un fichier qui ne produit *aucune* trame exploitable est signalé en
/// erreur par l'appelant ([`AudioError::Empty`]).
fn decode_all(
    opened: OpenedDecoder,
    mut on_frame: impl FnMut(&[f32], u16, u32) -> bool,
) -> Option<(DecodeRun, bool)> {
    let OpenedDecoder {
        mut format,
        mut decoder,
        track_id,
        ..
    } = opened;
    let mut run: Option<DecodeRun> = None;
    let mut frame_buf: Vec<f32> = Vec::new();
    let mut reached_end = false;

    'decode: loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => {
                reached_end = true;
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            // Flux coupé ou corrompu en cours de lecture : on garde ce qui a déjà été décodé.
            Err(_) => break,
        };

        if packet.track_id != track_id {
            continue;
        }

        let decoded: GenericAudioBufferRef<'_> = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // Paquet invalide : on l'ignore et on continue avec le suivant, sans faire échouer
            // tout le fichier (c'est exactement le cas d'un MP3 tronqué en plein milieu).
            Err(SymphoniaError::IoError(_)) | Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        };

        if decoded.frames() == 0 {
            continue;
        }

        let spec = decoded.spec().clone();
        let channels = spec.channels().count().max(1) as u16;
        let rate = spec.rate();
        if run.is_none() {
            run = Some(DecodeRun {
                sample_rate: rate,
                channels,
            });
        }

        frame_buf.clear();
        decoded.copy_to_vec_interleaved(&mut frame_buf);
        for frame in frame_buf.chunks_exact(channels as usize) {
            if !on_frame(frame, channels, rate) {
                break 'decode;
            }
        }
    }

    run.map(|run| (run, reached_end))
}

/// Retire `start` éléments du début et `end` de la fin (bornes saturantes : jamais de panique
/// même si `start + end` dépasse la longueur, auquel cas on obtient une tranche vide).
fn trim_edges<T>(data: &[T], start: usize, end: usize) -> &[T] {
    let len = data.len();
    let start = start.min(len);
    let keep_until = len.saturating_sub(end).max(start);
    &data[start..keep_until]
}

/// Taille des blocs de crêtes conservés pour la forme d'onde (échantillons par bloc).
const PEAK_BLOCK: usize = 256;
/// Remplissage de fin retenu au plus (≈ 95 s à 44,1 kHz) : au-delà, l'en-tête est jugé corrompu.
const MAX_PADDING_HELD: usize = 1 << 22;

/// Analyse des crêtes **en flux** (M-6) : mémoire ∝ durée / [`PEAK_BLOCK`] (un `f32` par bloc de
/// 256 échantillons, soit ≈ 2 Mo pour une heure) au lieu d'un `f32` par échantillon.
///
/// Le délai de début (`delay`) est ignoré à l'entrée ; le remplissage de fin (`padding`) est
/// retenu dans une petite file et jeté à [`PeakStream::finish`] si le flux a atteint sa vraie
/// fin. Les résultats sont ceux du calcul en mémoire (`trim_edges` + `audible_range`).
struct PeakStream {
    to_skip: usize,
    padding: usize,
    held: std::collections::VecDeque<f32>,
    /// Échantillons retenus (hors délai et remplissage), index relatif au début retenu.
    count: u64,
    first_audible: Option<u64>,
    last_audible: Option<u64>,
    blocks: Vec<f32>,
}

struct PeakSummary {
    total_frames: u64,
    audible_start: u64,
    audible_end: u64,
    blocks: Vec<f32>,
}

impl PeakStream {
    fn new(delay: usize, padding: usize) -> Self {
        Self {
            to_skip: delay,
            padding: padding.min(MAX_PADDING_HELD),
            held: std::collections::VecDeque::new(),
            count: 0,
            first_audible: None,
            last_audible: None,
            blocks: Vec::new(),
        }
    }

    fn push(&mut self, peak: f32) {
        if self.to_skip > 0 {
            self.to_skip -= 1;
            return;
        }
        self.held.push_back(peak);
        if self.held.len() > self.padding
            && let Some(p) = self.held.pop_front()
        {
            self.accept(p);
        }
    }

    fn accept(&mut self, peak: f32) {
        let index = self.count;
        if peak >= SILENCE_THRESHOLD {
            self.first_audible.get_or_insert(index);
            self.last_audible = Some(index);
        }
        if index.is_multiple_of(PEAK_BLOCK as u64) {
            self.blocks.push(peak);
        } else if let Some(last) = self.blocks.last_mut() {
            *last = last.max(peak);
        }
        self.count += 1;
    }

    /// Termine l'analyse. `reached_end` : le flux s'est terminé naturellement (le remplissage
    /// retenu est alors jeté, sinon il fait partie de la musique).
    fn finish(mut self, reached_end: bool) -> Option<PeakSummary> {
        if !reached_end {
            while let Some(p) = self.held.pop_front() {
                self.accept(p);
            }
        }
        if self.count == 0 {
            return None;
        }
        let (audible_start, audible_end) = match (self.first_audible, self.last_audible) {
            (Some(first), Some(last)) => (first, last + 1),
            _ => (0, self.count),
        };
        Some(PeakSummary {
            total_frames: self.count,
            audible_start,
            audible_end,
            blocks: self.blocks,
        })
    }
}

/// Forme d'onde de `buckets` valeurs à partir des maxima par bloc (le maximum d'une case est celui
/// des blocs qu'elle recouvre : écart d'au plus un bloc de [`PEAK_BLOCK`] échantillons aux bords).
fn waveform_from_blocks(blocks: &[f32], total_frames: u64, buckets: usize) -> Vec<f32> {
    let total = total_frames as usize;
    let mut out = Vec::with_capacity(buckets);
    for bucket in 0..buckets {
        let start = bucket * total / buckets;
        let end = ((bucket + 1) * total / buckets).max(start + 1).min(total);
        let b0 = (start / PEAK_BLOCK).min(blocks.len().saturating_sub(1));
        let b1 = ((end - 1) / PEAK_BLOCK).min(blocks.len().saturating_sub(1));
        let peak = blocks[b0..=b1].iter().fold(0.0f32, |acc, &p| acc.max(p));
        out.push(peak.clamp(0.0, 1.0));
    }
    out
}

/// Décode entièrement `path` et calcule la durée exacte et la forme d'onde, en flux (mémoire
/// bornée, voir [`PeakStream`]).
pub fn analyze(path: &Path, waveform_buckets: usize) -> Result<AudioInfo, AudioError> {
    let opened = open_decoder(path)?;
    let mut stream = PeakStream::new(opened.delay, opened.padding);

    let result = decode_all(opened, |frame, _channels, _rate| {
        let peak = frame.iter().fold(0.0f32, |acc, s| acc.max(s.abs()));
        stream.push(peak.min(1.0));
        true
    });

    let Some((run, reached_end)) = result else {
        return Err(AudioError::Empty);
    };

    // Le remplissage de fin ne s'applique que si on a vraiment atteint la fin du flux d'origine
    // (sinon ce n'est pas la fin réelle, et `padding` ne décrit pas cette coupure prématurée).
    let summary = stream.finish(reached_end).ok_or(AudioError::Empty)?;
    let duration_s = summary.total_frames as f64 / run.sample_rate as f64;
    let waveform = waveform_from_blocks(
        &summary.blocks,
        summary.total_frames,
        waveform_buckets.max(1),
    );

    Ok(AudioInfo {
        path: path.to_path_buf(),
        sample_rate: run.sample_rate,
        channels: run.channels,
        total_frames: summary.total_frames,
        duration_s,
        audible_start: summary.audible_start,
        audible_end: summary.audible_end,
        waveform,
    })
}

/// Nombre de trames décodées entre deux consultations de l'annulation pendant une mesure.
const CANCEL_CHECK_FRAMES: u64 = 16_384;

/// Mesure de sonie de la portion `[start, end)` (échantillons par canal, même numérotation que
/// [`AudioInfo::audible_start`] / [`AudioInfo::audible_end`] : délai d'encodeur réel retiré) de
/// `path`, en flux (mémoire bornée, [`crate::loudness::LoudnessMeter`]).
///
/// `None` si la mesure est invalide : fichier illisible, décodage interrompu avant `end`,
/// silence, format non mesurable — ou annulation (`cancelled()` vrai ; l'appelant la distingue
/// en consultant lui-même son jeton). Ne fabrique jamais de valeur.
pub fn measure_range(
    path: &Path,
    start: u64,
    end: u64,
    cancelled: &dyn Fn() -> bool,
) -> Option<crate::loudness::SourceLoudness> {
    if end <= start {
        return None;
    }
    let opened = open_decoder(path).ok()?;
    let delay = opened.delay as u64;
    let mut meter: Option<crate::loudness::LoudnessMeter> = None;
    let mut unsupported = false;
    let mut raw: u64 = 0;
    let mut stopped = false;

    decode_all(opened, |frame, channels, rate| {
        if raw.is_multiple_of(CANCEL_CHECK_FRAMES) && cancelled() {
            stopped = true;
            return false;
        }
        let index = raw.checked_sub(delay);
        raw += 1;
        let Some(index) = index else { return true };
        if index < start {
            return true;
        }
        if index >= end {
            return false;
        }
        if meter.is_none() {
            meter = crate::loudness::LoudnessMeter::new(channels, rate);
            unsupported = meter.is_none();
        }
        match meter.as_mut() {
            Some(m) => {
                m.push_frame(frame);
                true
            }
            None => false,
        }
    })?;

    if stopped || unsupported {
        return None;
    }
    let meter = meter?;
    // Décodage interrompu avant la fin de la portion jouée : mesure invalide.
    if meter.frames() < end - start {
        return None;
    }
    meter.finish_source()
}

/// Mesure de sonie de toute la piste audio d'une vidéo (contrôle final du `.part`, « Vérifier
/// le son de vidéos… ») décodée par symphonia (`isomp4` + `aac`). `None` si le conteneur ou le
/// codec n'est pas lu, si le décodage est interrompu, si l'audio est silencieux ou si
/// `cancelled()` devient vrai.
pub fn measure_media(
    path: &Path,
    ext_hint: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Option<crate::loudness::OutputLoudness> {
    let opened = open_decoder_with_hint(path, ext_hint).ok()?;
    let mut meter: Option<crate::loudness::LoudnessMeter> = None;
    let mut unsupported = false;
    let mut count: u64 = 0;
    let mut stopped = false;

    let (_, reached_end) = decode_all(opened, |frame, channels, rate| {
        if count.is_multiple_of(CANCEL_CHECK_FRAMES) && cancelled() {
            stopped = true;
            return false;
        }
        count += 1;
        if meter.is_none() {
            meter = crate::loudness::LoudnessMeter::new(channels, rate);
            unsupported = meter.is_none();
        }
        match meter.as_mut() {
            Some(m) => {
                m.push_frame(frame);
                true
            }
            None => false,
        }
    })?;

    if stopped || unsupported || !reached_end {
        return None;
    }
    meter?.finish_output()
}

/// Réduit `peaks` (une crête par trame d'origine) à `buckets` valeurs en gardant, pour chaque
/// case, le maximum des crêtes qui s'y trouvent. Référence en mémoire de
/// [`waveform_from_blocks`] ; utilisée par les tests.
#[cfg(test)]
fn downsample_peaks(peaks: &[f32], buckets: usize) -> Vec<f32> {
    let total = peaks.len();
    let mut out = Vec::with_capacity(buckets);
    for bucket in 0..buckets {
        let start = bucket * total / buckets;
        let end = ((bucket + 1) * total / buckets).max(start + 1).min(total);
        let peak = peaks[start..end].iter().fold(0.0f32, |acc, &p| acc.max(p));
        out.push(peak.clamp(0.0, 1.0));
    }
    out
}

/// Décode en mono, rééchantillonné à `target_rate` (i16), au plus `max_seconds` secondes
/// depuis le début (après retrait du délai réel, s'il est connu).
pub fn decode_mono_i16(
    path: &Path,
    target_rate: u32,
    max_seconds: f64,
) -> Result<Vec<i16>, AudioError> {
    let opened = open_decoder(path)?;
    let (delay, padding) = (opened.delay, opened.padding);

    let mut mono: Vec<f32> = Vec::new();
    // Connu seulement après la première trame décodée (fréquence d'origine) ; tant qu'il ne
    // l'est pas, on ne limite pas encore la collecte. Inclut `delay` : il faut décoder un peu
    // plus que la fenêtre voulue pour pouvoir ensuite retirer le délai réel du début.
    let mut max_src_frames: usize = usize::MAX;

    let result = decode_all(opened, |frame, channels, rate| {
        if max_src_frames == usize::MAX {
            max_src_frames = delay + ((max_seconds * rate as f64).ceil() as usize).max(1);
        }
        let channels = channels as usize;
        let sum: f32 = frame.iter().take(channels).sum();
        mono.push(sum / channels as f32);
        // On continue tant qu'on n'a pas atteint la fenêtre voulue (délai compris).
        mono.len() < max_src_frames
    });

    let Some((run, reached_end)) = result else {
        return Err(AudioError::Empty);
    };
    if mono.is_empty() {
        return Err(AudioError::Empty);
    }
    if mono.len() > max_src_frames {
        mono.truncate(max_src_frames);
    }

    // Remplissage de fin : seulement pertinent si on a vraiment décodé jusqu'à la fin réelle du
    // fichier (fichier plus court que `max_seconds` + délai).
    let effective_padding = if reached_end { padding } else { 0 };
    let trimmed = trim_edges(&mono, delay, effective_padding);
    if trimmed.is_empty() {
        return Err(AudioError::Empty);
    }

    let resampled = resample_linear(trimmed, run.sample_rate, target_rate);

    let max_out_frames = (target_rate as f64 * max_seconds).floor() as usize;
    let mut out: Vec<i16> = resampled
        .iter()
        .map(|&s| (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16)
        .collect();
    if max_out_frames > 0 && out.len() > max_out_frames {
        out.truncate(max_out_frames);
    }

    Ok(out)
}

/// Rééchantillonnage simple par interpolation linéaire (suffisant pour une empreinte acoustique
/// ou un aperçu ; pas destiné à un rendu audio final, qui réencode le MP3 d'origine via ffmpeg).
fn resample_linear(input: &[f32], source_rate: u32, target_rate: u32) -> Vec<f32> {
    if input.is_empty() {
        return Vec::new();
    }
    if source_rate == target_rate {
        return input.to_vec();
    }

    let ratio = target_rate as f64 / source_rate as f64;
    let out_len = ((input.len() as f64) * ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);

    for i in 0..out_len {
        let src_pos = i as f64 / ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;
        let a = input[idx.min(input.len() - 1)];
        let b = input[(idx + 1).min(input.len() - 1)];
        out.push(a + (b - a) * frac);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsample_peaks_keeps_max_per_bucket() {
        let peaks = vec![0.1, 0.9, 0.2, 0.3, 0.05, 0.4];
        let out = downsample_peaks(&peaks, 2);
        assert_eq!(out.len(), 2);
        assert!((out[0] - 0.9).abs() < 1e-6);
        assert!((out[1] - 0.4).abs() < 1e-6);
    }

    #[test]
    fn downsample_peaks_handles_more_buckets_than_frames() {
        let peaks = vec![0.5, 0.25];
        let out = downsample_peaks(&peaks, 5);
        assert_eq!(out.len(), 5);
    }

    /// Le calcul en flux donne exactement la plage audible et le total du calcul en mémoire, et
    /// une forme d'onde dont chaque case est un majorant du maximum exact.
    #[test]
    fn peak_stream_matches_in_memory_reference() {
        let mut seed = 12345u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as f32 / (1u64 << 31) as f32
        };
        for (len, delay, padding, reached_end) in [
            (10_000usize, 0usize, 0usize, true),
            (10_000, 1105, 576, true),
            (10_000, 1105, 576, false),
            (3000, 2000, 2000, true),
            (777, 5, 0, true),
        ] {
            let mut peaks: Vec<f32> = (0..len).map(|_| next() * 0.005).collect();
            // Silence aux extrémités, musique au milieu.
            for p in peaks.iter_mut().skip(len / 3).take(len / 3) {
                *p = 0.3 + next() * 0.5;
            }
            let eff_padding = if reached_end { padding } else { 0 };
            let trimmed = trim_edges(&peaks, delay, eff_padding);
            let mut stream = PeakStream::new(delay, padding);
            for &p in &peaks {
                stream.push(p);
            }
            let summary = stream.finish(reached_end);
            if trimmed.is_empty() {
                assert!(summary.is_none());
                continue;
            }
            let summary = summary.unwrap();
            assert_eq!(summary.total_frames, trimmed.len() as u64);
            let (s, e) = audible_range(trimmed);
            assert_eq!(
                (summary.audible_start, summary.audible_end),
                (s as u64, e as u64)
            );
            let exact = downsample_peaks(trimmed, 40);
            let approx = waveform_from_blocks(&summary.blocks, summary.total_frames, 40);
            for (a, b) in exact.iter().zip(&approx) {
                assert!(b >= a, "la forme d'onde ne doit jamais sous-estimer");
            }
        }
    }

    /// Mémoire bornée : le nombre de blocs conservés est ≈ n / 256, pas n.
    #[test]
    fn peak_stream_memory_is_bounded_by_blocks() {
        let mut stream = PeakStream::new(0, 1000);
        for _ in 0..1_000_000 {
            stream.push(0.5);
        }
        assert!(stream.held.len() <= 1001);
        assert!(stream.blocks.len() <= 1_000_000 / PEAK_BLOCK + 1);
    }

    #[test]
    fn trim_edges_basic() {
        let data = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        assert_eq!(trim_edges(&data, 2, 3), &[2, 3, 4, 5, 6]);
        assert_eq!(trim_edges(&data, 0, 0), &data);
    }

    #[test]
    fn trim_edges_never_panics_when_bounds_exceed_length() {
        let data = [0, 1, 2];
        assert_eq!(trim_edges(&data, 10, 10), &[] as &[i32]);
        assert_eq!(trim_edges(&data, 2, 5), &[] as &[i32]);
    }

    #[test]
    fn audible_range_covers_edge_silences() {
        let (q, l) = (0.001, 0.5);
        // Sans silence.
        assert_eq!(audible_range(&[l, l, l]), (0, 3));
        // Silence au début seulement, à la fin seulement, aux deux extrémités.
        assert_eq!(audible_range(&[0.0, q, l, l]), (2, 4));
        assert_eq!(audible_range(&[l, l, q, 0.0]), (0, 2));
        assert_eq!(audible_range(&[0.0, q, l, l, 0.0]), (2, 4));
        // Pause interne conservée.
        assert_eq!(audible_range(&[0.0, l, 0.0, 0.0, l, 0.0]), (1, 5));
        // Introduction très douce (−34 dBFS) conservée.
        assert_eq!(audible_range(&[0.0, 0.02, 0.02, l, 0.0]), (1, 4));
    }

    /// Critère d'acceptation : 180 s dont 4 s de silence initial et 6 s final, 50 photos à
    /// 30 i/s → les 50 photos occupent exactement les 170 s audibles, fondus compris.
    #[test]
    fn slideshow_spans_exactly_the_audible_music() {
        let rate = 44_100u64;
        let info = AudioInfo {
            path: PathBuf::new(),
            sample_rate: rate as u32,
            channels: 2,
            total_frames: 180 * rate,
            duration_s: 180.0,
            audible_start: 4 * rate,
            audible_end: 174 * rate,
            waveform: Vec::new(),
        };
        assert_eq!(info.audible_duration_s(), 170.0);
        assert_eq!(info.audible_start_s(), 4.0);
        assert_eq!(info.trailing_silence_s(), 6.0);
        let n = info.slideshow_frames(30);
        assert_eq!(n, 170 * 30);
        let params = crate::timeline::TimelineParams::default();
        let tl = crate::timeline::plan(n, 40, &params).unwrap();
        assert_eq!(tl.slots.len(), 40);
        assert_eq!(tl.slots[0].start, 0);
        let last = tl.slots.last().unwrap();
        assert_eq!(last.start + last.len, n);
    }

    #[test]
    fn audible_range_falls_back_to_whole_file_when_silent() {
        assert_eq!(audible_range(&[0.0, 0.001, 0.0]), (0, 3));
        assert_eq!(audible_range(&[]), (0, 0));
    }

    #[test]
    fn resample_linear_identity_when_same_rate() {
        let input = vec![0.0, 0.5, 1.0, -1.0];
        let out = resample_linear(&input, 44_100, 44_100);
        assert_eq!(out, input);
    }

    #[test]
    fn resample_linear_upsamples_length() {
        let input = vec![0.0, 1.0, 0.0, -1.0];
        let out = resample_linear(&input, 10, 20);
        assert!(out.len() >= input.len() * 2 - 2);
    }

    #[test]
    fn analyze_missing_file_is_io_error() {
        let err = analyze(Path::new("/chemin/inexistant/fichier.mp3"), 10).unwrap_err();
        assert!(matches!(err, AudioError::Io(_)));
    }

    #[test]
    fn analyze_fake_mp3_text_file_is_unsupported() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("faux.mp3");
        std::fs::write(&path, b"ceci n'est pas un fichier audio, juste du texte").unwrap();
        let err = analyze(&path, 10).unwrap_err();
        assert!(matches!(err, AudioError::Unsupported(_)));
    }

    #[test]
    fn decode_mono_i16_missing_file_errors() {
        let err = decode_mono_i16(Path::new("/chemin/inexistant/fichier.mp3"), 11_025, 120.0)
            .unwrap_err();
        assert!(matches!(err, AudioError::Io(_)));
    }
}
