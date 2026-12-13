//! Répartition déterministe des photos en **trames entières**. Plan §6.1, E2, E4.
//!
//! Invariants (testés par propriétés, critère A-07) :
//! - `n_frames = ⌈total_audio_frames × fps / sample_rate⌉` (arithmétique entière, sans flottant) ;
//! - **aucune photo n'est jamais retirée en silence** (E4) : si la musique audible ne laisse pas
//!   [`MIN_SECONDS_PER_PHOTO`] par photo, [`plan`] renvoie [`TimelineError::MusicTooShort`] ;
//! - le premier créneau commence à la trame 0, le dernier finit exactement à `n_frames` ;
//! - deux créneaux consécutifs se chevauchent d'exactement `fade` trames (fondu enchaîné) ;
//! - toute trame `0..n_frames` est couverte ; chaque créneau dure au moins `min_s`
//!   (chevauchement compris) ;
//! - toutes les photos sont gardées, dans leur ordre.
//!
//! ## Durée minimale par photo
//!
//! [`MIN_SECONDS_PER_PHOTO`] = 4,0 s de musique audible par photo (décision utilisateur).
//! Formule, identique pour la faisabilité et le message : avec `min_len = round(min_s × fps)`
//! trames, `plan` exige `n_frames ≥ n_photos × min_len` (chevauchement des fondus **non** compté) ;
//! sinon, `remove = n_photos − ⌊n_frames / min_len⌋` et `min_audio_s = ⌈n_photos × min_len / fps⌉`.
//! Exemple : 180 photos avec 7:00 de musique : 105 tiennent, retirer 75 photos, ou choisir une
//! musique d'au moins 12:00. Chaque créneau (fondus compris) dure donc au moins 4,0 s.

use serde::Serialize;

/// Durée minimale de musique audible par photo, en secondes (E4, prototype validé).
pub const MIN_SECONDS_PER_PHOTO: f64 = 4.0;

/// Paramètres en secondes, convertis en trames par [`plan`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TimelineParams {
    pub fps: u32,
    /// Durée du fondu enchaîné (0,8 s).
    pub crossfade_s: f64,
    /// Durée minimale de musique par photo, chevauchement exclu ([`MIN_SECONDS_PER_PHOTO`]).
    pub min_s: f64,
    /// Durée visée au-delà de laquelle on avertit « peu de photos » (6 s).
    pub target_max_s: f64,
    /// Durée maximale souhaitée (12 s) ; peut être dépassée (avertissement, pas de répétition).
    pub max_s: f64,
}

impl Default for TimelineParams {
    fn default() -> Self {
        Self {
            fps: crate::FPS,
            crossfade_s: 0.8,
            min_s: MIN_SECONDS_PER_PHOTO,
            target_max_s: 6.0,
            max_s: 12.0,
        }
    }
}

/// Créneau d'une photo : trames `[start, start + len)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Slot {
    /// Indice dans la liste de photos fournie à [`plan`] (égal à l'indice du créneau).
    pub photo_index: usize,
    pub start: u64,
    pub len: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TimelineWarning {
    /// Peu de photos : chaque photo reste affichée ≈ `seconds_per_photo` s.
    FewPhotos { seconds_per_photo: f64 },
}

/// Chronologie impossible : jamais de photo retirée en silence (E4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TimelineError {
    /// La musique audible est trop courte pour `n_photos` photos à [`TimelineParams::min_s`].
    MusicTooShort {
        n_photos: usize,
        /// Nombre de photos à retirer pour que la musique suffise.
        remove: usize,
        /// Durée de musique audible minimale pour toutes les photos, en secondes (arrondie au
        /// supérieur).
        min_audio_s: u64,
    },
}

impl std::fmt::Display for TimelineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MusicTooShort {
                n_photos,
                remove,
                min_audio_s,
            } => f.write_str(&music_too_short_message(*n_photos, *remove, *min_audio_s)),
        }
    }
}

impl std::error::Error for TimelineError {}

