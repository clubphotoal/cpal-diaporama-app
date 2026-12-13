//! Emplacements des fichiers de l'application et validation des chemins reçus de l'interface.
//!
//! - `data_root` (`<données>/CPAL Diaporama/`, plan §5.2) : `settings.json`, `projects/`, `logs/`.
//! - `cache` (dossier de cache de l'application selon Tauri, `$APPCACHE`) : vignettes, images
//!   d'aperçu, aperçus vidéo, copie de la musique pour la lecture. C'est le seul dossier que le
//!   protocole d'asset expose à l'interface (`tauri.conf.json`).

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    pub data_root: PathBuf,
    pub cache: PathBuf,
}

impl Paths {
    pub fn new(data_root: PathBuf, cache: PathBuf) -> Self {
        Self { data_root, cache }
    }

    pub fn projects_dir(&self) -> PathBuf {
        self.data_root.join("projects")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_root.join("logs")
    }

    /// Vignettes d'un projet : `<cache>/thumbs/<id>/`.
    pub fn thumbs_dir(&self, project_id: &str) -> PathBuf {
        self.cache.join("thumbs").join(project_id)
    }

    /// Images d'aperçu (page titre, photo composée) : `<cache>/stage/<id>/`.
    pub fn stage_dir(&self, project_id: &str) -> PathBuf {
        self.cache.join("stage").join(project_id)
    }

    /// Aperçus vidéo : `<cache>/previews/`.
    pub fn previews_dir(&self) -> PathBuf {
        self.cache.join("previews")
    }

    /// Copie de la musique pour la lecture dans l'interface : `<cache>/music/`.
    pub fn music_dir(&self) -> PathBuf {
        self.cache.join("music")
    }
}

/// Vrai si `name` est un simple nom de fichier : ni séparateur, ni `.` / `..`, ni octet nul.
pub fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', '\0'])
        && !name.contains(':')
}

/// Vrai si `path` est `base` ou se trouve dessous (chemins canoniques quand ils existent ;
/// à défaut, comparaison du plus proche ancêtre existant, pour un fichier pas encore créé).
pub fn is_within(path: &Path, base: &Path) -> bool {
    let Ok(base) = std::fs::canonicalize(base) else {
        return false;
    };
    let mut existing = path;
    let mut tail = PathBuf::new();
    loop {
        if let Ok(real) = std::fs::canonicalize(existing) {
            return real.join(&tail).starts_with(&base);
        }
        let (Some(parent), Some(name)) = (existing.parent(), existing.file_name()) else {
            return false;
        };
        tail = Path::new(name).join(&tail);
        existing = parent;
    }
}

/// Vérifie qu'on peut créer un fichier dans `dir` (fichier d'essai créé puis supprimé).
pub fn check_writable(dir: &Path) -> std::io::Result<()> {
    let probe = dir.join(format!(".cpal-diaporama-essai-{}", std::process::id()));
    std::fs::File::create(&probe)?;
    std::fs::remove_file(&probe)
}

/// Ajoute `.mp4` si l'extension manque ou est autre.
pub fn with_mp4_extension(path: &Path) -> PathBuf {
    match path.extension().and_then(|e| e.to_str()) {
        Some(e) if e.eq_ignore_ascii_case("mp4") => path.to_path_buf(),
        _ => {
            let mut name = path
                .file_name()
                .map(|n| n.to_os_string())
                .unwrap_or_default();
            name.push(".mp4");
            path.with_file_name(name)
        }
    }
}

/// Résultat d'un dépôt sur la fenêtre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropOutcome {
    /// Dossier à ouvrir.
    Folder(PathBuf),
    /// Dépôt refusé, avec le message à montrer.
    Refused(String),
}

