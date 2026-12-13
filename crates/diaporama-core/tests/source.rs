//! Tests d'intégration de `source.rs` (E10) : lecture du dossier, tri, hors séquence, limites,
//! « Relire le dossier ».

mod common;

use common::lightroom_export::{build_lightroom_export, jpeg};
use diaporama_core::project::{CreditsSource, Project};
use diaporama_core::source::{self, MAX_PHOTOS, SourceError};
use tempfile::tempdir;

fn touch(dir: &std::path::Path, name: &str) {
    std::fs::write(dir.join(name), b"x").unwrap();
}

#[test]
fn export_folder_is_sorted_with_out_of_sequence_last() {
    let dir = tempdir().unwrap();
    build_lightroom_export(dir.path());
    let scan = source::scan(dir.path()).unwrap();
    let names: Vec<&str> = scan.photos.iter().map(|p| p.file_name.as_str()).collect();
    assert_eq!(
        names,
        [
            "0001.jpg",
            "0002.jpg",
            "0003.jpg",
            "0004.jpg",
            "0005.jpg",
            "IMG_1234.jpg"
        ]
    );
    assert_eq!(scan.ignored_count, 1, "notes.txt");
    let oos = scan.out_of_sequence();
    assert_eq!(oos.len(), 1);
    assert_eq!(oos[0].file_name, "IMG_1234.jpg");
    assert_eq!(scan.photos[0].sequence, Some(1));
    assert_eq!(scan.photos[5].sequence, None);
}

#[test]
fn numeric_order_case_insensitive_subfolders_and_hidden() {
    let dir = tempdir().unwrap();
    for name in [
        "0010.jpg",
        "0002.JPG",
        "00003.jpeg",
        "0001.JpEg",
        "a10.jpg",
        "a2.jpeg",
        "b.JPG",
        "123.jpg",
        "0001.png",
        "readme",
        "._0001.jpg",
        ".DS_Store",
    ] {
        touch(dir.path(), name);
    }
    std::fs::create_dir(dir.path().join("sous-dossier")).unwrap();
    touch(&dir.path().join("sous-dossier"), "0099.jpg");

    let scan = source::scan(dir.path()).unwrap();
    let names: Vec<&str> = scan.photos.iter().map(|p| p.file_name.as_str()).collect();
    assert_eq!(
        names,
        [
            "0001.JpEg",
            "0002.JPG",
            "00003.jpeg",
            "0010.jpg", // séquence
            "123.jpg",
            "a2.jpeg",
            "a10.jpg",
            "b.JPG", // hors séquence, ordre naturel
        ]
    );
    // 0001.png et readme comptés ; fichiers cachés et sous-dossier non comptés.
    assert_eq!(scan.ignored_count, 2);
    assert_eq!(scan.out_of_sequence().len(), 4);
}

#[test]
fn sequence_number_pattern() {
    assert_eq!(source::sequence_number("0001.jpg"), Some(1));
    assert_eq!(source::sequence_number("12345.JPEG"), Some(12345));
    assert_eq!(source::sequence_number("001.jpg"), None);
    assert_eq!(source::sequence_number("123456.jpg"), None);
    assert_eq!(source::sequence_number("0001a.jpg"), None);
    assert_eq!(source::sequence_number("0001.png"), None);
    assert_eq!(source::sequence_number("0001"), None);
}

#[test]
fn nfd_names_are_displayed_in_nfc() {
    let dir = tempdir().unwrap();
    touch(dir.path(), "e\u{301}te\u{301}.jpg");
    let scan = source::scan(dir.path()).unwrap();
    assert_eq!(scan.photos[0].file_name, "été.jpg");
    assert!(
        scan.photos[0].path.exists(),
        "le chemin réel reste utilisable"
    );
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    let dir = tempdir().unwrap();
    let outside = tempdir().unwrap();
    touch(outside.path(), "cible.jpg");
    touch(dir.path(), "0001.jpg");
    std::os::unix::fs::symlink(
        outside.path().join("cible.jpg"),
        dir.path().join("0002.jpg"),
    )
    .unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("lien-dossier")).unwrap();
    let scan = source::scan(dir.path()).unwrap();
    assert_eq!(scan.photos.len(), 1);
    assert_eq!(scan.ignored_count, 2);
}