/// Message français de [`TimelineError::MusicTooShort`] : « Musique trop courte pour 180 photos :
/// retirez 40 photos ou choisissez une musique d'au moins 9:00 ».
pub fn music_too_short_message(n_photos: usize, remove: usize, min_audio_s: u64) -> String {
    let plural = |n: usize| if n > 1 { "photos" } else { "photo" };
    format!(
        "Musique trop courte pour {n_photos} {} : retirez {remove} {} ou choisissez une musique d'au moins {}:{:02}",
        plural(n_photos),
        plural(remove),
        min_audio_s / 60,
        min_audio_s % 60
    )
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Timeline {
    pub fps: u32,
    pub n_frames: u64,
    /// Durée du fondu en trames (0 s'il n'y a qu'une photo).
    pub fade: u64,
    pub slots: Vec<Slot>,
    pub warnings: Vec<TimelineWarning>,
}

/// Contenu d'une trame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FrameContent {
    /// Une seule photo (indice de créneau).
    Single { slot: usize },
    /// Fondu : `alpha` ∈ ]0, 1[ est le poids du créneau `to`.
    Fade { from: usize, to: usize, alpha: f32 },
}

/// `⌈total_frames × fps / sample_rate⌉`, en entiers (u128 pour éviter tout débordement).
pub fn n_frames_for_audio(total_audio_frames: u64, sample_rate: u32, fps: u32) -> u64 {
    if sample_rate == 0 {
        return 0;
    }
    let num = total_audio_frames as u128 * fps as u128;
    let den = sample_rate as u128;
    num.div_ceil(den) as u64
}

/// Rend `round(seconds * fps)` en trames (u64).
fn round_frames(seconds: f64, fps: u32) -> u64 {
    (seconds * fps as f64).round().max(0.0) as u64
}

/// Plage (centrée) des `r` indices parmi `0..n` qui reçoivent une trame de reste supplémentaire.
/// Précondition : `r < n` (garanti par la construction du reste d'une division euclidienne par `n`).
fn central_extra_range(n: usize, r: usize) -> std::ops::Range<usize> {
    if r == 0 {
        return 0..0;
    }
    let start = (n - r) / 2;
    start..start + r
}

/// Avertissement « peu de photos » si la durée moyenne par photo dépasse `target_max_len` trames.
fn few_photos_warning(
    n_frames: u64,
    n_kept: usize,
    fps: u32,
    target_max_len: u64,
) -> Vec<TimelineWarning> {
    let n_kept = n_kept.max(1) as f64;
    let avg = n_frames as f64 / n_kept;
    if avg > target_max_len as f64 {
        vec![TimelineWarning::FewPhotos {
            seconds_per_photo: avg / fps.max(1) as f64,
        }]
    } else {
        Vec::new()
    }
}

/// Répartit `n_photos` photos (`≥ 1`) sur `n_frames` trames. **Toutes** les photos sont
/// gardées : si `n_frames < n_photos × min_s` (en trames), renvoie
/// [`TimelineError::MusicTooShort`] avec le nombre de photos à retirer et la durée de musique
/// nécessaire (E4).
pub fn plan(
    n_frames: u64,
    n_photos: usize,
    params: &TimelineParams,
) -> Result<Timeline, TimelineError> {
    let fps = params.fps.max(1);
    let n_photos = n_photos.max(1);

    let min_len = round_frames(params.min_s, fps).max(1);
    let target_max_len = round_frames(params.target_max_s, fps);

    let needed_frames = n_photos as u64 * min_len;
    if n_frames < needed_frames {
        let fits = (n_frames / min_len) as usize;
        return Err(TimelineError::MusicTooShort {
            n_photos,
            remove: n_photos - fits,
            min_audio_s: needed_frames.div_ceil(fps as u64),
        });
    }

    // Une seule photo : un créneau unique couvrant toute la vidéo, sans fondu.
    if n_photos == 1 {
        return Ok(Timeline {
            fps,
            n_frames,
            fade: 0,
            slots: vec![Slot {
                photo_index: 0,
                start: 0,
                len: n_frames,
            }],
            warnings: few_photos_warning(n_frames, 1, fps, target_max_len),
        });
    }

    // Le fondu reste strictement plus court que le minimum par photo (donc que tout créneau).
    let fade = round_frames(params.crossfade_s, fps).min(min_len - 1);

    let n = n_photos as u64;
    let budget = n_frames + (n - 1) * fade;
    let base = budget / n;
    let r = (budget - n * base) as usize; // reste, 0 <= r < n
    let extra_range = central_extra_range(n_photos, r);

    let mut slots = Vec::with_capacity(n_photos);
    let mut start: u64 = 0;
    for i in 0..n_photos {
        let len = base + u64::from(extra_range.contains(&i));
        slots.push(Slot {
            photo_index: i,
            start,
            len,
        });
        start += len - fade;
    }

    Ok(Timeline {
        fps,
        n_frames,
        fade,
        slots,
        warnings: few_photos_warning(n_frames, n_photos, fps, target_max_len),
    })
}

