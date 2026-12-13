//! Paramètre d'export Lightroom Classic (plan §4.3, V-13) : fichier embarqué, état (absent,
//! installé, plus ancien), installation atomique dans le dossier des paramètres de l'utilisateur
//! de Lightroom (sur clic du membre), et enregistrement du fichier pour l'import manuel.
//!
//! L'état se compare au **contenu** du fichier installé (fins de ligne et espaces de fin de
//! ligne ignorés) : le fichier embarqué n'a pas de balise de version, pour ne rien ajouter aux
//! clés validées.

use std::path::{Path, PathBuf};

use serde::Serialize;

/// Fichier embarqué (copie de `lightroom/CPAL Diaporama.lrtemplate`).
pub const TEMPLATE: &str = include_str!("../../../lightroom/CPAL Diaporama.lrtemplate");
/// Version du paramètre embarqué, affichée dans l'interface.
pub const PRESET_VERSION: &str = "1.0";
pub const FILE_NAME: &str = "CPAL Diaporama.lrtemplate";

/// Message affiché après l'installation (plan §4.3).
pub const RESTART_MESSAGE: &str = "Redémarrez Lightroom Classic pour voir « CPAL Diaporama » dans Fichier › Exporter avec les paramètres prédéfinis.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PresetStatus {
    /// `absent`, `installed`, `update` ou `unsupported` (installation automatique impossible).
    pub state: &'static str,
    pub installed_version: Option<String>,
    pub available_version: String,
}

/// Dossier des paramètres d'export de l'utilisateur dans Lightroom Classic. `data_dir` est
/// `dirs::data_dir()` : `~/Library/Application Support` (macOS) ou `%APPDATA%` (Windows).
/// Linux : `None` (Lightroom Classic n'existe pas), repli manuel seulement.
pub fn user_presets_dir(os: &str, data_dir: Option<&Path>) -> Option<PathBuf> {
    if os != "macos" && os != "windows" {
        return None;
    }
    Some(
        data_dir?
            .join("Adobe")
            .join("Lightroom")
            .join("Export Presets")
            .join("User Presets"),
    )
}

/// Dossier des paramètres de l'utilisateur sur ce système.
pub fn current_presets_dir() -> Option<PathBuf> {
    user_presets_dir(crate::os_name(), dirs::data_dir().as_deref())
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_string()
}

/// Vrai si `installed` est le même paramètre que celui embarqué.
pub fn same_content(installed: &str, embedded: &str) -> bool {
    normalize(installed) == normalize(embedded)
}

pub fn status(dir: Option<&Path>) -> PresetStatus {
    let available = PRESET_VERSION.to_string();
    let Some(dir) = dir else {
        return PresetStatus {
            state: "unsupported",
            installed_version: None,
            available_version: available,
        };
    };
    match std::fs::read(dir.join(FILE_NAME)) {
        Err(_) => PresetStatus {
            state: "absent",
            installed_version: None,
            available_version: available,
        },
        Ok(bytes) if same_content(&String::from_utf8_lossy(&bytes), TEMPLATE) => PresetStatus {
            state: "installed",
            installed_version: Some(PRESET_VERSION.to_string()),
            available_version: available,
        },
        Ok(_) => PresetStatus {
            state: "update",
            installed_version: Some("précédente".to_string()),
            available_version: available,
        },
    }
}

/// Nom exact de l'ancien fichier temporaire fixe de la v1.0 (F-2).
const LEGACY_TMP_NAME: &str = "CPAL Diaporama.lrtemplate.tmp";

/// Écriture atomique : fichier temporaire à nom unique créé à côté (`NamedTempFile`, jamais en
/// suivant un lien symbolique), puis renommage sur la destination.
fn write_atomic(dest: &Path) -> std::io::Result<()> {
    let parent = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let mut tmp = tempfile::Builder::new()
        .prefix("CPAL Diaporama.")
        .suffix(".tmp")
        .tempfile_in(parent)?;
    std::io::Write::write_all(&mut tmp, TEMPLATE.as_bytes())?;
    tmp.as_file().sync_all()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        tmp.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o644))?;
    }
    tmp.persist(dest).map_err(|e| e.error)?;
    Ok(())
}

/// Au lancement : supprime l'éventuel `CPAL Diaporama.lrtemplate.tmp` orphelin de la v1.0 (ce
/// nom exact seulement, fichier ordinaire seulement). Ne crée rien.
pub fn cleanup_orphan_tmp(dir: Option<&Path>) {
    let Some(dir) = dir else { return };
    let path = dir.join(LEGACY_TMP_NAME);
    if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file()) {
        match std::fs::remove_file(&path) {
            Ok(()) => tracing::info!("fichier temporaire orphelin du paramètre supprimé"),
            Err(e) => tracing::warn!("fichier temporaire orphelin non supprimé : {e}"),
        }
    }
}

/// Copie horodatée du fichier installé dans `backup_dir` (F-1), jamais dans `User Presets`.
fn backup_installed(installed: &Path, backup_dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(backup_dir)?;
    let stamp: String = diaporama_core::project::now_rfc3339()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    for n in 0.. {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!("-{n}")
        };
        let dest = backup_dir.join(format!("CPAL Diaporama-{stamp}{suffix}.lrtemplate"));
        if !dest.exists() {
            std::fs::copy(installed, &dest)?;
            return Ok(dest);
        }
    }
    unreachable!()
}

