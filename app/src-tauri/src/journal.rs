//! Journal du fichier de travail en cours (audit E2) : `<données>/active-render.json` contient
//! le chemin exact du `<sortie>.cpal-part` du rendu en cours. Au lancement, seul ce chemin est
//! supprimé (`render::remove_part_file`), jamais un fichier trouvé par motif dans le dossier de
//! sortie. L'entrée est effacée à la fin du rendu (succès, échec, annulation).

use std::io::Write as _;
use std::path::{Path, PathBuf};

use diaporama_core::render;

pub const FILE_NAME: &str = "active-render.json";

fn path(data_root: &Path) -> PathBuf {
    data_root.join(FILE_NAME)
}

/// Inscrit le chemin du fichier de travail, avant de lancer ffmpeg.
pub fn record(data_root: &Path, part: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(data_root)?;
    let json = serde_json::json!({ "part": part.to_string_lossy() }).to_string();
    let mut tmp = tempfile::NamedTempFile::new_in(data_root)?;
    tmp.write_all(json.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(path(data_root)).map_err(|e| e.error)?;
    Ok(())
}

/// Efface l'entrée.
pub fn clear(data_root: &Path) {
    let _ = std::fs::remove_file(path(data_root));
}

/// Chemin journalisé, s'il y en a un.
pub fn read(data_root: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(path(data_root)).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(PathBuf::from(value.get("part")?.as_str()?))
}

/// Au lancement : supprime le seul fichier de travail journalisé (jamais autre chose), puis
/// efface l'entrée. Renvoie `true` si un fichier a été supprimé.
pub fn cleanup_at_startup(data_root: &Path) -> bool {
    let removed =
        read(data_root).is_some_and(|part| render::remove_part_file(&part).unwrap_or(false));
    clear(data_root);
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_journaled_part_is_removed() {
        let data = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let own = render::part_path(&out.path().join("a.mp4"));
        let other_render = render::part_path(&out.path().join("b.mp4"));
        let foreign = out.path().join("autre.zip.part");
        let plain = out.path().join("a.mp4.part");
        for p in [&own, &other_render, &foreign, &plain] {
            std::fs::write(p, b"x").unwrap();
        }
        record(data.path(), &own).unwrap();
        assert_eq!(read(data.path()).as_deref(), Some(own.as_path()));
        assert!(cleanup_at_startup(data.path()));
        assert!(!own.exists());
        assert!(other_render.exists() && foreign.exists() && plain.exists());
        assert!(read(data.path()).is_none(), "entrée effacée");
        assert!(!cleanup_at_startup(data.path()));
    }

    #[test]
    fn a_journal_pointing_at_a_foreign_file_deletes_nothing() {
        let data = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let foreign = out.path().join("autre.zip.part");
        std::fs::write(&foreign, b"x").unwrap();
        record(data.path(), &foreign).unwrap();
        assert!(!cleanup_at_startup(data.path()));
        assert!(foreign.exists());
    }

    #[test]
    fn garbage_journal_is_ignored_and_cleared() {
        let data = tempfile::tempdir().unwrap();
        std::fs::write(data.path().join(FILE_NAME), "pas du json").unwrap();
        assert!(!cleanup_at_startup(data.path()));
        assert!(!data.path().join(FILE_NAME).exists());
    }
}
