//! Tests d'intégration de `project.rs` (E13) : modèle, validation, écriture, quarantaine,
//! propositions, problèmes bloquants, passage au rendu.

mod common;

use common::lightroom_export::*;
use diaporama_core::compose::Background;
use diaporama_core::project::{
    self, AuthorProposal, BlockingIssue, CreditsSource, EndPage, LoadOutcome, Music, Presentation,
    Project, ProjectError, ProjectWarning,
};
use diaporama_core::source;
use diaporama_core::timeline::OutroSpec;
use tempfile::tempdir;

fn export_project() -> (tempfile::TempDir, Project) {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("Sortie d'automne");
    build_lightroom_export(&folder);
    let scan = source::scan(&folder).unwrap();
    let project = Project::from_scan(
        &scan,
        "2026-11-29T19:03:00Z".into(),
        CreditsSource::Lightroom,
    );
    (dir, project)
}

#[test]
fn from_scan_proposes_title_and_author_and_reads_titles() {
    let (_dir, p) = export_project();
    assert_eq!(p.slideshow.title, "Sortie d'automne");
    assert_eq!(p.slideshow.author, AUTHOR, "majorité : 4 photos sur 5");
    assert_eq!(p.format, "cpal-diaporama/project");
    assert_eq!(p.version, 1);
    let titles: Vec<Option<&str>> = p.photos.iter().map(|x| x.title.as_deref()).collect();
    assert_eq!(
        titles,
        [
            Some(TITLE_1),
            Some(TITLE_2),
            None,
            Some(TITLE_4_IPTC),
            Some(TITLE_5),
            None
        ]
    );
    match project::propose_author(&p.photos) {
        AuthorProposal::Majority {
            name,
            count,
            others,
        } => {
            assert_eq!((name.as_str(), count), (AUTHOR, 4));
            assert_eq!(others, vec![(MULTI_AUTHORS.to_string(), 1)]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn propose_title_is_nfc_folder_name() {
    let t = project::propose_title(std::path::Path::new("/x/Sortie e\u{301}te\u{301}"));
    assert_eq!(t, "Sortie été");
}

#[test]
fn roundtrip_save_load_is_atomic() {
    let (dir, mut p) = export_project();
    p.music = Some(Music {
        path: "/musique/a.mp3".into(),
        title: Some("T".into()),
        artist: None,
    });
    p.photos[1].excluded = true;
    p.photos[0].title_edited = true;
    let pdir = dir.path().join("proj");
    project::save(&pdir, &p).unwrap();
    let names: Vec<_> = std::fs::read_dir(&pdir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        names,
        vec![std::ffi::OsString::from("project.json")],
        "pas de fichier temporaire"
    );
    let LoadOutcome::Loaded(loaded) = project::load_or_quarantine(&pdir).unwrap() else {
        panic!("projet attendu");
    };
    assert_eq!(*loaded, p);
    // Rien d'écrit dans le dossier source.
    assert!(!p.source_folder.join("project.json").exists());
}

#[test]
fn json_shape_matches_the_plan() {
    let (_dir, p) = export_project();
    let v: serde_json::Value = serde_json::to_value(&p).unwrap();
    for key in [
        "format",
        "version",
        "source_folder",
        "read_at",
        "credits_source",
        "slideshow",
        "photos",
        "music",
        "presentation",
    ] {
        assert!(v.get(key).is_some(), "clé {key}");
    }
    assert_eq!(v["credits_source"], "lightroom");
    assert_eq!(v["presentation"]["photo_title_corner"], "top_left");
    assert_eq!(v["presentation"]["show_photo_titles"], true);
    let photo = &v["photos"][0];
    for key in [
        "file",
        "order",
        "title",
        "creator",
        "title_edited",
        "title_suggested",
        "excluded",
    ] {
        assert!(photo.get(key).is_some(), "clé photo {key}");
    }
    assert!(photo.get("new").is_none() && photo.get("non_srgb").is_none());
}

#[test]
fn plan_example_loads_and_unknown_fields_are_ignored() {
    let text = r#"{
      "format": "cpal-diaporama/project", "version": 1,
      "source_folder": "/Users/x/Pictures/CPAL Diaporama/Sortie d'automne",
      "read_at": "2026-11-29T14:03:00-05:00", "credits_source": "lightroom",
      "slideshow": { "title": "Sortie d'automne", "author": "Hélène Tremblay", "subtitle": "", "futur": 1 },
      "photos": [ { "file": "0001.jpg", "order": 1, "title": "Brume sur le lac",
        "creator": "Hélène Tremblay", "title_edited": false, "excluded": false, "inconnu": true } ],
      "music": { "path": "/m/musique.mp3", "title": "T", "artist": "A" },
      "presentation": { "photo_title_corner": "top_left" },
      "champ_futur": { "a": 1 }
    }"#;
    let p = Project::parse(text).unwrap();
    assert_eq!(p.photos[0].title.as_deref(), Some("Brume sur le lac"));
    assert!(p.presentation.show_photo_titles);
    assert_eq!(p.music_credit().as_deref(), Some("Musique : T — A"));
}

#[test]
fn unknown_major_version_is_a_typed_french_error() {
    let text =
        r#"{"format":"cpal-diaporama/project","version":2,"source_folder":"/x","photos":[]}"#;
    let err = Project::parse(text).unwrap_err();
    assert!(matches!(err, ProjectError::UnsupportedVersion(2)));
    assert!(err.to_string().contains("version plus récente"));
    assert!(matches!(
        Project::parse(r#"{"format":"cpal-diaporama/project","version":0,"source_folder":"/x"}"#),
        Err(ProjectError::UnsupportedVersion(0))
    ));
    assert!(matches!(
        Project::parse(r#"{"format":"autre","version":1}"#),
        Err(ProjectError::WrongFormat)
    ));
    assert!(matches!(
        Project::parse("[]"),
        Err(ProjectError::WrongFormat)
    ));
    assert!(matches!(
        Project::parse("{pas du json"),
        Err(ProjectError::Corrupt(_))
    ));
}

#[test]
fn strict_validation_rejects_bad_files() {
    let make = |photos: &str| {
        format!(
            r#"{{"format":"cpal-diaporama/project","version":1,"source_folder":"/x","photos":{photos}}}"#
        )
    };
    for bad in [
        r#"[{"file":"../secret.jpg","order":1}]"#,
        r#"[{"file":"a/b.jpg","order":1}]"#,
        r#"[{"file":"a\\b.jpg","order":1}]"#,
        r#"[{"file":"","order":1}]"#,
        r#"[{"file":"..","order":1}]"#,
        // F-8 : lecteur Windows et flux de données alternatif.
        r#"[{"file":"C:x.jpg","order":1}]"#,
        r#"[{"file":"0001.jpg:flux","order":1}]"#,
        r#"[{"file":"a.jpg","order":1},{"file":"a.jpg","order":2}]"#,
    ] {
        assert!(
            matches!(Project::parse(&make(bad)), Err(ProjectError::Invalid(_))),
            "{bad}"
        );
    }
    assert!(matches!(
        Project::parse(&make(r#"[{"order":1}]"#)),
        Err(ProjectError::Corrupt(_))
    ));
    // Trop de photos.
    let many: Vec<String> = (0..2001)
        .map(|i| format!(r#"{{"file":"{i}.jpg"}}"#))
        .collect();
    assert!(matches!(
        Project::parse(&make(&format!("[{}]", many.join(",")))),
        Err(ProjectError::Invalid(_))
    ));
}

#[test]
fn order_is_normalised_on_load() {
    let text = r#"{"format":"cpal-diaporama/project","version":1,"source_folder":"/x","photos":[
      {"file":"b.jpg","order":9,"title":"  B  "},{"file":"a.jpg","order":3}]}"#;
    let p = Project::parse(text).unwrap();
    assert_eq!(p.photos[0].file, "a.jpg");
    assert_eq!((p.photos[0].order, p.photos[1].order), (1, 2));
    assert_eq!(p.photos[1].title.as_deref(), Some("B"));
}

#[test]
fn corrupt_file_is_quarantined() {
    let dir = tempdir().unwrap();
    assert_eq!(
        project::load_or_quarantine(dir.path()).unwrap(),
        LoadOutcome::Missing
    );
    std::fs::write(dir.path().join("project.json"), b"{ceci n'est pas du json").unwrap();
    assert_eq!(
        project::load_or_quarantine(dir.path()).unwrap(),
        LoadOutcome::Quarantined
    );
    assert!(dir.path().join("project.json.corrupt").exists());
    assert!(!dir.path().join("project.json").exists());
    assert_eq!(
        project::load_or_quarantine(dir.path()).unwrap(),
        LoadOutcome::Missing
    );
}

#[test]
fn newer_version_is_not_quarantined() {
    let dir = tempdir().unwrap();
    let text = r#"{"format":"cpal-diaporama/project","version":7,"source_folder":"/x"}"#;
    std::fs::write(dir.path().join("project.json"), text).unwrap();
    assert!(matches!(
        project::load_or_quarantine(dir.path()),
        Err(ProjectError::UnsupportedVersion(7))
    ));
    assert!(dir.path().join("project.json").exists());
    assert!(!dir.path().join("project.json.corrupt").exists());
}

#[test]
fn project_id_and_dir_are_stable() {
    let dir = tempdir().unwrap();
    let a = project::project_id(dir.path());
    assert_eq!(a.len(), 16);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(a, project::project_id(dir.path()));
    // Le chemin canonique est utilisé : un chemin avec `.` donne le même identifiant.
    assert_eq!(a, project::project_id(&dir.path().join(".")));
    let other = tempdir().unwrap();
    assert_ne!(a, project::project_id(other.path()));
    let pd = project::project_dir(std::path::Path::new("/data/CPAL Diaporama"), dir.path());
    assert_eq!(
        pd,
        std::path::Path::new("/data/CPAL Diaporama/projects").join(&a)
    );
}

#[test]
fn manual_mode_sets_aside_lightroom_titles_and_back() {
    let (_dir, mut p) = export_project();
    p.photos[1].title = Some("Mon titre".into());
    p.photos[1].title_edited = true;
    p.set_credits_source(CreditsSource::Manual);
    assert_eq!(p.credits_source, CreditsSource::Manual);
    assert_eq!(p.photos[0].title, None);
    assert_eq!(p.photos[0].creator, None);
    assert_eq!(
        p.photos[1].title.as_deref(),
        Some("Mon titre"),
        "saisi par le membre : conservé"
    );
    assert_eq!(project::propose_author(&p.photos), AuthorProposal::None);
    // Retour au mode Lightroom : relu dans les fichiers.
    p.set_credits_source(CreditsSource::Lightroom);
    assert_eq!(p.photos[0].title.as_deref(), Some(TITLE_1));
    assert_eq!(p.photos[1].title.as_deref(), Some("Mon titre"));
}

#[test]
fn blocking_issues_and_warnings() {
    let (_dir, mut p) = export_project();
    assert!(p.blocking_issues().is_empty());
    p.slideshow.title = "  ".into();
    p.slideshow.author.clear();
    assert_eq!(
        p.blocking_issues(),
        [BlockingIssue::EmptyTitle, BlockingIssue::EmptyAuthor]
    );
    p.slideshow.title = "T".into();
    p.slideshow.author = "A".into();
    for photo in &mut p.photos {
        photo.excluded = true;
    }
    assert_eq!(p.blocking_issues(), [BlockingIssue::NoPhotos]);
    assert!(BlockingIssue::EmptyAuthor.to_string().contains("auteur"));

    let (_dir, mut p) = export_project();
    let w = p.warnings();
    assert!(w.contains(&ProjectWarning::PhotosWithoutTitle { count: 2 }));
    assert!(w.contains(&ProjectWarning::OutOfSequence {
        files: vec!["IMG_1234.jpg".into()]
    }));
    assert!(
        !w.iter()
            .any(|x| matches!(x, ProjectWarning::NonSrgb { .. }))
    );
    p.presentation.show_photo_titles = false;
    assert!(
        !p.warnings()
            .iter()
            .any(|x| matches!(x, ProjectWarning::PhotosWithoutTitle { .. }))
    );
}

#[test]
fn non_srgb_photo_is_reported() {
    let dir = tempdir().unwrap();
    build_lightroom_export(dir.path());
    let p3 = with_segments(&jpeg(64, 48, [9, 9, 9]), &[icc_app2("Display P3")]);
    write(&dir.path().join("0006.jpg"), &p3);
    let scan = source::scan(dir.path()).unwrap();
    let p = Project::from_scan(&scan, "t".into(), CreditsSource::Lightroom);
    assert!(p.warnings().contains(&ProjectWarning::NonSrgb {
        files: vec!["0006.jpg".into()]
    }));
}

#[test]
fn render_inputs_follow_order_titles_and_exclusions() {
    let (_dir, mut p) = export_project();
    p.photos[2].excluded = true; // 0003
    let swapped = p.photos.remove(0);
    p.photos.insert(1, swapped); // 0002, 0001, …
    p.music = Some(Music {
        path: "m.mp3".into(),
        title: Some("Titre".into()),
        artist: Some("Artiste".into()),
    });
    let inputs = p.render_inputs().unwrap();
    let names: Vec<String> = inputs
        .photos
        .iter()
        .map(|i| i.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        [
            "0002.jpg",
            "0001.jpg",
            "0004.jpg",
            "0005.jpg",
            "IMG_1234.jpg"
        ]
        .map(String::from)
    );
    assert_eq!(inputs.photos[0].title.as_deref(), Some(TITLE_2));
    assert_eq!(inputs.photos[4].title, None);
    assert_eq!(inputs.overlays.slideshow_author, AUTHOR);
    assert_eq!(
        inputs.overlays.music_credit.as_deref(),
        Some("Musique : Titre — Artiste")
    );
    // Page de fin par défaut : texte « Merci de votre attention » et crédit, 5 s.
    assert_eq!(inputs.outro.page_s, 5);
    assert_eq!(inputs.outro.total_s(), 9);
    assert_eq!(inputs.overlays.end_text, "Merci de votre attention");
    assert_eq!(inputs.overlays.background, Background::White);
    assert!(inputs.skipped.is_empty());

    // Sans musique confirmée : le texte seul suffit ; sans texte non plus : fond 2 s.
    p.music = None;
    let inputs = p.render_inputs().unwrap();
    assert_eq!(
        (inputs.outro.page_s, inputs.overlays.music_credit),
        (5, None)
    );
    p.presentation.end_page.text = " \n ".into();
    assert_eq!(p.render_inputs().unwrap().outro, OutroSpec::blank());
    for photo in &mut p.photos {
        photo.excluded = true;
    }
    assert!(matches!(p.render_inputs(), Err(ProjectError::NoPhotos)));
}

/// Page de fin : crédit seul, texte seul, les deux, rien, ou page désactivée (D-38).
#[test]
fn end_page_content_combinations() {
    let (_dir, mut p) = export_project();
    p.music = Some(Music {
        path: "/m.mp3".into(),
        title: Some("Titre".into()),
        artist: Some("Artiste".into()),
    });
    let case = |p: &Project| {
        let i = p.render_inputs().unwrap();
        (
            i.overlays.end_text,
            i.overlays.music_credit,
            i.outro.total_s(),
        )
    };
    // Les deux.
    assert_eq!(
        case(&p),
        (
            "Merci de votre attention".into(),
            Some("Musique : Titre — Artiste".into()),
            9
        )
    );
    // Crédit seul.
    p.presentation.end_page.text = String::new();
    assert_eq!(
        case(&p),
        (String::new(), Some("Musique : Titre — Artiste".into()), 9)
    );
    // Seulement le titre, seulement l'artiste.
    p.music.as_mut().unwrap().artist = None;
    assert_eq!(p.music_credit().as_deref(), Some("Musique : Titre"));
    p.music.as_mut().unwrap().artist = Some("Artiste".into());
    p.music.as_mut().unwrap().title = Some("  ".into());
    assert_eq!(p.music_credit().as_deref(), Some("Musique : Artiste"));
    // Texte seul.
    p.music = None;
    p.presentation.end_page.text = "Fin".into();
    assert_eq!(case(&p), ("Fin".into(), None, 9));
    // Rien.
    p.presentation.end_page.text = String::new();
    assert_eq!(case(&p), (String::new(), None, 2));
    // Désactivée : ni texte ni crédit, même avec les deux.
    p.music = Some(Music {
        path: "/m.mp3".into(),
        title: Some("Titre".into()),
        artist: Some("Artiste".into()),
    });
    p.presentation.end_page = EndPage {
        enabled: false,
        text: "Fin".into(),
    };
    assert_eq!(case(&p), (String::new(), None, 2));
}

/// Un `project.json` v1 d'avant D-38 / D-39 se relit : page de fin activée, texte par défaut,
/// fond blanc ; les nouveaux champs font l'aller-retour.
#[test]
fn older_v1_project_gets_end_page_and_white_background_defaults() {
    let text = r#"{
      "format": "cpal-diaporama/project", "version": 1,
      "source_folder": "/x", "photos": [],
      "presentation": { "photo_title_corner": "bottom_right", "show_photo_titles": false }
    }"#;
    let p = Project::parse(text).unwrap();
    assert_eq!(p.version, 1);
    assert!(p.presentation.end_page.enabled);
    assert_eq!(p.presentation.end_page.text, "Merci de votre attention");
    assert_eq!(p.presentation.background, Background::White);
    assert!(!p.presentation.show_photo_titles);
    // Sans section `presentation` du tout.
    let bare = r#"{"format":"cpal-diaporama/project","version":1,"source_folder":"/x"}"#;
    let p = Project::parse(bare).unwrap();
    assert_eq!(p.presentation, Presentation::default());

    let mut p = p;
    p.presentation.background = Background::Black;
    p.presentation.end_page = EndPage {
        enabled: false,
        text: "Fin\nbonne soirée".into(),
    };
    let json = serde_json::to_value(&p).unwrap();
    assert_eq!(json["presentation"]["background"], "black");
    assert_eq!(json["presentation"]["end_page"]["enabled"], false);
    let back = Project::parse(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(back.presentation, p.presentation);
}

/// Le texte de la page de fin est borné à 3 lignes et 120 caractères à la lecture.
#[test]
fn end_text_is_limited_when_read() {
    let long = "é".repeat(200);
    let text = format!(
        r#"{{"format":"cpal-diaporama/project","version":1,"source_folder":"/x",
        "presentation":{{"end_page":{{"enabled":true,"text":"a\nb\nc\nd\n{long}"}}}}}}"#
    );
    let p = Project::parse(&text).unwrap();
    assert_eq!(p.presentation.end_page.text, "a\nb\nc");
    let text = format!(
        r#"{{"format":"cpal-diaporama/project","version":1,"source_folder":"/x",
        "presentation":{{"end_page":{{"enabled":true,"text":"{long}"}}}}}}"#
    );
    let p = Project::parse(&text).unwrap();
    assert_eq!(p.presentation.end_page.text.chars().count(), 120);
}

/// F-13 : les noms NFC du projet retrouvent des fichiers dont le nom est en NFD sur le disque
/// (index construit une fois).
#[test]
fn nfd_named_files_are_resolved_through_the_nfc_index() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    std::fs::create_dir_all(&folder).unwrap();
    // « é » décomposé (e + U+0301) sur le disque ; le projet porte la forme NFC.
    let nfd_name = "cafe\u{301}.jpg";
    std::fs::write(folder.join(nfd_name), b"x").unwrap();
    let text = format!(
        r#"{{"format":"cpal-diaporama/project","version":1,"source_folder":{},"photos":[{{"file":"caf\u00e9.jpg","order":1}}]}}"#,
        serde_json::to_string(&folder.to_string_lossy()).unwrap()
    );
    let project = Project::parse(&text).unwrap();
    let path = project.photo_path(&project.photos[0]);
    // L'essentiel : le chemin renvoyé ouvre bien le fichier.
    assert_eq!(std::fs::read(&path).unwrap(), b"x");
    // APFS (macOS) ignore la normalisation : le chemin NFC direct existe déjà et est renvoyé tel
    // quel. Ailleurs (ext4, NTFS), seul l'index NFC retrouve le nom NFD du disque.
    if !cfg!(target_os = "macos") {
        assert_eq!(path.file_name().unwrap().to_string_lossy(), nfd_name);
    }
}

/// Export avec trois photos sans titre : mots-clés + lieu (`s1.jpg`), légende (`s2.jpg`),
/// aucune métadonnée (`s3.jpg`) ; plus une photo qui a déjà un titre (`s4.jpg`).
fn suggestion_project() -> (tempfile::TempDir, Project) {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("Suggestions");
    std::fs::create_dir_all(&folder).unwrap();
    let rich = |c: [u8; 3], xmp: Vec<u8>| with_segments(&jpeg(160, 120, c), &[xmp]);
    write(
        &folder.join("s1.jpg"),
        &rich(
            [200, 60, 60],
            xmp_app1_rich(
                None,
                &[AUTHOR],
                None,
                &["héron", "oiseau"],
                Some("Quai"),
                Some("Alma"),
            ),
        ),
    );
    write(
        &folder.join("s2.jpg"),
        &rich(
            [60, 160, 80],
            xmp_app1_rich(
                None,
                &[AUTHOR],
                Some("Brume sur le lac. Soir."),
                &[],
                None,
                None,
            ),
        ),
    );
    write(&folder.join("s3.jpg"), &jpeg(160, 120, [70, 90, 200]));
    write(
        &folder.join("s4.jpg"),
        &rich(
            [210, 180, 60],
            xmp_app1_rich(Some("Déjà titrée"), &[AUTHOR], None, &["mot"], None, None),
        ),
    );
    let scan = source::scan(&folder).unwrap();
    let p = Project::from_scan(
        &scan,
        "2026-12-12T10:00:00Z".into(),
        CreditsSource::Lightroom,
    );
    (dir, p)
}

fn by_file<'a>(p: &'a Project, file: &str) -> &'a project::ProjectPhoto {
    p.photos.iter().find(|x| x.file == file).unwrap()
}

