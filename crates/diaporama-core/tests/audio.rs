//! Tests d'intégration de `audio.rs` sur le corpus synthétique `tests/fixtures/audio/`
//! (généré par `tools/gen-audio-fixtures.sh`, voir `durations.json` pour les durées de
//! référence « connues par construction »).
//!
//! **Note sur les fichiers sans en-tête Xing/LAME** (`xing: false` dans `durations.json`) :
//! l'encodeur MP3 introduit systématiquement un délai (filtrage/MDCT) et un remplissage de fin
//! (complément de la dernière trame de 1152 échantillons). Avec un en-tête Xing/LAME, ce module
//! retire exactement ce délai/remplissage (valeurs lues dans l'en-tête, jamais devinées — voir
//! la note en tête de `audio.rs`). Sans en-tête, ces valeurs sont inconnues et ne sont **pas**
//! estimées (contrairement au démultiplexeur MP3 de symphonia lui-même, dont l'estimation par
//! débit s'est avérée activement fausse en VBR pendant le développement de ce module — voir le
//! commentaire détaillé dans `audio.rs`) : la durée décodée est alors simplement *un peu plus
//! longue* que la durée de construction, de l'ordre du délai et du remplissage réels d'un
//! encodeur LAME (quelques dizaines de millisecondes), jamais plus courte. Le critère strict
//! ±1 ms (plan §7.2 A-01/A-02) ne s'applique donc qu'aux fichiers **avec** en-tête Xing/LAME ;
//! les fichiers sans en-tête sont vérifiés avec une marge documentée ci-dessous.
use std::path::{Path, PathBuf};

use diaporama_core::audio::{self, AudioError};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct FixtureInfo {
    sample_rate: u32,
    channels: u16,
    duration_s: f64,
    samples: u64,
    xing: bool,
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio")
}

fn load_durations() -> std::collections::BTreeMap<String, FixtureInfo> {
    let path = fixtures_dir().join("durations.json");
    let content = std::fs::read_to_string(&path).unwrap_or_else(|err| {
        panic!("lecture de {path:?} : {err} (as-tu lancé tools/gen-audio-fixtures.sh ?)")
    });
    serde_json::from_str(&content).expect("durations.json invalide")
}

/// Écart maximal toléré (en échantillons) pour un fichier **sans** en-tête Xing/LAME : délai
/// d'encodeur LAME (576 échantillons typiques) + remplissage d'une trame (jusqu'à 1152
/// échantillons), avec une marge confortable.
const NO_XING_TOLERANCE_SAMPLES: i64 = 3000;

#[test]
fn durations_match_reference_within_tolerance() {
    let durations = load_durations();
    assert!(!durations.is_empty(), "le corpus de fixtures est vide");

    for (name, info) in &durations {
        let path = fixtures_dir().join(name);
        let analysis = audio::analyze(&path, 50).unwrap_or_else(|err| panic!("{name} : {err}"));

        assert_eq!(analysis.sample_rate, info.sample_rate, "{name} : fréquence");
        assert_eq!(analysis.channels, info.channels, "{name} : canaux");

        let diff_samples = analysis.total_frames as i64 - info.samples as i64;

        if info.xing {
            // Critère strict du plan (§7.2 A-01/A-02) : ±1 ms, soit un peu moins d'un
            // échantillon par milliseconde selon la fréquence.
            let tolerance_samples = (0.001 * info.sample_rate as f64).ceil() as i64 + 1;
            assert!(
                diff_samples.abs() <= tolerance_samples,
                "{name} : {} échantillons décodés contre {} attendus (écart {} > {} échantillons, \
                 avec en-tête Xing/LAME la trame devrait être retirée exactement)",
                analysis.total_frames,
                info.samples,
                diff_samples,
                tolerance_samples
            );
        } else {
            // Sans en-tête : écart documenté (voir commentaire de module), jamais énorme —
            // sinon ce serait un vrai bug de décodage, pas juste le délai d'encodeur.
            assert!(
                diff_samples.abs() <= NO_XING_TOLERANCE_SAMPLES,
                "{name} (sans Xing) : écart de {diff_samples} échantillons, hors de la marge \
                 documentée de ±{NO_XING_TOLERANCE_SAMPLES} (délai/remplissage LAME)"
            );
            assert!(
                diff_samples >= 0,
                "{name} (sans Xing) : la durée décodée ({}) est plus courte que la durée de \
                 construction ({}) — inattendu, le délai d'encodeur ne devrait qu'allonger",
                analysis.total_frames,
                info.samples
            );
        }
    }
}

#[test]
fn waveform_has_requested_bucket_count_and_valid_range() {
    let durations = load_durations();
    let (name, _) = durations.iter().next().expect("corpus non vide");
    let path = fixtures_dir().join(name);

    let analysis = audio::analyze(&path, 37).unwrap();
    assert_eq!(analysis.waveform.len(), 37);
    for &peak in &analysis.waveform {
        assert!((0.0..=1.0).contains(&peak), "crête hors de 0..=1 : {peak}");
    }
    // Un ton pur à pleine amplitude doit produire au moins une crête nettement audible.
    assert!(analysis.waveform.iter().any(|&p| p > 0.1));
}