impl Timeline {
    /// Contenu de la trame `frame` (`frame < n_frames`). Pendant le chevauchement des créneaux
    /// `i` et `i+1`, à la position `k ∈ 0..fade`, `alpha = (k + 1) / (fade + 1)`.
    pub fn frame_at(&self, frame: u64) -> FrameContent {
        debug_assert!(frame < self.n_frames, "frame hors de [0, n_frames)");
        // Recherche dichotomique O(log N) : dernier créneau dont le début est <= frame.
        let j = self
            .slots
            .partition_point(|s| s.start <= frame)
            .saturating_sub(1);
        if j > 0 && self.fade > 0 {
            let overlap_start = self.slots[j].start;
            let k = frame - overlap_start;
            if k < self.fade {
                let alpha = (k + 1) as f32 / (self.fade + 1) as f32;
                return FrameContent::Fade {
                    from: j - 1,
                    to: j,
                    alpha,
                };
            }
        }
        FrameContent::Single { slot: j }
    }

    /// Nombre de trames de l'apparition de la première photo : `PHOTO_ENTRY_S`, sans jamais
    /// empiéter sur le premier fondu enchaîné.
    pub fn entry_frames(&self) -> u64 {
        let first_len = self.slots.first().map_or(0, |s| s.len);
        let room = if self.slots.len() > 1 {
            first_len.saturating_sub(self.fade)
        } else {
            first_len
        };
        round_frames(PHOTO_ENTRY_S, self.fps).min(room)
    }

    /// Opacité 0..=1 de la première photo à la trame `frame` du diaporama : croissance linéaire
    /// sur [`Self::entry_frames`] (la première trame est déjà partiellement visible), 1 ensuite.
    /// Le flou de transition suit `1 − opacité` (voir [`crate::compose::reveal_from_white`]).
    pub fn entry_opacity(&self, frame: u64) -> f32 {
        let n = self.entry_frames();
        if frame >= n {
            return 1.0;
        }
        (frame + 1) as f32 / (n + 1) as f32
    }

    /// Nombre de trames de la disparition de la dernière photo vers le blanc : `PHOTO_EXIT_S`,
    /// sans jamais empiéter sur le dernier fondu enchaîné.
    pub fn exit_frames(&self) -> u64 {
        let last_len = self.slots.last().map_or(0, |s| s.len);
        let room = if self.slots.len() > 1 {
            last_len.saturating_sub(self.fade)
        } else {
            last_len
        };
        round_frames(PHOTO_EXIT_S, self.fps).min(room)
    }

    /// Opacité 0..=1 de la dernière photo à la trame `frame` du diaporama : 1, puis décroissance
    /// linéaire sur les [`Self::exit_frames`] dernières trames (la dernière trame est encore
    /// partiellement visible) ; la clôture ([`OutroSpec`]) commence ensuite sur le fond.
    pub fn exit_opacity(&self, frame: u64) -> f32 {
        let n = self.exit_frames();
        let start = self.n_frames.saturating_sub(n);
        if frame < start || frame >= self.n_frames {
            return 1.0;
        }
        (self.n_frames - frame) as f32 / (n + 1) as f32
    }