#[test]
fn empty_folder_and_non_folder_errors() {
    let dir = tempdir().unwrap();
    touch(dir.path(), "notes.txt");
    let err = source::scan(dir.path()).unwrap_err();
    assert!(matches!(err, SourceError::NoPhotos));
    assert!(err.to_string().contains("paramètre « CPAL Diaporama »"));
    let err = source::scan(&dir.path().join("notes.txt")).unwrap_err();
    assert!(matches!(err, SourceError::NotADirectory(_)));
    assert!(matches!(
        source::scan(&dir.path().join("absent")).unwrap_err(),
        SourceError::Io(_)
    ));
}

#[test]
fn more_than_2000_photos_is_a_typed_error() {
    let dir = tempdir().unwrap();
    for i in 1..=MAX_PHOTOS + 1 {
        touch(dir.path(), &format!("{i:05}.jpg"));
    }
    match source::scan(dir.path()).unwrap_err() {
        SourceError::TooManyPhotos { count, max } => {
            assert_eq!((count, max), (MAX_PHOTOS + 1, MAX_PHOTOS));
        }
        other => panic!("erreur inattendue : {other:?}"),
    }
    // Exactement 2000 : accepté.
    std::fs::remove_file(dir.path().join(format!("{:05}.jpg", MAX_PHOTOS + 1))).unwrap();
    assert_eq!(source::scan(dir.path()).unwrap().photos.len(), MAX_PHOTOS);
}

#[test]
fn reread_adds_new_removes_vanished_and_keeps_edits() {
    let dir = tempdir().unwrap();
    build_lightroom_export(dir.path());
    let scan = source::scan(dir.path()).unwrap();
    let mut project = Project::from_scan(&scan, "t".into(), CreditsSource::Lightroom);
    // Le membre modifie un titre, en exclut une photo, déplace la première en dernier.
    project.photos[0].title = Some("Titre du membre".into());
    project.photos[0].title_edited = true;
    project.photos[1].excluded = true;
    let first = project.photos.remove(0);
    project.photos.push(first);

    std::fs::remove_file(dir.path().join("0003.jpg")).unwrap();
    std::fs::write(dir.path().join("0006.jpg"), jpeg(64, 48, [1, 2, 3])).unwrap();
    std::fs::write(dir.path().join("0007.jpg"), jpeg(64, 48, [3, 2, 1])).unwrap();

    let (updated, report) = source::reread(&project, dir.path()).unwrap();
    assert_eq!(report.added, ["0006.jpg", "0007.jpg"]);
    assert_eq!(report.removed, ["0003.jpg"]);
    assert_eq!(report.ignored_count, 1);

    let files: Vec<&str> = updated.photos.iter().map(|p| p.file.as_str()).collect();
    assert_eq!(
        files,
        [
            "0002.jpg",
            "0004.jpg",
            "0005.jpg",
            "IMG_1234.jpg",
            "0001.jpg",
            "0006.jpg",
            "0007.jpg"
        ],
        "ordre du membre conservé, nouvelles à la fin"
    );
    let orders: Vec<u32> = updated.photos.iter().map(|p| p.order).collect();
    assert_eq!(orders, [1, 2, 3, 4, 5, 6, 7]);
    let edited = updated
        .photos
        .iter()
        .find(|p| p.file == "0001.jpg")
        .unwrap();
    assert_eq!(edited.title.as_deref(), Some("Titre du membre"));
    assert!(
        updated
            .photos
            .iter()
            .find(|p| p.file == "0002.jpg")
            .unwrap()
            .excluded
    );
    let new_flags: Vec<bool> = updated.photos.iter().map(|p| p.new).collect();
    assert_eq!(new_flags, [false, false, false, false, false, true, true]);
}

#[test]
fn reread_of_unchanged_folder_changes_nothing() {
    let dir = tempdir().unwrap();
    build_lightroom_export(dir.path());
    let scan = source::scan(dir.path()).unwrap();
    let project = Project::from_scan(&scan, "t".into(), CreditsSource::Lightroom);
    let (updated, report) = source::reread(&project, dir.path()).unwrap();
    assert!(report.added.is_empty() && report.removed.is_empty());
    assert_eq!(updated.photos, project.photos);
}
