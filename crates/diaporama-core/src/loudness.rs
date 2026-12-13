//! Niveau sonore « du club » : mesure ITU-R BS.1770-4 / EBU R128 (crate `ebur128`), gain
//! statique plafonné par la crête vraie, étiquette `cpal-loudness` posée dans la vidéo,
//! anomalies non bloquantes.
//!
//! **Décision D-40, contrat commun cpal-video / cpal-diaporama (v1, 2026-12-11)** : ce module est
//! une copie (D-07) de `loudness.rs` de CPAL Video, le dépôt jumeau ; constantes, formule de
//! gain, format de l'étiquette, seuils, codes et libellés des anomalies sont identiques dans les
//! deux applications (même musique → même vidéo, même salle de projection). Ne rien changer ici
//! sans changer aussi l'autre dépôt ; les tests de [`tests`] sont les mêmes des deux côtés.
//!
//! - Cible fixe [`TARGET_LUFS`], crête vraie ≤ [`TP_CEILING_DBTP`] : pas de référence relative,
//!   pas de réglage, pas de limiteur ni de `loudnorm` (qui compresse). Un morceau très dynamique
//!   reste un peu plus faible, avec l'anomalie [`AnomalyCode::Quieter`].
//! - Mesure en flux ([`LoudnessMeter`]) : mémoire bornée, jamais tous les échantillons en
//!   mémoire. Une source mono est mesurée en `DualMono` (+3 dB perçus).
//! - Mesure invalide (silence, décodage interrompu, erreur) : aucun gain, statut « non
//!   mesurable », la vidéo est produite normalement. On ne fabrique jamais de valeur.

use serde::{Deserialize, Serialize};

/// Sonie intégrée visée (LUFS).
pub const TARGET_LUFS: f64 = -18.0;
/// Crête vraie maximale visée (dBTP).
pub const TP_CEILING_DBTP: f64 = -1.5;
/// Version de l'algorithme (préfixe `cpal-loudness=v1` de l'étiquette).
pub const LOUDNESS_ALGO_VERSION: u32 = 1;
/// En dessous (ou −∞), la mesure est invalide : silence ou presque.
pub const MIN_MEASURABLE_LUFS: f64 = -70.0;
/// En dessous de cette valeur absolue (dB), le filtre `volume` peut être omis (équivalent).
pub const NEGLIGIBLE_GAIN_DB: f64 = 0.05;

/// Écrêtage : un échantillon est « à pleine échelle » si |x| ≥ ce seuil.
pub const CLIP_LEVEL: f32 = 0.999;
/// Écrêtage : longueur minimale d'une suite d'échantillons à pleine échelle (même canal).
pub const CLIP_RUN_MIN: u32 = 3;
/// Écrêtage : nombre de suites à partir duquel la source est jugée saturée…
pub const CLIP_RUNS_ABSOLUTE: u64 = 50;
/// … ou une suite en moyenne toutes les `CLIP_RUNS_PER_S` secondes.
pub const CLIP_RUNS_PER_S: f64 = 10.0;
/// Silence interne : crête sous −50 dBFS (tous canaux)…
pub const LONG_SILENCE_DBFS: f64 = -50.0;
/// … pendant plus de 3 s.
pub const LONG_SILENCE_S: f64 = 3.0;
/// Gain au-delà duquel l'enregistrement est jugé très faible.
pub const VERY_LOW_GAIN_DB: f64 = 12.0;
/// Écart (gain voulu − gain appliqué) au-delà duquel la vidéo est signalée « moins forte ».
pub const QUIETER_MARGIN_DB: f64 = 1.0;
/// Contrôle final : crête vraie de sortie au-delà de laquelle on avertit.
pub const OUTPUT_PEAK_DBTP: f64 = -1.0;
/// Contrôle final : écart toléré à la cible (LU), hors gain plafonné.
pub const OUTPUT_TOLERANCE_LU: f64 = 2.0;

/// Mesure de la musique d'origine sur la portion jouée.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SourceLoudness {
    /// Sonie intégrée (LUFS).
    pub integrated_lufs: f64,
    /// Crête vraie maximale sur les canaux (dBTP).
    pub true_peak_dbtp: f64,
    /// Plus grand nombre de suites d'au moins [`CLIP_RUN_MIN`] échantillons à pleine échelle
    /// sur un même canal.
    pub clip_runs: u64,
    /// Plus long silence **interne** (crête < [`LONG_SILENCE_DBFS`], entre deux passages
    /// audibles ; silences du début et de la fin exclus) dans la portion mesurée, en secondes.
    pub longest_silence_s: f64,
    /// Durée mesurée, en secondes.
    pub duration_s: f64,
}

impl SourceLoudness {
    /// Source jugée saturée (anomalie `clipping`).
    pub fn is_clipped(&self) -> bool {
        self.clip_runs >= CLIP_RUNS_ABSOLUTE
            || (self.clip_runs > 0
                && self.clip_runs as f64 * CLIP_RUNS_PER_S >= self.duration_s.max(f64::EPSILON))
    }
}

/// Mesure du fichier produit (contrôle final).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OutputLoudness {
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
}