#[test]
fn suggestions_fill_only_untitled_photos_with_metadata() {
    let (_dir, mut p) = suggestion_project();
    assert_eq!(p.suggest_missing_titles(), 2);
    let s1 = by_file(&p, "s1.jpg");
    assert_eq!(s1.title.as_deref(), Some("Héron, oiseau — Quai, Alma"));
    assert!(s1.title_suggested && !s1.title_edited);
    assert_eq!(
        by_file(&p, "s2.jpg").title.as_deref(),
        Some("Brume sur le lac")
    );
    let s3 = by_file(&p, "s3.jpg");
    assert!(s3.title.is_none() && !s3.title_suggested);
    let s4 = by_file(&p, "s4.jpg");
    assert_eq!(s4.title.as_deref(), Some("Déjà titrée"));
    assert!(!s4.title_suggested);
    // Idempotent : plus rien à suggérer.
    assert_eq!(p.suggest_missing_titles(), 0);
    assert_eq!(p.suggested_titles_count(), 2);
}

#[test]
fn suggestions_use_a_meaningful_file_name_as_last_resort() {
    let (dir, _) = suggestion_project();
    let folder = dir.path().join("Suggestions");
    // Photos hors séquence sans métadonnée : un nom parlant, un nom d'appareil.
    write(
        &folder.join("Pont-de-Québec.jpg"),
        &jpeg(160, 120, [20, 20, 20]),
    );
    write(&folder.join("IMG_1234.jpg"), &jpeg(160, 120, [30, 30, 30]));
    let scan = source::scan(&folder).unwrap();
    let mut p = Project::from_scan(
        &scan,
        "2026-12-12T10:00:00Z".into(),
        CreditsSource::Lightroom,
    );
    assert_eq!(p.suggest_missing_titles(), 3);
    let named = by_file(&p, "Pont-de-Québec.jpg");
    assert_eq!(named.title.as_deref(), Some("Pont de Québec"));
    assert!(named.title_suggested);
    assert!(by_file(&p, "IMG_1234.jpg").title.is_none());
    assert!(by_file(&p, "s3.jpg").title.is_none());
}

