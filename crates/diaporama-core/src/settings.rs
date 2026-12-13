//! Paramètres persistants : `<données>/CPAL Diaporama/settings.json`. Écriture atomique ; clés
//! inconnues conservées ; `schema_version` pour les migrations additives.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    /// Afficher le titre de chaque photo dans la marge, texte nu (jamais l'auteur).
    pub show_photo_titles: bool,
    /// Coin du titre de photo (`top_left` par défaut).
    pub photo_title_corner: crate::compose::PhotoTitleCorner,
    /// Afficher la carte « Musique : … » en fin de vidéo quand la musique est confirmée.
    pub show_music_credit: bool,
    /// Modèle du sous-titre : `{mois}` et `{annee}` remplacés à la date du jour.
    pub subtitle_template: String,
    /// Chemin d'ffmpeg (dossier ou exécutable) ; vide = détection automatique.
    pub ffmpeg_path: String,
    /// Clés inconnues (versions futures), conservées telles quelles.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            show_photo_titles: true,
            photo_title_corner: crate::compose::PhotoTitleCorner::default(),
            show_music_credit: true,
            subtitle_template: "{mois} {annee}".to_string(),
            ffmpeg_path: String::new(),
            extra: serde_json::Map::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("Dossier de configuration introuvable")]
    NoConfigDir,
    #[error("Erreur d'accès aux paramètres : {0}")]
    Io(#[from] std::io::Error),
    #[error("Paramètres illisibles : {0}")]
    Json(#[from] serde_json::Error),
}

pub fn settings_dir() -> Result<PathBuf, SettingsError> {
    crate::data_root().ok_or(SettingsError::NoConfigDir)
}

/// Charge `dir/settings.json` ; valeurs par défaut si absent. Un fichier corrompu est renommé
/// `settings.json.corrupt` et les valeurs par défaut sont renvoyées. Les anciennes clés (`fps`,
/// `show_photo_credits`, `show_photo_author`…) sont traitées comme inconnues (dans `extra`).
pub fn load(dir: &Path) -> Result<Settings, SettingsError> {
    let path = dir.join("settings.json");

    let content = match std::fs::read_to_string(&path) {
        Ok(content) => content,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(err) => return Err(SettingsError::Io(err)),
    };

    let settings: Settings = match serde_json::from_str(&content) {
        Ok(settings) => settings,
        Err(_) => {
            // Fichier corrompu (JSON invalide) : on l'écarte sans perdre l'information (il est
            // conservé à côté, renommé) et on repart sur les valeurs par défaut. Le
            // renommage est une tentative au mieux : s'il échoue (droits, etc.), on retourne
            // quand même les valeurs par défaut plutôt que de bloquer l'application.
            let corrupt_path = dir.join("settings.json.corrupt");
            let _ = std::fs::rename(&path, &corrupt_path);
            return Ok(Settings::default());
        }
    };

    Ok(settings)
}

/// Écriture atomique (fichier temporaire dans `dir` puis renommage).
pub fn save(dir: &Path, settings: &Settings) -> Result<(), SettingsError> {
    std::fs::create_dir_all(dir)?;

    let json = serde_json::to_vec_pretty(settings)?;

    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&json)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join("settings.json"))
        .map_err(|err| SettingsError::Io(err.error))?;

    Ok(())
}