/// Copie le paramètre dans le dossier de Lightroom Classic. Le dossier `Adobe/Lightroom` doit
/// exister (Lightroom a été lancé au moins une fois) ; `Export Presets/User Presets` est créé
/// au besoin. Si un fichier installé diffère du paramètre embarqué (version personnalisée du
/// membre), il est d'abord copié dans `backup_dir` (hors de `User Presets`) ; sans sauvegarde
/// possible, rien n'est remplacé.
pub fn install(dir: Option<&Path>, backup_dir: Option<&Path>) -> Result<PresetStatus, String> {
    let Some(dir) = dir else {
        return Err("L'installation automatique n'est pas disponible sur ce système. Utilisez « Enregistrer le fichier du paramètre… ».".into());
    };
    let lightroom_root = dir.ancestors().nth(2);
    if !lightroom_root.is_some_and(Path::is_dir) {
        return Err("Lightroom Classic n'a pas été trouvé sur cet ordinateur. Lancez-le une première fois, ou utilisez « Enregistrer le fichier du paramètre… » pour l'importer vous-même.".into());
    }
    let target = dir.join(FILE_NAME);
    if let Ok(bytes) = std::fs::read(&target)
        && !same_content(&String::from_utf8_lossy(&bytes), TEMPLATE)
    {
        let backup_dir = backup_dir.filter(|b| !b.starts_with(dir)).ok_or(
            "Votre version du paramètre ne peut pas être sauvegardée : rien n'a été remplacé.",
        )?;
        let saved = backup_installed(&target, backup_dir).map_err(|e| {
            tracing::error!("sauvegarde du paramètre : {e}");
            format!("Votre version du paramètre n'a pas pu être sauvegardée ({e}) : rien n'a été remplacé.")
        })?;
        tracing::info!(
            "ancienne version du paramètre sauvegardée dans le dossier de l'application"
        );
        tracing::debug!("sauvegarde : {}", saved.display());
    }
    std::fs::create_dir_all(dir)
        .and_then(|()| write_atomic(&target))
        .map_err(|e| {
            tracing::error!("installation du paramètre : {e}");
            format!("Le paramètre n'a pas pu être installé : {e}. Utilisez « Enregistrer le fichier du paramètre… » à la place.")
        })?;
    tracing::info!("paramètre d'export installé");
    Ok(status(Some(dir)))
}