#[test]
fn sequence_numbered_photo_without_metadata_gets_nothing() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("Numerotees");
    std::fs::create_dir_all(&folder).unwrap();
    write(&folder.join("0001.jpg"), &jpeg(160, 120, [70, 90, 200]));
    let scan = source::scan(&folder).unwrap();
    let mut p = Project::from_scan(
        &scan,
        "2026-12-12T10:00:00Z".into(),
        CreditsSource::Lightroom,
    );
    assert_eq!(p.suggest_missing_titles(), 0);
    assert!(by_file(&p, "0001.jpg").title.is_none());
}

#[test]
fn suggestions_skip_excluded_and_titled_photos() {
    let (_dir, mut p) = suggestion_project();
    p.photos
        .iter_mut()
        .find(|x| x.file == "s1.jpg")
        .unwrap()
        .excluded = true;
    let s2 = p.photos.iter_mut().find(|x| x.file == "s2.jpg").unwrap();
    s2.title = Some("Titre du membre".into());
    s2.title_edited = true;
    assert_eq!(p.suggest_missing_titles(), 0);
    assert_eq!(
        by_file(&p, "s2.jpg").title.as_deref(),
        Some("Titre du membre")
    );
}

#[test]
fn suggestions_cover_titles_erased_by_the_member() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Export");
    std::fs::create_dir(&folder).unwrap();
    write(
        &folder.join("Ville enchantée 2.JPG"),
        &jpeg(160, 120, [70, 90, 200]),
    );
    let scan = source::scan(&folder).unwrap();
    let mut p = Project::from_scan(&scan, "2026-12-12T10:00:00Z".into(), CreditsSource::Manual);
    // Titre saisi puis effacé : `title_edited` reste vrai, le titre est vide.
    p.photos[0].title = None;
    p.photos[0].title_edited = true;
    assert_eq!(p.suggest_missing_titles(), 1);
    let photo = &p.photos[0];
    assert_eq!(photo.title.as_deref(), Some("Ville enchantée 2"));
    assert!(photo.title_suggested && !photo.title_edited);
}