/// Gain à appliquer, calculé par [`compute_gain`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Gain {
    /// Gain appliqué (dB), arrondi à 0,01 dB.
    pub gain_db: f64,
    /// Gain qui amènerait exactement à la cible (dB).
    pub target_gain_db: f64,
    /// Vrai si la crête vraie a limité le gain (morceau très dynamique).
    pub capped: bool,
}

/// Vrai si `integrated_lufs` est une mesure exploitable.
pub fn is_measurable(integrated_lufs: f64) -> bool {
    integrated_lufs.is_finite() && integrated_lufs >= MIN_MEASURABLE_LUFS
}

/// Formule du contrat : `min(cible − I, plafond − TP)`, arrondi à 0,01 dB ; `None` si la mesure
/// est invalide.
pub fn compute_gain(integrated_lufs: f64, true_peak_dbtp: f64) -> Option<Gain> {
    if !is_measurable(integrated_lufs) || true_peak_dbtp.is_nan() {
        return None;
    }
    let g_target = TARGET_LUFS - integrated_lufs;
    let g_peak = TP_CEILING_DBTP - true_peak_dbtp;
    let gain = g_target.min(g_peak);
    Some(Gain {
        gain_db: (gain * 100.0).round() / 100.0,
        target_gain_db: g_target,
        capped: g_peak < g_target - 0.05,
    })
}

/// Filtre ffmpeg à insérer après `atrim`/`asetpts` (`volume=-6.80dB`), ou `None` si le gain est
/// négligeable.
pub fn volume_filter(gain: &Gain) -> Option<String> {
    (gain.gain_db.abs() >= NEGLIGIBLE_GAIN_DB).then(|| format!("volume={:.2}dB", gain.gain_db))
}

// ─── étiquette de métadonnées ───────────────────────────────────────────────

/// Préfixe de l'étiquette.
pub const TAG_PREFIX: &str = "cpal-loudness";

/// Contenu de l'étiquette `comment` de la vidéo.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LoudnessTag {
    Measured {
        target: f64,
        src_i: f64,
        src_tp: f64,
        gain: f64,
        capped: bool,
        clip: bool,
    },
    Unmeasured {
        target: f64,
    },
}

/// Nombre avec 1 décimale, point décimal, sans « -0.0 ».
fn one_decimal(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    format!("{rounded:.1}")
}

impl LoudnessTag {
    /// Étiquette d'une vidéo dont la musique a été mesurée (`source`) ou non (`None`).
    pub fn from_source(source: Option<&SourceLoudness>) -> Self {
        match source.and_then(|s| compute_gain(s.integrated_lufs, s.true_peak_dbtp).map(|g| (s, g)))
        {
            Some((s, g)) => LoudnessTag::Measured {
                target: TARGET_LUFS,
                src_i: s.integrated_lufs,
                src_tp: s.true_peak_dbtp,
                gain: g.gain_db,
                capped: g.capped,
                clip: s.is_clipped(),
            },
            None => LoudnessTag::Unmeasured {
                target: TARGET_LUFS,
            },
        }
    }

    /// `cpal-loudness=v1;target=-18.0;src_i=-11.2;src_tp=-0.3;gain=-6.8;capped=0;clip=0`, ou
    /// `cpal-loudness=v1;target=-18.0;status=unmeasured`.
    pub fn format(&self) -> String {
        let head = format!("{TAG_PREFIX}=v{LOUDNESS_ALGO_VERSION}");
        match *self {
            LoudnessTag::Measured {
                target,
                src_i,
                src_tp,
                gain,
                capped,
                clip,
            } => format!(
                "{head};target={};src_i={};src_tp={};gain={};capped={};clip={}",
                one_decimal(target),
                one_decimal(src_i),
                one_decimal(src_tp),
                one_decimal(gain),
                u8::from(capped),
                u8::from(clip),
            ),
            LoudnessTag::Unmeasured { target } => {
                format!("{head};target={};status=unmeasured", one_decimal(target))
            }
        }
    }

    /// Analyse une étiquette (espaces autour tolérés, clés inconnues ignorées) ; `None` si ce
    /// n'est pas une étiquette `cpal-loudness=v1` complète.
    pub fn parse(text: &str) -> Option<Self> {
        let mut fields = text.trim().split(';').map(str::trim);
        if fields.next()? != format!("{TAG_PREFIX}=v{LOUDNESS_ALGO_VERSION}") {
            return None;
        }
        let mut target = None;
        let mut src_i = None;
        let mut src_tp = None;
        let mut gain = None;
        let mut capped = None;
        let mut clip = None;
        let mut unmeasured = false;
        let num = |v: &str| v.parse::<f64>().ok().filter(|x| x.is_finite());
        let flag = |v: &str| match v {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        };
        for field in fields {
            let (key, value) = field.split_once('=')?;
            match key.trim() {
                "target" => target = Some(num(value.trim())?),
                "src_i" => src_i = Some(num(value.trim())?),
                "src_tp" => src_tp = Some(num(value.trim())?),
                "gain" => gain = Some(num(value.trim())?),
                "capped" => capped = Some(flag(value.trim())?),
                "clip" => clip = Some(flag(value.trim())?),
                "status" => {
                    if value.trim() != "unmeasured" {
                        return None;
                    }
                    unmeasured = true;
                }
                _ => {}
            }
        }
        let target = target?;
        if unmeasured {
            return Some(LoudnessTag::Unmeasured { target });
        }
        Some(LoudnessTag::Measured {
            target,
            src_i: src_i?,
            src_tp: src_tp?,
            gain: gain?,
            capped: capped?,
            clip: clip?,
        })
    }
}

