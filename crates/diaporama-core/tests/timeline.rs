//! Tests de propriétés et cas concrets pour `timeline.rs` (critères A-03, A-04, A-07, E4).

use diaporama_core::timeline::{self, FrameContent, Timeline, TimelineError, TimelineParams};
use proptest::prelude::*;

fn round_frames(seconds: f64, fps: u32) -> u64 {
    (seconds * fps as f64).round() as u64
}

fn n_frames_for(duration_s: f64, sample_rate: u32, fps: u32) -> u64 {
    let total_audio_frames = (duration_s * sample_rate as f64).round() as u64;
    timeline::n_frames_for_audio(total_audio_frames, sample_rate, fps)
}

/// Invariants structurels valables dans tous les cas (voir l'en-tête de `timeline.rs`).
fn check_structural_invariants(tl: &Timeline, n_photos: usize, n_frames: u64) {
    assert_eq!(tl.n_frames, n_frames);
    assert!(!tl.slots.is_empty());
    // Jamais de photo retirée : un créneau par photo (E4).
    assert_eq!(tl.slots.len(), n_photos);
    assert_eq!(tl.slots[0].start, 0);

    let last = tl.slots.last().unwrap();
    assert_eq!(last.start + last.len, n_frames);

    for s in &tl.slots {
        assert!(s.len >= 1, "créneau de longueur nulle : {s:?}");
    }

    for w in tl.slots.windows(2) {
        assert!(
            w[0].photo_index < w[1].photo_index,
            "ordre des photos non croissant"
        );
        assert_eq!(
            w[0].start + w[0].len - w[1].start,
            tl.fade,
            "chevauchement différent de `fade` entre {:?} et {:?}",
            w[0],
            w[1]
        );
    }

    for (i, s) in tl.slots.iter().enumerate() {
        assert_eq!(s.photo_index, i);
    }

    if tl.slots.len() == 1 {
        assert_eq!(tl.fade, 0, "une seule photo retenue implique fade = 0");
    }
}