    /// Opacité de révélation depuis le blanc à la trame `frame` : apparition de la première
    /// photo et disparition de la dernière (voir [`crate::compose::reveal_from_white`]).
    pub fn reveal_opacity(&self, frame: u64) -> f32 {
        self.entry_opacity(frame).min(self.exit_opacity(frame))
    }

    pub fn duration_s(&self) -> f64 {
        self.n_frames as f64 / self.fps as f64
    }
}

/// Apparition et disparition des pages (présentation, crédit musical), du flou vers la netteté
/// et retour, comprises dans leur durée ; même durée que le fondu enchaîné par défaut.
const CARD_FADE_S: f64 = 0.8;
/// Apparition de la première photo depuis le blanc qui suit l'ouverture, du flou vers la
/// netteté, prise sur le début de son créneau (la durée totale est inchangée).
const PHOTO_ENTRY_S: f64 = 1.0;
/// Disparition de la dernière photo vers le blanc, symétrique de l'apparition, prise sur la fin
/// de son créneau (la synchronisation avec la musique est inchangée).
const PHOTO_EXIT_S: f64 = 1.0;

/// Ouverture de la vidéo, avant les photos : blanc → page de présentation → blanc. Durées
/// entières en secondes (nombre de trames exact à cadence entière). Défaut : blanc 3 s, page
/// 5 s, blanc 2 s. La musique démarre exactement à la fin de l'ouverture ([`Self::total_s`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct IntroSpec {
    pub lead_blank_s: u32,
    pub card_s: u32,
    pub tail_blank_s: u32,
}

impl Default for IntroSpec {
    fn default() -> Self {
        Self {
            lead_blank_s: 3,
            card_s: 5,
            tail_blank_s: 2,
        }
    }
}

impl IntroSpec {
    /// Durée totale de l'ouverture, en secondes (10 s par défaut).
    pub const fn total_s(&self) -> u32 {
        self.lead_blank_s + self.card_s + self.tail_blank_s
    }

    /// Nombre de trames de l'ouverture ; les photos commencent à cette trame.
    pub fn frames(&self, fps: u32) -> u64 {
        self.total_s() as u64 * fps.max(1) as u64
    }

    /// Opacité 0..=1 de la page de présentation à la trame `frame` de l'ouverture : nulle
    /// pendant les écrans blancs, non nulle sur **toutes** les trames de la page (la première et
    /// la dernière sont déjà partiellement visibles), opaque hors des fondus de 0,8 s. Le flou
    /// de transition suit `1 − opacité` (voir [`crate::compose::reveal_from_white`]).
    pub fn card_opacity(&self, frame: u64, fps: u32) -> f32 {
        card_opacity(frame, fps, self.lead_blank_s, self.card_s)
    }
}

/// Clôture de la vidéo, après la disparition de la dernière photo : fond → page de fin →
/// fond (D-38). Pas de logo. Défaut : fond 2 s, page de fin 5 s, fond 2 s (9 s). Sans contenu
/// pour la page de fin (ni texte ni crédit musical confirmé) ou page désactivée,
/// [`OutroSpec::blank`] : un simple fond de 2 s. La musique est terminée : `apad` complète
/// l'audio par du silence jusqu'à la dernière trame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct OutroSpec {
    pub lead_blank_s: u32,
    /// Durée de la page de fin ; `0` : pas de page.
    pub page_s: u32,
    pub tail_blank_s: u32,
}

impl Default for OutroSpec {
    fn default() -> Self {
        Self {
            lead_blank_s: 2,
            page_s: 5,
            tail_blank_s: 2,
        }
    }
}

