//! Tests d'intégration de `settings.rs` (API publique seulement) : persistance atomique,
//! rétrocompatibilité des clés inconnues, fichier corrompu, anciennes clés tolérées.
use diaporama_core::settings::{self, Settings};

#[test]
fn defaults_when_file_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let settings = settings::load(dir.path()).unwrap();
    assert_eq!(settings, Settings::default());
}

#[test]
fn save_then_load_roundtrip_preserves_values() {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings {
        ffmpeg_path: "/opt/ffmpeg/bin".to_string(),
        show_music_credit: false,
        ..Settings::default()
    };

    settings::save(dir.path(), &settings).unwrap();
    let loaded = settings::load(dir.path()).unwrap();
    assert_eq!(loaded, settings);
}

#[test]
fn settings_json_file_is_created_in_the_given_directory() {
    let dir = tempfile::tempdir().unwrap();
    settings::save(dir.path(), &Settings::default()).unwrap();
    assert!(dir.path().join("settings.json").is_file());
}

#[test]
fn corrupt_json_is_quarantined_and_defaults_are_returned() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("settings.json"), b"{ pas du json valide").unwrap();

    let settings = settings::load(dir.path()).unwrap();
    assert_eq!(settings, Settings::default());
    assert!(dir.path().join("settings.json.corrupt").is_file());
}

/// Les anciens réglages (`fps`, `show_photo_credits`…) restent chargeables : clés inconnues.
#[test]
fn obsolete_keys_from_older_versions_are_tolerated() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("settings.json"),
        r#"{"fps": 15, "show_photo_credits": false, "show_photo_author": false}"#,
    )
    .unwrap();

    let settings = settings::load(dir.path()).unwrap();
    assert!(settings.show_photo_titles);
    assert!(settings.extra.contains_key("fps"));
}

#[test]
fn unknown_future_keys_survive_a_load_save_cycle() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("settings.json"),
        r#"{"fps": 30, "une_cle_du_futur": {"x": 1}}"#,
    )
    .unwrap();

    let settings = settings::load(dir.path()).unwrap();
    assert!(settings.extra.contains_key("une_cle_du_futur"));

    settings::save(dir.path(), &settings).unwrap();
    let reloaded = settings::load(dir.path()).unwrap();
    assert!(reloaded.extra.contains_key("une_cle_du_futur"));
}

#[test]
fn default_subtitle_uses_lowercase_french_month_names() {
    assert_eq!(
        settings::default_subtitle("{mois} {annee}", 3, 2026),
        "mars 2026"
    );
    assert_eq!(
        settings::default_subtitle("{mois} {annee}", 8, 2026),
        "août 2026"
    );
}

#[test]
fn settings_dir_is_the_data_root() {
    let dir = settings::settings_dir().unwrap();
    assert_eq!(dir.file_name().unwrap(), diaporama_core::DATA_DIR_NAME);
}