// ─── anomalies ───────────────────────────────────────────────────────────────

/// Codes d'anomalie du contrat (toutes non bloquantes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnomalyCode {
    Clipping,
    Quieter,
    VeryLow,
    LongSilence,
    OutputPeak,
    OutputOff,
    Unmeasured,
}

/// Anomalie : code et libellé utilisateur (français simple, identique dans les deux apps).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anomaly {
    pub code: AnomalyCode,
    pub message: String,
}

impl Anomaly {
    fn new(code: AnomalyCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn clipping() -> Self {
        Self::new(
            AnomalyCode::Clipping,
            "La musique d'origine est saturée par endroits (son qui grésille). Choisissez une autre version du morceau si vous en avez une.",
        )
    }

    /// `missing_db` : gain manquant pour atteindre la cible (arrondi à l'entier dans le texte).
    pub fn quieter(missing_db: f64) -> Self {
        Self::new(
            AnomalyCode::Quieter,
            format!(
                "Morceau très dynamique : la vidéo sera un peu moins forte que les autres (environ {} dB).",
                missing_db.round() as i64
            ),
        )
    }

    pub fn very_low() -> Self {
        Self::new(
            AnomalyCode::VeryLow,
            "Enregistrement très faible : le volume a été fortement remonté.",
        )
    }

    pub fn long_silence(seconds: f64) -> Self {
        Self::new(
            AnomalyCode::LongSilence,
            format!(
                "La musique contient un long silence (environ {} s).",
                seconds.round() as i64
            ),
        )
    }

    pub fn output_peak() -> Self {
        Self::new(
            AnomalyCode::OutputPeak,
            "Crête sonore élevée dans la vidéo produite.",
        )
    }

    pub fn output_off() -> Self {
        Self::new(
            AnomalyCode::OutputOff,
            "Le niveau de la vidéo s'écarte de celui du club.",
        )
    }

    pub fn unmeasured() -> Self {
        Self::new(
            AnomalyCode::Unmeasured,
            "Le niveau sonore n'a pas pu être mesuré ; la musique est utilisée telle quelle.",
        )
    }
}

/// Statut global affiché quand il n'y a aucune anomalie.
pub const STATUS_OK: &str = "Son : niveau du club ✓";
/// Statut global affiché quand il y a au moins une anomalie (suivi des libellés).
pub const STATUS_CHECK: &str = "Son : à vérifier";

/// Anomalies de la source (prévention et rendu) : `clipping`, `quieter`, `very_low`,
/// `long_silence`, ou `unmeasured` si la mesure est invalide.
pub fn source_anomalies(source: Option<&SourceLoudness>) -> Vec<Anomaly> {
    let Some(s) = source else {
        return vec![Anomaly::unmeasured()];
    };
    let Some(gain) = compute_gain(s.integrated_lufs, s.true_peak_dbtp) else {
        return vec![Anomaly::unmeasured()];
    };
    let mut out = Vec::new();
    if s.is_clipped() {
        out.push(Anomaly::clipping());
    }
    out.extend(gain_anomalies(&gain));
    if s.longest_silence_s > LONG_SILENCE_S {
        out.push(Anomaly::long_silence(s.longest_silence_s));
    }
    out
}

/// `quieter` et `very_low` d'après le gain.
fn gain_anomalies(gain: &Gain) -> Vec<Anomaly> {
    let mut out = Vec::new();
    let missing = gain.target_gain_db - gain.gain_db;
    if gain.capped && missing > QUIETER_MARGIN_DB {
        out.push(Anomaly::quieter(missing));
    }
    if gain.gain_db > VERY_LOW_GAIN_DB {
        out.push(Anomaly::very_low());
    }
    out
}

/// Anomalies du contrôle final : `output_peak`, et `output_off` si le gain n'a pas été plafonné
/// (`capped`) ; rien si la sortie n'a pas pu être mesurée (« non contrôlé »).
pub fn output_anomalies(output: Option<&OutputLoudness>, capped: bool) -> Vec<Anomaly> {
    let Some(o) = output else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if o.true_peak_dbtp > OUTPUT_PEAK_DBTP {
        out.push(Anomaly::output_peak());
    }
    if !capped
        && (!is_measurable(o.integrated_lufs)
            || (o.integrated_lufs - TARGET_LUFS).abs() > OUTPUT_TOLERANCE_LU)
    {
        out.push(Anomaly::output_off());
    }
    out
}

// ─── rapport ─────────────────────────────────────────────────────────────────

/// Bilan sonore d'une vidéo produite, joint au rapport de vérification (jamais bloquant).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundReport {
    /// Mesure de la musique (portion jouée) ; `None` = non mesurable.
    pub source: Option<SourceLoudness>,
    /// Gain appliqué ; `None` = aucun (mesure invalide).
    pub gain: Option<Gain>,
    /// Mesure du fichier produit ; `None` = « non contrôlé ».
    pub output: Option<OutputLoudness>,
    pub anomalies: Vec<Anomaly>,
    /// Étiquette posée dans la vidéo.
    pub tag: String,
    /// « Son : niveau du club ✓ » ou « Son : à vérifier ».
    pub status: String,
}