#[test]
fn waveform_bucket_count_of_one_is_allowed() {
    let durations = load_durations();
    let (name, _) = durations.iter().next().expect("corpus non vide");
    let path = fixtures_dir().join(name);
    let analysis = audio::analyze(&path, 1).unwrap();
    assert_eq!(analysis.waveform.len(), 1);
}

#[test]
fn fake_mp3_text_file_is_unsupported() {
    let path = fixtures_dir().join("faux.mp3");
    let err = audio::analyze(&path, 10).unwrap_err();
    assert!(
        matches!(err, AudioError::Unsupported(_)),
        "attendu Unsupported, obtenu {err:?}"
    );

    let err2 = audio::decode_mono_i16(&path, 11_025, 120.0).unwrap_err();
    assert!(matches!(err2, AudioError::Unsupported(_)));
}

/// MP3 tronqué (fichier valide coupé à 40 % des octets) : décodé jusqu'où c'est possible plutôt
/// que de faire échouer tout l'appel (choix documenté dans `audio.rs`). On doit obtenir une
/// durée strictement positive mais clairement plus courte que l'original (8 s).
#[test]
fn truncated_mp3_decodes_partial_prefix_without_panicking() {
    let path = fixtures_dir().join("tronque.mp3");
    let analysis = audio::analyze(&path, 10).unwrap_or_else(|err| panic!("tronque.mp3 : {err}"));

    assert!(analysis.duration_s > 0.0);
    assert!(
        analysis.duration_s < 8.0,
        "le fichier tronqué ne devrait pas atteindre sa durée d'origine"
    );
    assert_eq!(analysis.sample_rate, 44100);
}

#[test]
fn decode_mono_i16_matches_target_rate_and_truncates_to_max_seconds() {
    let durations = load_durations();
    let (name, info) = durations
        .iter()
        .find(|(_, info)| info.duration_s >= 5.0)
        .expect("une fixture d'au moins 5 s");
    let path = fixtures_dir().join(name);

    let target_rate = 11_025;
    let max_seconds = 2.0;
    let samples = audio::decode_mono_i16(&path, target_rate, max_seconds).unwrap();

    let expected_max = (target_rate as f64 * max_seconds).floor() as usize;
    assert!(
        samples.len() <= expected_max,
        "{} échantillons, attendu au plus {expected_max}",
        samples.len()
    );
    // Le fichier dure bien plus que max_seconds : on doit obtenir (presque) exactement la
    // fenêtre demandée, pas un prefixe tronqué prématurément.
    assert!(
        samples.len() >= expected_max.saturating_sub(1),
        "{} échantillons, attendu environ {expected_max} (fichier de {} s)",
        samples.len(),
        info.duration_s
    );
}

#[test]
fn decode_mono_i16_shorter_file_is_not_padded() {
    let durations = load_durations();
    let (name, info) = durations
        .iter()
        .min_by(|a, b| a.1.duration_s.partial_cmp(&b.1.duration_s).unwrap())
        .expect("corpus non vide");
    let path = fixtures_dir().join(name);

    // Fenêtre bien plus longue que le fichier : pas de remplissage par du silence.
    let samples = audio::decode_mono_i16(&path, 11_025, 60.0).unwrap();
    let max_possible = (11_025.0 * info.duration_s * 1.05) as usize + 50;
    assert!(
        samples.len() <= max_possible,
        "{} échantillons pour un fichier de {} s : semble complété artificiellement",
        samples.len(),
        info.duration_s
    );
    assert!(!samples.is_empty());
}

#[test]
fn missing_file_is_io_error_not_panic() {
    let err = audio::analyze(Path::new("/chemin/totalement/inexistant.mp3"), 10).unwrap_err();
    assert!(matches!(err, AudioError::Io(_)));
}

/// Comparaison avec `ffprobe` (ignoré par défaut : ffprobe n'est pas garanti présent en CI).
/// `ffprobe -show_entries format=duration` est une estimation (bitrate/CBR) qui ne retire pas le
/// délai/remplissage LAME ; elle ne sert ici qu'à vérifier qu'on reste dans le même ordre de
/// grandeur que l'outil de référence externe, pas comme critère de précision.
#[test]
#[ignore = "nécessite ffprobe installé ; comparaison grossière seulement"]
fn ffprobe_duration_is_in_the_same_ballpark() {
    let durations = load_durations();
    for (name, info) in durations.iter().filter(|(_, info)| info.xing) {
        let path = fixtures_dir().join(name);
        let output = std::process::Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "default=noprint_wrappers=1:nokey=1",
            ])
            .arg(&path)
            .output()
            .expect("ffprobe introuvable");
        let ffprobe_duration: f64 = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .unwrap();
        assert!(
            (ffprobe_duration - info.duration_s).abs() < 0.5,
            "{name} : ffprobe={ffprobe_duration} construction={}",
            info.duration_s
        );
    }
}