/// Enregistre le fichier du paramètre à l'endroit choisi par le membre (import manuel).
pub fn save_to(dest: &Path) -> Result<(), String> {
    let is_template = dest
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("lrtemplate"));
    if !is_template || dest.file_name().is_none() {
        return Err("Le fichier doit se terminer par .lrtemplate.".into());
    }
    if !dest
        .parent()
        .is_some_and(|p| p.as_os_str().is_empty() || p.is_dir())
    {
        return Err("Le dossier choisi n'existe pas.".into());
    }
    write_atomic(dest).map_err(|e| format!("Le fichier n'a pas pu être enregistré : {e}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_template_is_the_validated_preset() {
        assert!(TEMPLATE.contains("internalName = \"CPAL Diaporama\""));
    }

    #[test]
    fn presets_dir_per_os() {
        let base = Path::new("/data");
        assert_eq!(
            user_presets_dir("macos", Some(base)).unwrap(),
            Path::new("/data/Adobe/Lightroom/Export Presets/User Presets")
        );
        assert!(user_presets_dir("windows", Some(base)).is_some());
        assert!(user_presets_dir("linux", Some(base)).is_none());
        assert!(user_presets_dir("macos", None).is_none());
    }

    #[test]
    fn comparison_ignores_line_endings() {
        assert!(same_content("a\r\nb  \r\n", "a\nb\n"));
        assert!(!same_content("a\nc", "a\nb"));
    }

    #[test]
    fn status_install_and_update_cycle() {
        let root = tempfile::tempdir().unwrap();
        let dir = user_presets_dir("windows", Some(root.path())).unwrap();
        let backup = root.path().join("data").join("preset-backup");
        assert_eq!(status(Some(&dir)).state, "absent");
        assert_eq!(status(None).state, "unsupported");

        // Lightroom jamais lancé : pas d'installation.
        assert!(
            install(Some(&dir), Some(&backup))
                .unwrap_err()
                .contains("Lightroom Classic")
        );

        std::fs::create_dir_all(root.path().join("Adobe").join("Lightroom")).unwrap();
        let installed = install(Some(&dir), Some(&backup)).unwrap();
        assert_eq!(installed.state, "installed");
        assert_eq!(installed.installed_version.as_deref(), Some(PRESET_VERSION));
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "aucun fichier temporaire"
        );

        std::fs::write(dir.join(FILE_NAME), "s = { ancienne = true }").unwrap();
        assert_eq!(status(Some(&dir)).state, "update");
        assert_eq!(
            install(Some(&dir), Some(&backup)).unwrap().state,
            "installed"
        );
    }

    #[test]
    fn save_checks_destination() {
        let dir = tempfile::tempdir().unwrap();
        assert!(save_to(&dir.path().join("x.txt")).is_err());
        assert!(save_to(&dir.path().join("absent").join("x.lrtemplate")).is_err());
        let dest = dir.path().join("x.lrtemplate");
        save_to(&dest).unwrap();
        assert_eq!(std::fs::read_to_string(dest).unwrap(), TEMPLATE);
    }

    /// Audit, test 7 : aucune modification future ne doit réimporter de fichiers dans le
    /// catalogue ni remplacer un fichier en silence.
    #[test]
    fn template_never_reimports_and_always_asks() {
        for needle in [
            "reimportExportedPhoto = false",
            "collisionHandling = \"ask\"",
            "export_destinationType = \"chooseLater\"",
        ] {
            assert!(TEMPLATE.contains(needle), "{needle}");
        }
    }

    /// Liste récursive (chemin relatif, taille, contenu) d'un dossier : « instantané ».
    fn snapshot(root: &Path) -> Vec<(String, Option<Vec<u8>>)> {
        fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, Option<Vec<u8>>)>) {
            let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let rel = e
                    .path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if e.path().is_dir() {
                    out.push((rel, None));
                    walk(&e.path(), root, out);
                } else {
                    out.push((rel, Some(std::fs::read(e.path()).unwrap())));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out
    }

    /// Audit, test 6 : sauvegarde hors `User Presets`, aucune écriture si Lightroom est absent,
    /// aucun fichier écrit ailleurs que `User Presets/CPAL Diaporama.lrtemplate` et la sauvegarde.
    #[test]
    fn customized_preset_is_backed_up_outside_user_presets() {
        let root = tempfile::tempdir().unwrap();
        let data_dir = root.path().join("AppData");
        let app_data = root.path().join("cpal");
        let backup = app_data.join("preset-backup");
        let dir = user_presets_dir("windows", Some(&data_dir)).unwrap();

        // Lightroom absent : aucune écriture, nulle part.
        std::fs::create_dir_all(&data_dir).unwrap();
        let before = snapshot(root.path());
        assert!(install(Some(&dir), Some(&backup)).is_err());
        assert_eq!(snapshot(root.path()), before);

        // Version personnalisée : sauvegardée avant remplacement.
        std::fs::create_dir_all(&dir).unwrap();
        let sibling = dir.join("Autre paramètre.lrtemplate");
        std::fs::write(&sibling, "autre").unwrap();
        std::fs::write(dir.join(FILE_NAME), "s = { perso = true }").unwrap();
        let catalog_side = data_dir
            .join("Adobe")
            .join("Lightroom")
            .join("Catalog.lrcat");
        std::fs::write(&catalog_side, "sqlite").unwrap();
        let outside = snapshot(&data_dir.join("Adobe").join("Lightroom"));

        assert_eq!(
            install(Some(&dir), Some(&backup)).unwrap().state,
            "installed"
        );
        let saved: Vec<_> = std::fs::read_dir(&backup).unwrap().flatten().collect();
        assert_eq!(saved.len(), 1);
        assert_eq!(
            std::fs::read_to_string(saved[0].path()).unwrap(),
            "s = { perso = true }"
        );
        assert_eq!(std::fs::read_to_string(&sibling).unwrap(), "autre");
        // Dans l'arborescence d'Adobe, seul le fichier du paramètre a changé.
        let after = snapshot(&data_dir.join("Adobe").join("Lightroom"));
        let changed: Vec<_> = after.iter().filter(|e| !outside.contains(e)).collect();
        assert_eq!(changed.len(), 1, "{changed:?}");
        assert!(changed[0].0.ends_with(FILE_NAME));

        // Version identique : pas de nouvelle sauvegarde.
        install(Some(&dir), Some(&backup)).unwrap();
        assert_eq!(std::fs::read_dir(&backup).unwrap().count(), 1);

        // Sauvegarde impossible (dans User Presets) : rien n'est remplacé.
        std::fs::write(dir.join(FILE_NAME), "s = { perso = 2 }").unwrap();
        let err = install(Some(&dir), Some(&dir.join("sauvegarde"))).unwrap_err();
        assert!(err.contains("rien n'a été remplacé"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join(FILE_NAME)).unwrap(),
            "s = { perso = 2 }"
        );
    }

    #[test]
    fn legacy_orphan_tmp_is_removed_by_exact_name_only() {
        let dir = tempfile::tempdir().unwrap();
        let orphan = dir.path().join("CPAL Diaporama.lrtemplate.tmp");
        let other = dir.path().join("Autre.lrtemplate.tmp");
        std::fs::write(&orphan, "x").unwrap();
        std::fs::write(&other, "x").unwrap();
        cleanup_orphan_tmp(Some(dir.path()));
        assert!(!orphan.exists() && other.exists());
        cleanup_orphan_tmp(None);
    }

    #[test]
    fn install_unsupported_system_says_so() {
        assert!(install(None, None).unwrap_err().contains("pas disponible"));
    }
}