impl SoundReport {
    pub fn new(source: Option<SourceLoudness>, output: Option<OutputLoudness>) -> Self {
        let gain = source.and_then(|s| compute_gain(s.integrated_lufs, s.true_peak_dbtp));
        let mut anomalies = source_anomalies(source.as_ref());
        // Sans gain (mesure invalide), l'écart à la cible est déjà expliqué par `unmeasured`.
        if gain.is_some() {
            anomalies.extend(output_anomalies(
                output.as_ref(),
                gain.is_some_and(|g| g.capped),
            ));
        } else {
            anomalies.extend(
                output_anomalies(output.as_ref(), true)
                    .into_iter()
                    .filter(|a| a.code == AnomalyCode::OutputPeak),
            );
        }
        let status = status_label(&anomalies).to_string();
        Self {
            source,
            gain,
            output,
            anomalies,
            tag: LoudnessTag::from_source(source.as_ref()).format(),
            status,
        }
    }
}

pub fn status_label(anomalies: &[Anomaly]) -> &'static str {
    if anomalies.is_empty() {
        STATUS_OK
    } else {
        STATUS_CHECK
    }
}

/// Verdict d'une vidéo existante (« Vérifier le son de vidéos… »).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoVerdict {
    /// Étiquette lue dans la vidéo (`None` : produite avant le contrôle du son, ou autre outil).
    pub tag: Option<LoudnessTag>,
    /// Mesure du son de la vidéo ; `None` = non mesurable.
    pub output: Option<OutputLoudness>,
    pub anomalies: Vec<Anomaly>,
    /// Une phrase par vidéo.
    pub verdict: String,
}