impl OutroSpec {
    /// Clôture réduite à un fond de 2 s (aucune page de fin).
    pub const fn blank() -> Self {
        Self {
            lead_blank_s: 2,
            page_s: 0,
            tail_blank_s: 0,
        }
    }

    /// Clôture par défaut avec page de fin si `has_page`, sinon [`Self::blank`].
    pub fn for_page(has_page: bool) -> Self {
        if has_page {
            Self::default()
        } else {
            Self::blank()
        }
    }

    /// Durée totale de la clôture, en secondes (9 s avec page de fin, 2 s sans).
    pub const fn total_s(&self) -> u32 {
        self.lead_blank_s + self.page_s + self.tail_blank_s
    }

    /// Nombre de trames de la clôture, ajoutées après les photos.
    pub fn frames(&self, fps: u32) -> u64 {
        self.total_s() as u64 * fps.max(1) as u64
    }

    /// Opacité 0..=1 de la page de fin à la trame `frame` de la clôture (`0` pendant les fonds
    /// seuls) : apparition et disparition en 0,8 s depuis le fond, du flou vers la netteté,
    /// comme la page titre.
    pub fn page_opacity(&self, frame: u64, fps: u32) -> f32 {
        card_opacity(frame, fps, self.lead_blank_s, self.page_s)
    }
}