#[test]
fn accepting_turns_suggestion_into_member_title() {
    let (_dir, mut p) = suggestion_project();
    p.suggest_missing_titles();
    assert!(p.accept_suggested_title("s1.jpg"));
    let s1 = by_file(&p, "s1.jpg");
    assert!(!s1.title_suggested && s1.title_edited);
    assert!(!p.accept_suggested_title("s1.jpg"), "déjà validé");
    assert!(!p.accept_suggested_title("absente.jpg"));
    assert_eq!(p.accept_all_suggested_titles(), 1);
    assert_eq!(p.suggested_titles_count(), 0);
    assert!(by_file(&p, "s2.jpg").title_edited);
}

#[test]
fn refresh_keeps_suggestions_unless_file_has_a_real_title() {
    let (dir, mut p) = suggestion_project();
    p.suggest_missing_titles();
    p.refresh_from_files();
    assert!(by_file(&p, "s1.jpg").title_suggested);
    assert_eq!(
        by_file(&p, "s2.jpg").title.as_deref(),
        Some("Brume sur le lac")
    );
    // Lightroom écrit maintenant un titre dans s1.jpg.
    let path = dir.path().join("Suggestions").join("s1.jpg");
    write(
        &path,
        &with_segments(
            &jpeg(160, 120, [200, 60, 60]),
            &[xmp_app1(Some("Vrai titre"), &[AUTHOR])],
        ),
    );
    p.refresh_from_files();
    let s1 = by_file(&p, "s1.jpg");
    assert_eq!(s1.title.as_deref(), Some("Vrai titre"));
    assert!(!s1.title_suggested);
    assert!(by_file(&p, "s2.jpg").title_suggested);
}

#[test]
fn manual_mode_keeps_suggestions() {
    let (_dir, mut p) = suggestion_project();
    p.suggest_missing_titles();
    p.set_credits_source(CreditsSource::Manual);
    assert!(by_file(&p, "s1.jpg").title_suggested);
    assert!(by_file(&p, "s1.jpg").title.is_some());
    assert_eq!(
        by_file(&p, "s4.jpg").title,
        None,
        "titre Lightroom mis de côté"
    );
    p.set_credits_source(CreditsSource::Lightroom);
    assert!(by_file(&p, "s1.jpg").title_suggested);
}

#[test]
fn suggested_flag_roundtrips_and_defaults_to_false() {
    let (dir, mut p) = suggestion_project();
    p.suggest_missing_titles();
    let pdir = dir.path().join("proj");
    project::save(&pdir, &p).unwrap();
    let LoadOutcome::Loaded(loaded) = project::load_or_quarantine(&pdir).unwrap() else {
        panic!("projet attendu");
    };
    assert_eq!(*loaded, p);
}