/// Verdict d'après l'étiquette (si présente) et la mesure du fichier.
pub fn assess_video(tag: Option<LoudnessTag>, output: Option<OutputLoudness>) -> VideoVerdict {
    let mut anomalies = Vec::new();
    let mut capped = false;
    match tag {
        Some(LoudnessTag::Measured {
            target,
            src_i,
            gain,
            capped: tag_capped,
            clip,
            ..
        }) => {
            capped = tag_capped;
            if clip {
                anomalies.push(Anomaly::clipping());
            }
            anomalies.extend(gain_anomalies(&Gain {
                gain_db: gain,
                target_gain_db: target - src_i,
                capped,
            }));
        }
        Some(LoudnessTag::Unmeasured { .. }) => {
            anomalies.push(Anomaly::unmeasured());
            capped = true;
        }
        None => {}
    }
    anomalies.extend(output_anomalies(output.as_ref(), capped));

    let labels = anomalies
        .iter()
        .map(|a| a.message.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let verdict = match (tag.is_some(), output.is_some(), anomalies.is_empty()) {
        (false, false, true) => "Le son de cette vidéo n'a pas pu être mesuré.".to_string(),
        (true, false, true) => {
            "Conforme au niveau du club d'après son étiquette (le son n'a pas pu être mesuré)."
                .to_string()
        }
        (true, true, true) => "Conforme au niveau du club.".to_string(),
        (true, _, false) => labels,
        (false, _, true) => {
            "Produite avant le contrôle du son ; niveau conforme à celui du club.".to_string()
        }
        (false, _, false) => format!("Produite avant le contrôle du son. {labels}"),
    };
    VideoVerdict {
        tag,
        output,
        anomalies,
        verdict,
    }
}

// ─── mesure en flux ──────────────────────────────────────────────────────────

/// Nombre de trames accumulées avant chaque appel à `ebur128` (mémoire bornée).
const METER_CHUNK_FRAMES: usize = 4096;

/// Mesure en flux : alimentée trame par trame (un échantillon `f32` par canal), elle calcule la
/// sonie intégrée, la crête vraie, les suites d'échantillons écrêtés et le plus long silence.
pub struct LoudnessMeter {
    ebu: ebur128::EbuR128,
    channels: usize,
    rate: u32,
    buf: Vec<f32>,
    frames: u64,
    clip_current: Vec<u32>,
    clip_runs: Vec<u64>,
    /// Trames silencieuses consécutives en cours (depuis le dernier passage audible).
    silence_current: u64,
    /// Plus long silence interne terminé (suivi d'un passage audible).
    silence_longest: u64,
    /// Un passage audible a déjà été vu : un silence n'est interne qu'après lui.
    heard: bool,
    silence_level: f32,
    failed: bool,
}

impl LoudnessMeter {
    /// `None` si le format n'est pas mesurable (0 canal, plus de 6 canaux, fréquence invalide).
    pub fn new(channels: u16, rate: u32) -> Option<Self> {
        if channels == 0 || channels > 6 || rate == 0 {
            return None;
        }
        let mode = ebur128::Mode::I | ebur128::Mode::TRUE_PEAK | ebur128::Mode::SAMPLE_PEAK;
        let mut ebu = ebur128::EbuR128::new(channels as u32, rate, mode).ok()?;
        if channels == 1 {
            ebu.set_channel(0, ebur128::Channel::DualMono).ok()?;
        }
        Some(Self {
            ebu,
            channels: channels as usize,
            rate,
            buf: Vec::with_capacity(METER_CHUNK_FRAMES * channels as usize),
            frames: 0,
            clip_current: vec![0; channels as usize],
            clip_runs: vec![0; channels as usize],
            silence_current: 0,
            silence_longest: 0,
            heard: false,
            silence_level: 10f64.powf(LONG_SILENCE_DBFS / 20.0) as f32,
            failed: false,
        })
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Ajoute des échantillons entrelacés (longueur multiple du nombre de canaux).
    pub fn push_interleaved(&mut self, samples: &[f32]) {
        for frame in samples.chunks_exact(self.channels) {
            self.push_frame(frame);
        }
    }

    /// Ajoute une trame (un échantillon par canal).
    pub fn push_frame(&mut self, frame: &[f32]) {
        let mut peak = 0.0f32;
        for (c, &x) in frame.iter().take(self.channels).enumerate() {
            let a = x.abs();
            peak = peak.max(a);
            if a >= CLIP_LEVEL {
                self.clip_current[c] += 1;
                if self.clip_current[c] == CLIP_RUN_MIN {
                    self.clip_runs[c] += 1;
                }
            } else {
                self.clip_current[c] = 0;
            }
        }
        if peak < self.silence_level {
            self.silence_current += 1;
        } else {
            // Fin d'un silence : interne seulement s'il suit un passage audible.
            if self.heard {
                self.silence_longest = self.silence_longest.max(self.silence_current);
            }
            self.heard = true;
            self.silence_current = 0;
        }
        self.buf
            .extend_from_slice(&frame[..self.channels.min(frame.len())]);
        // Trame incomplète (ne devrait pas arriver) : complétée par du silence.
        self.buf
            .resize(self.buf.len().next_multiple_of(self.channels), 0.0);
        self.frames += 1;
        if self.buf.len() >= METER_CHUNK_FRAMES * self.channels {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if !self.buf.is_empty() && self.ebu.add_frames_f32(&self.buf).is_err() {
            self.failed = true;
        }
        self.buf.clear();
    }

    /// Nombre de trames reçues.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    fn peaks_and_loudness(&mut self) -> Option<(f64, f64)> {
        self.flush();
        if self.failed || self.frames == 0 {
            return None;
        }
        let integrated = self.ebu.loudness_global().ok()?;
        if !is_measurable(integrated) {
            return None;
        }
        let mut tp = 0.0f64;
        for c in 0..self.channels as u32 {
            tp = tp.max(self.ebu.true_peak(c).ok()?);
        }
        if tp <= 0.0 {
            return None;
        }
        Some((integrated, 20.0 * tp.log10()))
    }

    /// Mesure de source ; `None` si invalide (silence, erreur).
    pub fn finish_source(mut self) -> Option<SourceLoudness> {
        let (integrated_lufs, true_peak_dbtp) = self.peaks_and_loudness()?;
        Some(SourceLoudness {
            integrated_lufs,
            true_peak_dbtp,
            clip_runs: self.clip_runs.iter().copied().max().unwrap_or(0),
            longest_silence_s: self.silence_longest as f64 / self.rate as f64,
            duration_s: self.frames as f64 / self.rate as f64,
        })
    }

    /// Mesure de sortie ; `None` si invalide.
    pub fn finish_output(mut self) -> Option<OutputLoudness> {
        let (integrated_lufs, true_peak_dbtp) = self.peaks_and_loudness()?;
        Some(OutputLoudness {
            integrated_lufs,
            true_peak_dbtp,
        })
    }
}

#[cfg(test)]
mod tests {
    //! Cas de test du contrat commun : identiques dans cpal-video et cpal-diaporama.
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn constants_match_the_contract() {
        assert_eq!(TARGET_LUFS, -18.0);
        assert_eq!(TP_CEILING_DBTP, -1.5);
        assert_eq!(LOUDNESS_ALGO_VERSION, 1);
    }

    #[test]
    fn gain_reaches_target_when_peak_allows() {
        // Source faible : −30 LUFS, crête −20 dBTP → +12 dB (plafond +18,5 : non atteint).
        let g = compute_gain(-30.0, -20.0).unwrap();
        assert!(close(g.gain_db, 12.0, 1e-9));
        assert!(!g.capped);
        // Master fort : −11,2 LUFS, crête −0,3 dBTP → −6,8 dB.
        let g = compute_gain(-11.2, -0.3).unwrap();
        assert!(close(g.gain_db, -6.8, 1e-9));
        assert!(!g.capped);
    }

    #[test]
    fn gain_is_capped_by_true_peak() {
        // Morceau dynamique : −26 LUFS, crête −3 dBTP → voulu +8, plafond +1,5.
        let g = compute_gain(-26.0, -3.0).unwrap();
        assert!(close(g.gain_db, 1.5, 1e-9));
        assert!(close(g.target_gain_db, 8.0, 1e-9));
        assert!(g.capped);
        // Écart de moins de 0,05 dB : pas « plafonné ».
        let g = compute_gain(-18.0, -1.47).unwrap();
        assert!(close(g.gain_db, -0.03, 1e-9));
        assert!(!g.capped);
    }

    #[test]
    fn gain_is_rounded_to_hundredths() {
        let g = compute_gain(-14.123, -5.0).unwrap();
        assert!(close(g.gain_db, -3.88, 1e-9));
    }

    #[test]
    fn invalid_measure_gives_no_gain() {
        assert!(compute_gain(f64::NEG_INFINITY, -10.0).is_none());
        assert!(compute_gain(-70.5, -40.0).is_none());
        assert!(compute_gain(f64::NAN, -10.0).is_none());
        assert!(compute_gain(-70.0, -40.0).is_some());
    }

    #[test]
    fn volume_filter_is_omitted_when_negligible() {
        let g = compute_gain(-18.02, -5.0).unwrap();
        assert_eq!(volume_filter(&g), None);
        let g = compute_gain(-11.2, -0.3).unwrap();
        assert_eq!(volume_filter(&g).as_deref(), Some("volume=-6.80dB"));
        let g = compute_gain(-30.0, -20.0).unwrap();
        assert_eq!(volume_filter(&g).as_deref(), Some("volume=12.00dB"));
    }

    #[test]
    fn tag_format_matches_contract_example() {
        let tag = LoudnessTag::Measured {
            target: -18.0,
            src_i: -11.2,
            src_tp: -0.3,
            gain: -6.8,
            capped: false,
            clip: false,
        };
        assert_eq!(
            tag.format(),
            "cpal-loudness=v1;target=-18.0;src_i=-11.2;src_tp=-0.3;gain=-6.8;capped=0;clip=0"
        );
        assert_eq!(
            LoudnessTag::Unmeasured { target: -18.0 }.format(),
            "cpal-loudness=v1;target=-18.0;status=unmeasured"
        );
    }

    #[test]
    fn tag_format_rounds_to_one_decimal_without_negative_zero() {
        let tag = LoudnessTag::Measured {
            target: -18.0,
            src_i: -17.96,
            src_tp: -0.04,
            gain: 0.04,
            capped: true,
            clip: true,
        };
        assert_eq!(
            tag.format(),
            "cpal-loudness=v1;target=-18.0;src_i=-18.0;src_tp=0.0;gain=0.0;capped=1;clip=1"
        );
    }

    #[test]
    fn tag_parse_round_trips() {
        let text =
            "cpal-loudness=v1;target=-18.0;src_i=-11.2;src_tp=-0.3;gain=-6.8;capped=0;clip=0";
        let tag = LoudnessTag::parse(text).unwrap();
        assert_eq!(
            tag,
            LoudnessTag::Measured {
                target: -18.0,
                src_i: -11.2,
                src_tp: -0.3,
                gain: -6.8,
                capped: false,
                clip: false,
            }
        );
        assert_eq!(tag.format(), text);
        let text = "cpal-loudness=v1;target=-18.0;status=unmeasured";
        assert_eq!(
            LoudnessTag::parse(text),
            Some(LoudnessTag::Unmeasured { target: -18.0 })
        );
        // Espaces et clés inconnues tolérés.
        assert!(
            LoudnessTag::parse(
                " cpal-loudness=v1; target=-18.0;src_i=-20.0;src_tp=-3.0;gain=2.0;capped=0;clip=1;out_i=-18.1 "
            )
            .is_some()
        );
    }

    #[test]
    fn tag_parse_rejects_other_texts() {
        for text in [
            "",
            "Encodé avec un autre outil",
            "cpal-loudness=v2;target=-18.0;status=unmeasured",
            "cpal-loudness=v1;src_i=-11.2;src_tp=-0.3;gain=-6.8;capped=0;clip=0",
            "cpal-loudness=v1;target=-18.0;src_i=-11.2;src_tp=-0.3;gain=-6.8;capped=2;clip=0",
            "cpal-loudness=v1;target=-18.0;src_i=abc;src_tp=-0.3;gain=-6.8;capped=0;clip=0",
            "cpal-loudness=v1;target=-18.0;src_i=-11.2;gain=-6.8;capped=0;clip=0",
            "cpal-loudness=v1;target=-18.0;status=autre",
        ] {
            assert_eq!(LoudnessTag::parse(text), None, "{text:?}");
        }
    }

    fn source(i: f64, tp: f64) -> SourceLoudness {
        SourceLoudness {
            integrated_lufs: i,
            true_peak_dbtp: tp,
            clip_runs: 0,
            longest_silence_s: 0.0,
            duration_s: 180.0,
        }
    }

    fn codes(anomalies: &[Anomaly]) -> Vec<AnomalyCode> {
        anomalies.iter().map(|a| a.code).collect()
    }

    #[test]
    fn source_anomalies_follow_the_contract() {
        assert!(source_anomalies(Some(&source(-11.2, -0.3))).is_empty());
        assert_eq!(codes(&source_anomalies(None)), [AnomalyCode::Unmeasured]);
        assert_eq!(
            codes(&source_anomalies(Some(&source(f64::NEG_INFINITY, -90.0)))),
            [AnomalyCode::Unmeasured]
        );
        // Plafonné de 6,5 dB → « environ 7 dB ».
        let a = source_anomalies(Some(&source(-26.0, -3.0)));
        assert_eq!(codes(&a), [AnomalyCode::Quieter]);
        assert_eq!(
            a[0].message,
            "Morceau très dynamique : la vidéo sera un peu moins forte que les autres (environ 7 dB)."
        );
        // Plafonné d'1 dB tout juste : pas d'avertissement.
        assert!(source_anomalies(Some(&source(-20.0, -2.5))).is_empty());
        // +14 dB.
        assert_eq!(
            codes(&source_anomalies(Some(&source(-32.0, -20.0)))),
            [AnomalyCode::VeryLow]
        );
        let mut s = source(-14.0, -0.1);
        s.clip_runs = 50;
        s.longest_silence_s = 4.4;
        let a = source_anomalies(Some(&s));
        assert_eq!(codes(&a), [AnomalyCode::Clipping, AnomalyCode::LongSilence]);
        assert_eq!(
            a[1].message,
            "La musique contient un long silence (environ 4 s)."
        );
    }

    #[test]
    fn clipping_thresholds() {
        let mut s = source(-10.0, 0.0);
        s.clip_runs = 49;
        s.duration_s = 600.0;
        assert!(!s.is_clipped());
        s.clip_runs = 50;
        assert!(s.is_clipped());
        // Une suite par 10 s en moyenne : 18 suites sur 3 min.
        s.duration_s = 180.0;
        s.clip_runs = 17;
        assert!(!s.is_clipped());
        s.clip_runs = 18;
        assert!(s.is_clipped());
        s.clip_runs = 0;
        s.duration_s = 0.0;
        assert!(!s.is_clipped());
    }

    #[test]
    fn output_anomalies_follow_the_contract() {
        let ok = OutputLoudness {
            integrated_lufs: -18.1,
            true_peak_dbtp: -2.0,
        };
        assert!(output_anomalies(Some(&ok), false).is_empty());
        assert!(output_anomalies(None, false).is_empty());
        let hot = OutputLoudness {
            integrated_lufs: -15.5,
            true_peak_dbtp: -0.5,
        };
        assert_eq!(
            codes(&output_anomalies(Some(&hot), false)),
            [AnomalyCode::OutputPeak, AnomalyCode::OutputOff]
        );
        // Plafonné : l'écart à la cible est attendu.
        let quiet = OutputLoudness {
            integrated_lufs: -24.0,
            true_peak_dbtp: -1.6,
        };
        assert!(output_anomalies(Some(&quiet), true).is_empty());
        assert_eq!(
            codes(&output_anomalies(Some(&quiet), false)),
            [AnomalyCode::OutputOff]
        );
    }

    #[test]
    fn report_status_and_tag() {
        let ok = SoundReport::new(
            Some(source(-11.2, -0.3)),
            Some(OutputLoudness {
                integrated_lufs: -18.1,
                true_peak_dbtp: -7.2,
            }),
        );
        assert_eq!(ok.status, "Son : niveau du club ✓");
        assert!(ok.anomalies.is_empty());
        assert_eq!(
            ok.tag,
            "cpal-loudness=v1;target=-18.0;src_i=-11.2;src_tp=-0.3;gain=-6.8;capped=0;clip=0"
        );
        let none = SoundReport::new(None, None);
        assert_eq!(none.status, "Son : à vérifier");
        assert_eq!(codes(&none.anomalies), [AnomalyCode::Unmeasured]);
        assert_eq!(none.tag, "cpal-loudness=v1;target=-18.0;status=unmeasured");
        assert!(none.gain.is_none());
        // Sortie non contrôlée : pas d'anomalie de sortie.
        let unchecked = SoundReport::new(Some(source(-11.2, -0.3)), None);
        assert!(unchecked.anomalies.is_empty());
    }

    #[test]
    fn video_verdicts() {
        let ok_out = Some(OutputLoudness {
            integrated_lufs: -18.2,
            true_peak_dbtp: -3.0,
        });
        let tag = LoudnessTag::parse(
            "cpal-loudness=v1;target=-18.0;src_i=-11.2;src_tp=-0.3;gain=-6.8;capped=0;clip=0",
        );
        assert_eq!(
            assess_video(tag, ok_out).verdict,
            "Conforme au niveau du club."
        );
        assert_eq!(
            assess_video(None, ok_out).verdict,
            "Produite avant le contrôle du son ; niveau conforme à celui du club."
        );
        let loud = Some(OutputLoudness {
            integrated_lufs: -9.0,
            true_peak_dbtp: 0.4,
        });
        let v = assess_video(None, loud);
        assert_eq!(
            codes(&v.anomalies),
            [AnomalyCode::OutputPeak, AnomalyCode::OutputOff]
        );
        assert_eq!(
            v.verdict,
            "Produite avant le contrôle du son. Crête sonore élevée dans la vidéo produite. Le niveau de la vidéo s'écarte de celui du club."
        );
        assert_eq!(
            assess_video(None, None).verdict,
            "Le son de cette vidéo n'a pas pu être mesuré."
        );
        let capped = LoudnessTag::parse(
            "cpal-loudness=v1;target=-18.0;src_i=-26.0;src_tp=-3.0;gain=1.5;capped=1;clip=1",
        );
        let quiet = Some(OutputLoudness {
            integrated_lufs: -24.5,
            true_peak_dbtp: -1.6,
        });
        let v = assess_video(capped, quiet);
        assert_eq!(
            codes(&v.anomalies),
            [AnomalyCode::Clipping, AnomalyCode::Quieter]
        );
        let unmeasured = LoudnessTag::parse("cpal-loudness=v1;target=-18.0;status=unmeasured");
        assert_eq!(
            codes(&assess_video(unmeasured, None).anomalies),
            [AnomalyCode::Unmeasured]
        );
    }

    /// Sinus 997 Hz à `amplitude` (pleine échelle = 1), `seconds` s, `channels` canaux identiques.
    fn sine(meter: &mut LoudnessMeter, amplitude: f32, seconds: f64, channels: usize) {
        let rate = 48_000.0;
        let n = (seconds * rate) as usize;
        let mut frame = vec![0.0f32; channels];
        for i in 0..n {
            let x = amplitude * (2.0 * std::f64::consts::PI * 997.0 * i as f64 / rate).sin() as f32;
            frame.fill(x);
            meter.push_frame(&frame);
        }
    }

    #[test]
    fn meter_measures_stereo_sine_at_known_level() {
        // Sinus stéréo 997 Hz à −20 dBFS crête : −20 − 3,01 + 3,01 ≈ −20 LUFS (BS.1770 :
        // un sinus 997 Hz à 0 dBFS sur un canal ≈ −3,01 LUFS ; deux canaux : +3,01).
        let mut m = LoudnessMeter::new(2, 48_000).unwrap();
        sine(&mut m, 0.1, 10.0, 2);
        let s = m.finish_source().unwrap();
        assert!(close(s.integrated_lufs, -20.0, 0.3), "{s:?}");
        assert!(close(s.true_peak_dbtp, -20.0, 0.3), "{s:?}");
        assert_eq!(s.clip_runs, 0);
        assert!(s.longest_silence_s < 0.01);
    }

    #[test]
    fn meter_measures_mono_as_dual_mono() {
        let mut stereo = LoudnessMeter::new(2, 48_000).unwrap();
        sine(&mut stereo, 0.1, 5.0, 2);
        let mut mono = LoudnessMeter::new(1, 48_000).unwrap();
        sine(&mut mono, 0.1, 5.0, 1);
        let (s, m) = (
            stereo.finish_source().unwrap(),
            mono.finish_source().unwrap(),
        );
        assert!(
            close(s.integrated_lufs, m.integrated_lufs, 0.05),
            "{s:?} {m:?}"
        );
    }

    #[test]
    fn meter_reports_silence_as_unmeasurable() {
        let mut m = LoudnessMeter::new(2, 48_000).unwrap();
        sine(&mut m, 0.0, 3.0, 2);
        assert!(m.finish_source().is_none());
        let m = LoudnessMeter::new(2, 48_000).unwrap();
        assert!(m.finish_output().is_none());
        assert!(LoudnessMeter::new(0, 48_000).is_none());
        assert!(LoudnessMeter::new(8, 48_000).is_none());
    }

    #[test]
    fn meter_ignores_silence_at_the_edges() {
        let mut m = LoudnessMeter::new(2, 48_000).unwrap();
        sine(&mut m, 0.0, 4.0, 2);
        sine(&mut m, 0.1, 2.0, 2);
        sine(&mut m, 0.0, 1.5, 2);
        sine(&mut m, 0.1, 2.0, 2);
        sine(&mut m, 0.0, 5.0, 2);
        let s = m.finish_source().unwrap();
        assert!(close(s.longest_silence_s, 1.5, 0.01), "{s:?}");
        assert!(source_anomalies(Some(&s)).is_empty(), "{s:?}");
    }

    #[test]
    fn meter_detects_clipping_and_long_silence() {
        let mut m = LoudnessMeter::new(2, 48_000).unwrap();
        // Sinus écrêté : amplitude 2 ramenée à ±1 → longues suites à pleine échelle.
        let rate = 48_000.0;
        for i in 0..(10.0 * rate) as usize {
            let x = (2.0 * (2.0 * std::f64::consts::PI * 997.0 * i as f64 / rate).sin())
                .clamp(-1.0, 1.0) as f32;
            m.push_frame(&[x, x]);
        }
        sine(&mut m, 0.0, 4.0, 2);
        sine(&mut m, 0.1, 1.0, 2);
        let s = m.finish_source().unwrap();
        assert!(s.is_clipped(), "{s:?}");
        assert!(close(s.longest_silence_s, 4.0, 0.01), "{s:?}");
        assert_eq!(
            codes(&source_anomalies(Some(&s))),
            [AnomalyCode::Clipping, AnomalyCode::LongSilence]
        );
    }
}