/// Opacité 0..=1 d'une page affichée pendant `[start_s, start_s + len_s)` : non nulle sur
/// toutes ses trames, opaque hors des fondus de [`CARD_FADE_S`] en entrée et en sortie.
fn card_opacity(frame: u64, fps: u32, start_s: u32, len_s: u32) -> f32 {
    let fps = fps.max(1) as u64;
    let start = start_s as u64 * fps;
    let end = start + len_s as u64 * fps;
    if frame < start || frame >= end {
        return 0.0;
    }
    let fade = (CARD_FADE_S * fps as f64).round() as u64;
    let steps = (fade + 1) as f32;
    let fade_in = (frame - start + 1) as f32 / steps;
    let fade_out = (end - frame) as f32 / steps;
    fade_in.min(fade_out).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> TimelineParams {
        TimelineParams::default()
    }

    #[test]
    fn n_frames_for_audio_ceil() {
        // 7 108 214 échantillons à 44 100 Hz, 30 i/s -> 4836 trames (cas réel, voir tests/timeline.rs).
        assert_eq!(n_frames_for_audio(7_108_214, 44_100, 30), 4836);
        // Division exacte : pas d'arrondi vers le haut superflu.
        assert_eq!(n_frames_for_audio(44_100, 44_100, 30), 30);
        // Un seul échantillon de reste doit faire monter le compte d'une trame.
        assert_eq!(n_frames_for_audio(44_101, 44_100, 30), 31);
        assert_eq!(n_frames_for_audio(0, 44_100, 30), 0);
    }

    #[test]
    fn plan_single_photo_no_fade() {
        let tl = plan(200, 1, &params()).unwrap();
        assert_eq!(tl.fade, 0);
        assert_eq!(
            tl.slots,
            vec![Slot {
                photo_index: 0,
                start: 0,
                len: 200
            }]
        );
    }

    #[test]
    fn plan_three_photos_exact_math() {
        // fps=30 -> fade=round(0.8*30)=24, min_len=round(4.0*30)=120.
        let n_frames = 400;
        let tl = plan(n_frames, 3, &params()).unwrap();
        assert!(tl.warnings.is_empty());
        assert_eq!(tl.fade, 24);
        assert_eq!(tl.slots.len(), 3);
        assert_eq!(tl.slots[0].start, 0);
        let budget = n_frames + 2 * 24;
        let total_len: u64 = tl.slots.iter().map(|s| s.len).sum();
        assert_eq!(total_len, budget);
        let last = tl.slots.last().unwrap();
        assert_eq!(last.start + last.len, n_frames);
        for w in tl.slots.windows(2) {
            assert_eq!(w[0].start + w[0].len - w[1].start, tl.fade);
        }
        // Toutes les photos sont gardées, dans l'ordre.
        let indices: Vec<usize> = tl.slots.iter().map(|s| s.photo_index).collect();
        assert_eq!(indices, vec![0, 1, 2]);
    }

    #[test]
    fn plan_accepts_exactly_the_minimum_and_refuses_one_frame_less() {
        // 3 photos × 120 trames = 360 : juste assez ; 359 : refus.
        assert!(plan(360, 3, &params()).is_ok());
        assert!(matches!(
            plan(359, 3, &params()),
            Err(TimelineError::MusicTooShort { remove: 1, .. })
        ));
    }

    /// Exemple (E4, minimum 4 s) : 180 photos, 7:00 de musique -> retirer 75 photos, ou ≥ 12:00.
    #[test]
    fn music_too_short_reports_the_validated_prototype_example() {
        let n_frames = 7 * 60 * 30;
        let err = plan(n_frames, 180, &params()).unwrap_err();
        assert_eq!(
            err,
            TimelineError::MusicTooShort {
                n_photos: 180,
                remove: 75,
                min_audio_s: 720
            }
        );
        assert_eq!(
            err.to_string(),
            "Musique trop courte pour 180 photos : retirez 75 photos ou choisissez une musique d'au moins 12:00"
        );
        // Retirer 75 photos suffit bien : 105 photos tiennent dans 7:00 ; 106 non.
        assert!(plan(n_frames, 105, &params()).is_ok());
        assert!(plan(n_frames, 106, &params()).is_err());
        // Et 12:00 suffisent pour les 180 photos.
        assert!(plan(720 * 30, 180, &params()).is_ok());
    }

    #[test]
    fn music_too_short_message_formats_minutes_and_plurals() {
        assert_eq!(
            music_too_short_message(180, 75, 720),
            "Musique trop courte pour 180 photos : retirez 75 photos ou choisissez une musique d'au moins 12:00"
        );
        assert_eq!(
            music_too_short_message(2, 1, 6),
            "Musique trop courte pour 2 photos : retirez 1 photo ou choisissez une musique d'au moins 0:06"
        );
        assert_eq!(
            music_too_short_message(21, 3, 63),
            "Musique trop courte pour 21 photos : retirez 3 photos ou choisissez une musique d'au moins 1:03"
        );
    }

    #[test]
    fn plan_never_drops_photos_when_it_succeeds() {
        for n_photos in [1usize, 2, 5, 33, 200] {
            let n_frames = n_photos as u64 * 120 + 17;
            let tl = plan(n_frames, n_photos, &params()).unwrap();
            assert_eq!(tl.slots.len(), n_photos);
            assert!(
                tl.slots
                    .iter()
                    .enumerate()
                    .all(|(i, s)| s.photo_index == i && s.len >= 120)
            );
        }
    }

    #[test]
    fn frame_at_boundaries_small_case() {
        // 3 photos, fade=2, construites à la main pour vérifier frame_at précisément.
        // slots: [0,10) [8,20) [18,30) -> fade=2, n_frames=30.
        let tl = Timeline {
            fps: 30,
            n_frames: 30,
            fade: 2,
            slots: vec![
                Slot {
                    photo_index: 0,
                    start: 0,
                    len: 10,
                },
                Slot {
                    photo_index: 1,
                    start: 8,
                    len: 12,
                },
                Slot {
                    photo_index: 2,
                    start: 18,
                    len: 12,
                },
            ],
            warnings: vec![],
        };
        assert_eq!(tl.frame_at(0), FrameContent::Single { slot: 0 });
        assert_eq!(tl.frame_at(7), FrameContent::Single { slot: 0 });
        // Chevauchement [8,10) entre les créneaux 0 et 1.
        match tl.frame_at(8) {
            FrameContent::Fade {
                from: 0,
                to: 1,
                alpha,
            } => assert!((alpha - 1.0 / 3.0).abs() < 1e-6),
            other => panic!("attendu Fade, obtenu {other:?}"),
        }
        match tl.frame_at(9) {
            FrameContent::Fade {
                from: 0,
                to: 1,
                alpha,
            } => assert!((alpha - 2.0 / 3.0).abs() < 1e-6),
            other => panic!("attendu Fade, obtenu {other:?}"),
        }
        assert_eq!(tl.frame_at(10), FrameContent::Single { slot: 1 });
        assert_eq!(tl.frame_at(29), FrameContent::Single { slot: 2 });
    }

    #[test]
    fn intro_spec_defaults_and_frames() {
        let intro = IntroSpec::default();
        assert_eq!(
            (intro.lead_blank_s, intro.card_s, intro.tail_blank_s),
            (3, 5, 2)
        );
        assert_eq!(intro.total_s(), 10);
        assert_eq!(intro.frames(30), 300);
        let custom = IntroSpec {
            lead_blank_s: 1,
            card_s: 4,
            tail_blank_s: 1,
        };
        assert_eq!(custom.frames(30), 180);
    }

    /// Blanc 3 s → page 5 s → blanc 2 s, à la trame près.
    #[test]
    fn intro_card_opacity_window_is_exactly_3s_to_8s() {
        let intro = IntroSpec::default();
        let fps = crate::FPS;
        let f = fps as u64;
        for frame in 0..3 * f {
            assert_eq!(intro.card_opacity(frame, fps), 0.0, "trame {frame}");
        }
        for frame in 3 * f..8 * f {
            let op = intro.card_opacity(frame, fps);
            assert!(op > 0.0 && op <= 1.0, "trame {frame} : {op}");
        }
        for frame in 8 * f..intro.frames(fps) {
            assert_eq!(intro.card_opacity(frame, fps), 0.0, "trame {frame}");
        }
        // Pleinement visible entre les fondus.
        for frame in 4 * f..7 * f {
            assert_eq!(intro.card_opacity(frame, fps), 1.0, "trame {frame}");
        }
    }

    #[test]
    fn intro_card_window_follows_a_custom_spec() {
        let intro = IntroSpec {
            lead_blank_s: 1,
            card_s: 3,
            tail_blank_s: 1,
        };
        let f = 30u64;
        assert_eq!(intro.card_opacity(f - 1, 30), 0.0);
        assert!(intro.card_opacity(f, 30) > 0.0);
        assert!(intro.card_opacity(4 * f - 1, 30) > 0.0);
        assert_eq!(intro.card_opacity(4 * f, 30), 0.0);
    }

    /// Apparition de la première photo : 1 s depuis le blanc, croissante, jamais sur le premier
    /// fondu enchaîné ; la chronologie (créneaux, nombre de trames) est inchangée.
    #[test]
    fn entry_opacity_ramps_up_within_first_slot() {
        let fps = crate::FPS;
        let tl = plan(fps as u64 * 20, 4, &params()).unwrap();
        let n = tl.entry_frames();
        assert_eq!(n, fps as u64);
        assert!(n <= tl.slots[1].start);
        let mut previous = 0.0;
        for frame in 0..n {
            let op = tl.entry_opacity(frame);
            assert!(op > previous && op < 1.0, "trame {frame} : {op}");
            previous = op;
        }
        assert_eq!(tl.entry_opacity(n), 1.0);
        assert_eq!(tl.entry_opacity(tl.n_frames - 1), 1.0);
    }

    #[test]
    fn entry_never_overlaps_first_crossfade_on_short_slots() {
        // Créneaux plus courts que l'apparition : bornée au début du premier fondu.
        let short = TimelineParams {
            min_s: 0.3,
            ..params()
        };
        let tl = plan(40, 3, &short).unwrap();
        assert!(tl.entry_frames() <= tl.slots[1].start);
        let single = plan(10, 1, &short).unwrap();
        assert_eq!(single.entry_frames(), 10);
    }

    #[test]
    fn outro_spec_defaults_and_blank() {
        let outro = OutroSpec::default();
        assert_eq!(
            (outro.lead_blank_s, outro.page_s, outro.tail_blank_s),
            (2, 5, 2)
        );
        assert_eq!(outro.total_s(), 9);
        assert_eq!(outro.frames(30), 270);
        // Sans page de fin : un fond de 2 s, sans page.
        let blank = OutroSpec::for_page(false);
        assert_eq!(blank, OutroSpec::blank());
        assert_eq!(blank.total_s(), 2);
        assert_eq!(blank.frames(30), 60);
        assert!((0..blank.frames(30)).all(|f| blank.page_opacity(f, 30) == 0.0));
        assert_eq!(OutroSpec::for_page(true), outro);
    }

    /// Fond 2 s -> page de fin 5 s -> fond 2 s, à la trame près ; aucun logo.
    #[test]
    fn outro_page_window_is_exact() {
        let outro = OutroSpec::default();
        let fps = crate::FPS;
        let f = fps as u64;
        for frame in 0..outro.frames(fps) {
            let op = outro.page_opacity(frame, fps);
            if (2 * f..7 * f).contains(&frame) {
                assert!(op > 0.0 && op <= 1.0, "trame {frame} : {op}");
            } else {
                assert_eq!(op, 0.0, "trame {frame}");
            }
        }
        // Pleinement visible entre les fondus ; à peine visible aux bords (flou maximal).
        for frame in 3 * f..6 * f {
            assert_eq!(outro.page_opacity(frame, fps), 1.0);
        }
        for frame in [2 * f, 7 * f - 1] {
            assert!(outro.page_opacity(frame, fps) < 0.1);
        }
    }

    /// Durées de la clôture : 9 s avec la page de fin, 2 s sans ; la musique et les trames des
    /// photos (`n = ⌈échantillons × fps / fréquence⌉`) ne sont jamais entamées.
    #[test]
    fn outro_durations_leave_photo_frames_untouched() {
        let n = n_frames_for_audio(7_108_214, 44_100, 30);
        assert_eq!(n, 4836);
        let tl = plan(n, 20, &params()).unwrap();
        assert_eq!(tl.n_frames, n);
        let intro = IntroSpec::default();
        let with_page = intro.frames(30) + tl.n_frames + OutroSpec::for_page(true).frames(30);
        let without = intro.frames(30) + tl.n_frames + OutroSpec::for_page(false).frames(30);
        assert_eq!(with_page - without, 7 * 30);
        assert_eq!(without, 10 * 30 + n + 2 * 30);
    }

    /// Disparition de la dernière photo : 1 s avant la fin, décroissante, jamais nulle, sans
    /// toucher au dernier fondu enchaîné ; l'apparition de la première photo est inchangée.
    #[test]
    fn last_photo_exit_fades_towards_white() {
        let tl = plan(30 * 20, 4, &params()).unwrap();
        let n = tl.exit_frames();
        assert_eq!(n, 30);
        let last = tl.slots.last().unwrap();
        assert!(tl.n_frames - n >= last.start + tl.fade);
        assert_eq!(tl.exit_opacity(tl.n_frames - n - 1), 1.0);
        let ops: Vec<f32> = (tl.n_frames - n..tl.n_frames)
            .map(|f| tl.exit_opacity(f))
            .collect();
        assert!(ops.windows(2).all(|w| w[0] > w[1]));
        assert!(ops[0] < 1.0 && *ops.last().unwrap() > 0.0);
        assert_eq!(tl.reveal_opacity(0), tl.entry_opacity(0));
        assert_eq!(tl.reveal_opacity(tl.n_frames / 2), 1.0);
        // Une seule photo, plus courte que l'apparition et la disparition réunies.
        let short = TimelineParams {
            min_s: 0.3,
            ..params()
        };
        let one = plan(40, 1, &short).unwrap();
        assert!(one.exit_frames() <= one.n_frames);
        assert!((0..40).all(|f| one.reveal_opacity(f) > 0.0));
    }
}
