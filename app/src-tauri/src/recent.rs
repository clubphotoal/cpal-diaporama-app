//! Projets récents : `<données>/projects/*/project.json`, du plus récent au plus ancien. Un
//! projet dont le dossier source a disparu n'est pas proposé (le projet n'est pas supprimé).

use std::path::Path;
use std::time::UNIX_EPOCH;

use diaporama_core::project::{self, rfc3339_from_unix};
use serde::Serialize;

/// Nombre maximal de projets proposés à l'accueil.
pub const MAX_RECENT: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecentProject {
    pub source_folder: String,
    pub name: String,
    pub photo_count: usize,
    /// ISO 8601 (UTC).
    pub modified_at: String,
}

pub fn list(projects_dir: &Path, limit: usize) -> Vec<RecentProject> {
    let Ok(entries) = std::fs::read_dir(projects_dir) else {
        return Vec::new();
    };
    let mut found: Vec<(i64, RecentProject)> = entries
        .flatten()
        .filter_map(|entry| {
            let file = entry.path().join("project.json");
            let modified = std::fs::metadata(&file).ok()?.modified().ok()?;
            let secs = modified.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
            let project = project::load_file(&file).ok()?;
            if !project.source_folder.is_dir() {
                return None;
            }
            let name = project
                .source_folder
                .file_name()
                .map(|n| diaporama_core::text::nfc(&n.to_string_lossy()))
                .unwrap_or_default();
            Some((
                secs,
                RecentProject {
                    source_folder: project.source_folder.to_string_lossy().into_owned(),
                    name,
                    photo_count: project.included().count(),
                    modified_at: rfc3339_from_unix(secs),
                },
            ))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    found.into_iter().take(limit).map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use diaporama_core::project::{CreditsSource, Project};
    use diaporama_core::source;

    fn make_source(root: &Path, name: &str, photos: usize) -> std::path::PathBuf {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 1..=photos {
            image::RgbImage::new(8, 8)
                .save_with_format(dir.join(format!("{i:04}.jpg")), image::ImageFormat::Jpeg)
                .unwrap();
        }
        dir
    }

    fn save_project(data: &Path, folder: &Path) {
        let scan = source::scan(folder).unwrap();
        let p = Project::from_scan(&scan, project::now_rfc3339(), CreditsSource::Manual);
        project::save(&project::project_dir(data, folder), &p).unwrap();
    }

    #[test]
    fn lists_sorted_and_drops_vanished_folders() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let a = make_source(root.path(), "Alpha", 2);
        let b = make_source(root.path(), "Bravo", 3);
        let gone = make_source(root.path(), "Disparu", 1);
        save_project(&data, &a);
        save_project(&data, &gone);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        save_project(&data, &b);
        std::fs::remove_dir_all(&gone).unwrap();
        // Fichier qui n'est pas un projet : ignoré.
        let junk = data.join("projects").join("junk");
        std::fs::create_dir_all(&junk).unwrap();
        std::fs::write(junk.join("project.json"), "{}").unwrap();

        let list = list(&data.join("projects"), MAX_RECENT);
        let names: Vec<&str> = list.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Bravo", "Alpha"]);
        assert_eq!(list[0].photo_count, 3);
        assert!(list[0].modified_at.ends_with('Z'));
    }

    #[test]
    fn empty_or_missing_dir_gives_nothing() {
        assert!(list(Path::new("/nonexistent-cpal"), 8).is_empty());
    }

    #[test]
    fn limit_is_applied() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        for n in ["A", "B", "C"] {
            save_project(&data, &make_source(root.path(), n, 1));
        }
        assert_eq!(list(&data.join("projects"), 2).len(), 2);
    }
}