/// Sous-titre par défaut : `template` avec `{mois}` (« octobre ») et `{annee}` (« 2026 »).
pub fn default_subtitle(template: &str, month: u32, year: i32) -> String {
    const MONTHS_FR: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    // `month` doit être 1..=12 ; une valeur hors bornes (ne devrait pas arriver, mais cette
    // fonction ne doit jamais paniquer) est ramenée à la borne la plus proche.
    let index = month.clamp(1, 12) as usize - 1;
    template
        .replace("{mois}", MONTHS_FR[index])
        .replace("{annee}", &year.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_missing_file_returns_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let settings = load(dir.path()).unwrap();
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings {
            ffmpeg_path: "/opt/ffmpeg/bin".to_string(),
            show_music_credit: false,
            ..Settings::default()
        };

        save(dir.path(), &settings).unwrap();
        let loaded = load(dir.path()).unwrap();
        assert_eq!(loaded, settings);
    }

    #[test]
    fn save_is_atomic_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &Settings::default()).unwrap();
        let entries: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(entries, vec![std::ffi::OsString::from("settings.json")]);
    }

    /// Un ancien fichier (cpal-video / avant E7-E8) se charge : ses clés obsolètes sont
    /// inconnues, donc conservées dans `extra`, et les valeurs par défaut s'appliquent.
    #[test]
    fn old_file_with_obsolete_keys_loads_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"schema_version":1,"show_photo_credits":false,"show_photo_author":true,"fps":24,"photo_title_corner":"top_left","show_music_credit":false}"#,
        )
        .unwrap();
        let settings = load(dir.path()).unwrap();
        assert!(settings.show_photo_titles);
        assert!(!settings.show_music_credit);
        assert!(settings.extra.contains_key("fps"));
        assert!(settings.extra.contains_key("show_photo_author"));
    }

    #[test]
    fn unknown_keys_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            r#"{"schema_version":1,"show_photo_titles":true,
               "show_music_credit":true,"fps":30,"subtitle_template":"x","ffmpeg_path":"",
               "future_key":"valeur future"}"#,
        )
        .unwrap();

        let settings = load(dir.path()).unwrap();
        assert_eq!(
            settings.extra.get("future_key").and_then(|v| v.as_str()),
            Some("valeur future")
        );

        // Réécrire ne doit pas perdre la clé inconnue.
        save(dir.path(), &settings).unwrap();
        let reloaded = load(dir.path()).unwrap();
        assert_eq!(
            reloaded.extra.get("future_key").and_then(|v| v.as_str()),
            Some("valeur future")
        );
    }

    #[test]
    fn corrupt_file_is_renamed_and_defaults_returned() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, b"{ceci n'est pas du json valide").unwrap();

        let settings = load(dir.path()).unwrap();
        assert_eq!(settings, Settings::default());
        assert!(dir.path().join("settings.json.corrupt").exists());
        assert!(!path.exists());
    }

    #[test]
    fn settings_dir_is_the_data_root() {
        let dir = settings_dir().unwrap();
        assert_eq!(dir.file_name().unwrap(), crate::DATA_DIR_NAME);
    }

    #[test]
    fn default_subtitle_replaces_placeholders() {
        assert_eq!(
            default_subtitle("Galerie — {mois} {annee}", 10, 2026),
            "Galerie — octobre 2026"
        );
    }

    #[test]
    fn default_subtitle_all_months_lowercase_french() {
        let expected = [
            "janvier",
            "février",
            "mars",
            "avril",
            "mai",
            "juin",
            "juillet",
            "août",
            "septembre",
            "octobre",
            "novembre",
            "décembre",
        ];
        for (i, name) in expected.iter().enumerate() {
            let month = (i + 1) as u32;
            assert_eq!(
                default_subtitle("{mois} {annee}", month, 2026),
                format!("{name} 2026")
            );
        }
    }

    #[test]
    fn default_subtitle_out_of_range_month_does_not_panic() {
        let _ = default_subtitle("{mois}", 0, 2026);
        let _ = default_subtitle("{mois}", 13, 2026);
    }

    #[test]
    fn photo_title_corner_defaults_and_roundtrips() {
        use crate::compose::PhotoTitleCorner as C;
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()).unwrap().photo_title_corner, C::TopLeft);
        let settings = Settings {
            photo_title_corner: C::BottomRight,
            ..Settings::default()
        };
        save(dir.path(), &settings).unwrap();
        let text = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        assert!(text.contains("\"photo_title_corner\": \"bottom_right\""));
        let reloaded = load(dir.path()).unwrap();
        assert_eq!(reloaded.photo_title_corner, C::BottomRight);
        assert!(!reloaded.extra.contains_key("photo_title_corner"));
    }
}