/// Que faire des éléments déposés sur la fenêtre : un seul dossier, ou un seul fichier JPEG (son
/// dossier est alors ouvert) ; tout le reste est refusé clairement.
pub fn classify_drop(dropped: &[PathBuf]) -> Option<DropOutcome> {
    let [item] = dropped else {
        return (dropped.len() > 1).then(|| {
            DropOutcome::Refused(
                "Déposez un seul dossier à la fois : le dossier d'images exporté depuis Lightroom."
                    .into(),
            )
        });
    };
    if item.is_dir() {
        return Some(DropOutcome::Folder(item.clone()));
    }
    let is_jpeg = item
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg"));
    if is_jpeg && let Some(parent) = item.parent().filter(|p| p.is_dir()) {
        return Some(DropOutcome::Folder(parent.to_path_buf()));
    }
    Some(DropOutcome::Refused(
        "Ce n'est pas un dossier. Déposez le dossier d'images exporté depuis Lightroom.".into(),
    ))
}

/// macOS : l'application tourne depuis le DMG ou Téléchargements (App Translocation).
pub fn is_translocated(exe: &Path) -> bool {
    exe.to_string_lossy().contains("/AppTranslocation/")
}

/// Empreinte FNV-1a de textes, en hexadécimal (noms de fichiers du cache).
pub fn digest(parts: &[&str]) -> String {
    let mut bytes = Vec::new();
    for part in parts {
        bytes.extend_from_slice(part.as_bytes());
        bytes.push(0x1f);
    }
    format!("{:016x}", diaporama_core::project::fnv1a64(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_file_names() {
        assert!(is_plain_file_name("0001.jpg"));
        assert!(is_plain_file_name("Été 3.jpg"));
        for bad in [
            "", ".", "..", "a/b.jpg", "a\\b.jpg", "../x.jpg", "C:x.jpg", "a\0b",
        ] {
            assert!(!is_plain_file_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn within_handles_missing_files_and_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("cache");
        std::fs::create_dir_all(base.join("previews")).unwrap();
        assert!(is_within(&base.join("previews").join("a.mp4"), &base));
        assert!(is_within(&base, &base));
        assert!(!is_within(&dir.path().join("autre.mp4"), &base));
        assert!(!is_within(&base.join("..").join("autre.mp4"), &base));
        assert!(!is_within(&base.join("x"), &dir.path().join("absent")));
    }

    #[test]
    fn mp4_extension_is_enforced() {
        assert_eq!(with_mp4_extension(Path::new("/v/a")), Path::new("/v/a.mp4"));
        assert_eq!(
            with_mp4_extension(Path::new("/v/a.MP4")),
            Path::new("/v/a.MP4")
        );
        assert_eq!(
            with_mp4_extension(Path::new("/v/a.mov")),
            Path::new("/v/a.mov.mp4")
        );
    }

    #[test]
    fn translocation_is_detected() {
        assert!(is_translocated(Path::new(
            "/private/var/folders/x/AppTranslocation/ABC/d/CPAL Diaporama.app/Contents/MacOS/cpal"
        )));
        assert!(!is_translocated(Path::new(
            "/Applications/CPAL Diaporama.app/Contents/MacOS/cpal"
        )));
    }

    #[test]
    fn drops_are_classified() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Export");
        std::fs::create_dir_all(&folder).unwrap();
        let jpeg = folder.join("0001.JPG");
        let text = folder.join("notes.txt");
        std::fs::write(&jpeg, b"x").unwrap();
        std::fs::write(&text, b"x").unwrap();
        assert_eq!(classify_drop(&[]), None);
        assert_eq!(
            classify_drop(std::slice::from_ref(&folder)),
            Some(DropOutcome::Folder(folder.clone()))
        );
        assert_eq!(
            classify_drop(std::slice::from_ref(&jpeg)),
            Some(DropOutcome::Folder(folder.clone()))
        );
        for refused in [
            classify_drop(&[text]),
            classify_drop(&[folder.clone(), jpeg]),
            classify_drop(&[dir.path().join("absent")]),
        ] {
            assert!(matches!(refused, Some(DropOutcome::Refused(m)) if m.contains("dossier")));
        }
    }

    #[test]
    fn digest_depends_on_every_part() {
        assert_ne!(digest(&["a", "bc"]), digest(&["ab", "c"]));
        assert_eq!(digest(&["a"]), digest(&["a"]));
    }
}