fn frame_at_is_internally_consistent(tl: &Timeline, frame: u64) {
    match tl.frame_at(frame) {
        FrameContent::Single { slot } => assert!(slot < tl.slots.len()),
        FrameContent::Fade { from, to, alpha } => {
            assert_eq!(from + 1, to, "`from`/`to` non adjacents");
            assert!(to < tl.slots.len());
            assert!(alpha > 0.0 && alpha < 1.0, "alpha hors de ]0,1[ : {alpha}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, .. ProptestConfig::default() })]

    /// N de 1 à 2000, durées de 1 s à 20 min, 30 i/s (critère A-07) : soit toutes les photos
    /// sont gardées, soit l'erreur est typée et cohérente avec la faisabilité.
    #[test]
    fn plan_invariants(
        n_photos in 1usize..=2000,
        duration_s in 1.0f64..=1200.0,
        frame_pick in 0.0f64..1.0,
    ) {
        let fps = 30u32;
        let sample_rate = 44_100u32;
        let n_frames = n_frames_for(duration_s, sample_rate, fps);
        let params = TimelineParams { fps, ..TimelineParams::default() };
        let min_len_cfg = round_frames(params.min_s, fps);
        let feasible = n_frames >= n_photos as u64 * min_len_cfg;

        match timeline::plan(n_frames, n_photos, &params) {
            Ok(tl) => {
                prop_assert!(feasible);
                check_structural_invariants(&tl, n_photos, n_frames);
                prop_assert_eq!(tl.frame_at(0), FrameContent::Single { slot: 0 });
                prop_assert_eq!(
                    tl.frame_at(n_frames - 1),
                    FrameContent::Single { slot: tl.slots.len() - 1 }
                );

                let f = ((frame_pick * n_frames as f64) as u64).min(n_frames - 1);
                frame_at_is_internally_consistent(&tl, f);
                if f + 1 < n_frames
                    && let FrameContent::Fade { from: f0, to: t0, alpha: a0 } = tl.frame_at(f)
                    && let FrameContent::Fade { from: f1, to: t1, alpha: a1 } = tl.frame_at(f + 1)
                    && f0 == f1
                    && t0 == t1
                {
                    prop_assert!(a1 > a0);
                }

                // Minimum par photo respecté, fondu constant.
                if n_photos > 1 {
                    prop_assert_eq!(tl.fade, round_frames(params.crossfade_s, fps));
                }
                for s in &tl.slots {
                    prop_assert!(s.len >= min_len_cfg, "créneau {:?} < {}", s, min_len_cfg);
                }
            }
            Err(TimelineError::MusicTooShort { n_photos: n, remove, min_audio_s }) => {
                prop_assert!(!feasible);
                prop_assert_eq!(n, n_photos);
                prop_assert!(remove >= 1 && remove <= n_photos);
                // Message cohérent : retirer `remove` photos suffit (et une de moins ne suffit
                // pas) ; la durée annoncée suffit pour toutes les photos.
                let kept = n_photos - remove;
                prop_assert!(kept as u64 * min_len_cfg <= n_frames);
                prop_assert!((kept as u64 + 1) * min_len_cfg > n_frames);
                prop_assert!(min_audio_s * fps as u64 >= n_photos as u64 * min_len_cfg);
                prop_assert!(min_audio_s.saturating_sub(1) * (fps as u64) < n_photos as u64 * min_len_cfg);
            }
        }
    }
}

/// Exemple du plan (E4, minimum 4 s) : 180 photos et 7:00 de musique -> message exact.
#[test]
fn music_too_short_message_for_180_photos_and_7_minutes() {
    let n_frames = timeline::n_frames_for_audio(7 * 60 * 44_100, 44_100, 30);
    let err = timeline::plan(n_frames, 180, &TimelineParams::default()).unwrap_err();
    assert_eq!(
        err.to_string(),
        "Musique trop courte pour 180 photos : retirez 75 photos ou choisissez une musique d'au moins 12:00"
    );
}

/// Cas concret du dépôt : audio de 161,184 s (7 108 214 échantillons à 44 100 Hz), 33 photos,
/// 30 i/s. Vérifie le calcul de `n_frames` et une répartition réaliste (~5,6-5,7 s/photo).
#[test]
fn real_world_161s_33_photos_30fps() {
    let total_audio_frames = 7_108_214u64;
    let sample_rate = 44_100u32;
    let fps = 30u32;

    let duration_s = total_audio_frames as f64 / sample_rate as f64;
    assert!((duration_s - 161.184).abs() < 0.001);

    let n_frames = timeline::n_frames_for_audio(total_audio_frames, sample_rate, fps);
    assert_eq!(n_frames, 4836);

    let params = TimelineParams {
        fps,
        ..TimelineParams::default()
    };
    let tl = timeline::plan(n_frames, 33, &params).unwrap();

    assert!(
        tl.warnings.is_empty(),
        "avertissements inattendus : {:?}",
        tl.warnings
    );
    assert_eq!(tl.slots.len(), 33);
    assert_eq!(tl.fade, 24); // round(0.8 s * 30)
    assert_eq!(tl.slots[0].start, 0);

    let last = tl.slots.last().unwrap();
    assert_eq!(last.start + last.len, n_frames);
    assert_eq!(tl.frame_at(0), FrameContent::Single { slot: 0 });
    assert_eq!(tl.frame_at(n_frames - 1), FrameContent::Single { slot: 32 });

    for s in &tl.slots {
        let secs = s.len as f64 / fps as f64;
        assert!(
            (5.0..6.0).contains(&secs),
            "durée de créneau inattendue : {secs} s ({s:?})"
        );
    }

    // Durée vidéo >= durée audio, et écart < 1 trame (critère A-02).
    let video_duration_s = n_frames as f64 / fps as f64;
    assert!(video_duration_s >= duration_s);
    assert!(video_duration_s - duration_s < 1.0 / fps as f64);
}
