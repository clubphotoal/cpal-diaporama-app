//! Bout en bout : dossier d'export synthétique + musique générée -> MP4 -> ffprobe.

#[path = "../../diaporama-core/tests/common/lightroom_export.rs"]
mod lightroom_export;

use std::path::Path;
use std::process::{Command, Output};

use lightroom_export::{AUTHOR, build_lightroom_export, write_sine_wav};
use tempfile::tempdir;

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_diaporama-cli"))
        .args(args)
        .output()
        .expect("lancement du CLI")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn probe(path: &Path) -> (String, f64) {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=format_name,duration",
        ])
        .args(["-of", "default=nw=1"])
        .arg(path)
        .output()
        .expect("ffprobe");
    let s = text(&out.stdout);
    let get = |key: &str| {
        s.lines()
            .find_map(|l| l.strip_prefix(key))
            .unwrap_or_else(|| panic!("{key} absent de {s}"))
            .to_string()
    };
    (
        get("format_name="),
        get("duration=").trim().parse().unwrap(),
    )
}

#[test]
fn folder_to_mp4_preview() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("Sortie d'automne");
    build_lightroom_export(&folder);
    let music = dir.path().join("musique.wav");
    // 6 photos x 4 s = 24 s au minimum.
    write_sine_wav(&music, 26, 44_100);
    let output = dir.path().join("sortie.mp4");

    let out = cli(&[
        folder.to_str().unwrap(),
        music.to_str().unwrap(),
        output.to_str().unwrap(),
        "--preview",
    ]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}\n{}", text(&out.stderr));
    assert!(
        stdout.contains("Photos : 6, fichiers ignorés : 1, hors numérotation : 1"),
        "{stdout}"
    );
    assert!(
        stdout.contains("Titre du diaporama : « Sortie d'automne »"),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!("Auteur proposé : « {AUTHOR} »")),
        "{stdout}"
    );
    assert!(stdout.contains("auteur le plus fréquent : 4"), "{stdout}");
    assert!(stdout.contains("Photos sans titre : 2"), "{stdout}");

    let (format, duration) = probe(&output);
    assert!(format.contains("mp4"), "{format}");
    // ouverture 10 s + musique audible + clôture 9 s (page de fin : « Merci de votre attention »).
    let audible: f64 = stdout
        .lines()
        .find_map(|l| {
            l.split(" s audibles")
                .next()
                .filter(|_| l.contains("audibles"))
        })
        .and_then(|l| l.rsplit(", ").next())
        .and_then(|v| v.trim().parse().ok())
        .expect("durée audible dans le résumé");
    assert!((audible - 26.0).abs() < 0.1, "audible {audible}");
    assert!(
        (duration - (10.0 + audible + 9.0)).abs() < 0.15,
        "durée {duration} pour audible {audible}"
    );
    assert!(!output.with_extension("mp4.cpal-part").exists());
}

#[test]
fn music_too_short_exits_1_with_french_message() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    build_lightroom_export(&folder);
    let music = dir.path().join("courte.wav");
    write_sine_wav(&music, 10, 44_100);
    let output = dir.path().join("sortie.mp4");

    let out = cli(&[
        folder.to_str().unwrap(),
        music.to_str().unwrap(),
        output.to_str().unwrap(),
        "--preview",
    ]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("Musique trop courte pour 6 photos : retirez 4 photos ou choisissez une musique d'au moins 0:24"),
        "{stderr}"
    );
    assert!(!output.exists());
}

#[test]
fn blocking_issue_without_author_exits_1() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    build_lightroom_export(&folder);
    let music = dir.path().join("m.wav");
    write_sine_wav(&music, 30, 44_100);
    let output = dir.path().join("sortie.mp4");
    // Sans titres ni auteur de Lightroom : l'auteur est à fournir.
    let out = cli(&[
        folder.to_str().unwrap(),
        music.to_str().unwrap(),
        output.to_str().unwrap(),
        "--preview",
        "--credits",
        "none",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("L'auteur du diaporama est vide."),
        "{}",
        text(&out.stderr)
    );
    assert!(!output.exists());
}

#[test]
fn usage_errors_exit_2() {
    let out = cli(&[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("Usage"));
    assert_eq!(cli(&["a", "b", "c", "--bidon"]).status.code(), Some(2));
    let help = cli(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(text(&help.stdout).contains("--project"));
}

#[test]
fn missing_folder_exits_1() {
    let dir = tempdir().unwrap();
    let out = cli(&[
        dir.path().join("absent").to_str().unwrap(),
        "m.wav",
        dir.path().join("o.mp4").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).starts_with("ffmpeg :") || text(&out.stderr).contains("Erreur"));
}

#[test]
fn project_to_mp4_preview_with_music_credit() {
    use diaporama_core::project::{self, CreditsSource, Music, Project};

    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    build_lightroom_export(&folder);
    let music = dir.path().join("musique.wav");
    write_sine_wav(&music, 22, 44_100);

    let scan = diaporama_core::source::scan(&folder).unwrap();
    let mut p = Project::from_scan(&scan, project::now_rfc3339(), CreditsSource::Lightroom);
    p.photos[5].excluded = true; // IMG_1234.jpg : 5 photos x 4 s = 20 s
    p.slideshow.subtitle = "Novembre 2026".into();
    p.music = Some(Music {
        path: music.to_string_lossy().into_owned(),
        title: Some("Sinus".into()),
        artist: Some("Générateur".into()),
    });
    let project_dir = dir.path().join("projet");
    project::save(&project_dir, &p).unwrap();
    let output = dir.path().join("sortie.mp4");

    let out = cli(&[
        "--project",
        project_dir.join("project.json").to_str().unwrap(),
        output.to_str().unwrap(),
        "--preview",
    ]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}\n{}", text(&out.stderr));
    assert!(stdout.contains("Photos : 5 retenues sur 6"), "{stdout}");
    assert!(
        stdout.contains("Crédit musical : Musique : Sinus — Générateur"),
        "{stdout}"
    );
    let (format, duration) = probe(&output);
    assert!(format.contains("mp4"));
    // ouverture 10 s + 22 s + clôture avec page de fin 9 s.
    assert!((duration - 41.0).abs() < 0.15, "durée {duration}");
    assert!(stdout.contains("Fond : blanc"), "{stdout}");
    assert!(
        stdout.contains("Page de fin : « Merci de votre attention » et crédit musical"),
        "{stdout}"
    );

    // Les options remplacent le projet : fond noir, texte à deux lignes, puis sans page de fin.
    let black = dir.path().join("noir.mp4");
    let out = cli(&[
        "--project",
        project_dir.join("project.json").to_str().unwrap(),
        black.to_str().unwrap(),
        "--preview",
        "--background",
        "black",
        "--end-text",
        "Fin\\nA bientôt",
        "--no-end-page",
    ]);
    assert_eq!(out.status.code(), Some(2), "options contradictoires");
    let out = cli(&[
        "--project",
        project_dir.join("project.json").to_str().unwrap(),
        black.to_str().unwrap(),
        "--preview",
        "--background",
        "black",
        "--no-end-page",
    ]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}\n{}", text(&out.stderr));
    assert!(stdout.contains("Fond : noir"), "{stdout}");
    assert!(stdout.contains("Page de fin : aucune"), "{stdout}");
    let (_, duration) = probe(&black);
    // ouverture 10 s + 22 s + simple fond de 2 s.
    assert!((duration - 34.0).abs() < 0.15, "durée {duration}");
}

// ---------------------------------------------------------------------------------------------
// Audit 2026-11-30 : garde-fous de sortie, photos illisibles, Ctrl-C, dossier source intact.
// ---------------------------------------------------------------------------------------------

const CATALOG_BYTES: &[u8] = b"SQLite format 3\0faux catalogue Lightroom pour les tests";

/// Instantané récursif d'un dossier : chemin relatif -> (taille, date de modification, contenu).
fn snapshot(
    root: &Path,
) -> std::collections::BTreeMap<String, (u64, std::time::SystemTime, Vec<u8>)> {
    fn walk(
        root: &Path,
        dir: &Path,
        out: &mut std::collections::BTreeMap<String, (u64, std::time::SystemTime, Vec<u8>)>,
    ) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            let rel = path.strip_prefix(root).unwrap().display().to_string();
            if meta.is_dir() {
                out.insert(rel, (0, meta.modified().unwrap(), Vec::new()));
                walk(root, &path, out);
            } else {
                out.insert(
                    rel,
                    (
                        meta.len(),
                        meta.modified().unwrap(),
                        std::fs::read(&path).unwrap(),
                    ),
                );
            }
        }
    }
    let mut out = Default::default();
    walk(root, root, &mut out);
    out
}

/// Ajoute au dossier d'export un faux catalogue, un `.lrdata`, un `.lrtemplate` et un `.xmp`.
fn add_lightroom_files(folder: &Path) {
    std::fs::write(folder.join("Catalogue.lrcat"), CATALOG_BYTES).unwrap();
    std::fs::write(folder.join("Catalogue.lrcat-wal"), b"journal").unwrap();
    std::fs::create_dir_all(folder.join("Catalogue Previews.lrdata/ab")).unwrap();
    std::fs::write(
        folder.join("Catalogue Previews.lrdata/ab/x.lrprev"),
        b"apercu",
    )
    .unwrap();
    std::fs::write(folder.join("CPAL Diaporama.lrtemplate"), b"s = {}").unwrap();
    std::fs::write(folder.join("0001.xmp"), b"<x:xmpmeta/>").unwrap();
}

fn run_preview(folder: &Path, music: &Path, output: &Path, extra: &[&str]) -> Output {
    let mut args = vec![
        folder.to_str().unwrap(),
        music.to_str().unwrap(),
        output.to_str().unwrap(),
        "--preview",
    ];
    args.extend_from_slice(extra);
    cli(&args)
}

/// Test 1 de l'audit : le dossier source (faux catalogue compris) est identique après un rendu
/// réussi, un remplacement avec --force et plusieurs refus.
#[test]
fn source_folder_is_left_untouched() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    build_lightroom_export(&folder);
    add_lightroom_files(&folder);
    let music = dir.path().join("musique.wav");
    write_sine_wav(&music, 26, 44_100);
    let out_dir = dir.path().join("sortie");
    std::fs::create_dir_all(&out_dir).unwrap();
    let before = snapshot(&folder);

    let output = out_dir.join("video.mp4");
    let out = run_preview(&folder, &music, &output, &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(snapshot(&folder), before, "après rendu");

    let out = run_preview(&folder, &music, &output, &["--force"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(snapshot(&folder), before, "après --force");

    for bad in [
        folder.join("video.mp4"),
        folder.join("Catalogue.lrcat"),
        folder.join("0001.jpg"),
        folder.join("Catalogue Previews.lrdata/x.mp4"),
    ] {
        let out = run_preview(&folder, &music, &bad, &["--force"]);
        assert_eq!(out.status.code(), Some(1), "{}", bad.display());
        assert_eq!(
            snapshot(&folder),
            before,
            "après refus de {}",
            bad.display()
        );
    }
    // Aucun `.part` laissé nulle part.
    assert!(
        std::fs::read_dir(&out_dir).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with("part"))
    );
}

/// Test 3 de l'audit (CLI) : une sortie existante n'est jamais écrasée sans --force ; un fichier
/// qui n'est pas un MP4 (catalogue) ne l'est jamais, même avec --force ; la musique non plus.
#[test]
fn existing_output_needs_force_and_non_mp4_targets_are_never_replaced() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    build_lightroom_export(&folder);
    let music = dir.path().join("musique.wav");
    write_sine_wav(&music, 26, 44_100);
    let victim_dir = dir.path().join("Victime");
    std::fs::create_dir_all(&victim_dir).unwrap();

    // Un MP4 existant : refusé sans --force, intact ; remplacé avec --force.
    let existing = victim_dir.join("ancienne.mp4");
    std::fs::write(&existing, b"\0\0\0\x18ftypisomancienne video").unwrap();
    let out = run_preview(&folder, &music, &existing, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("--force"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(
        std::fs::read(&existing).unwrap(),
        b"\0\0\0\x18ftypisomancienne video"
    );
    let out = run_preview(&folder, &music, &existing, &["--force"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_ne!(
        std::fs::read(&existing).unwrap(),
        b"\0\0\0\x18ftypisomancienne video"
    );
    assert!(probe(&existing).0.contains("mp4"));

    // Catalogue : jamais, avec ou sans --force.
    let catalog = victim_dir.join("Test.lrcat");
    std::fs::write(&catalog, CATALOG_BYTES).unwrap();
    for extra in [&[][..], &["--force"][..]] {
        let out = run_preview(&folder, &music, &catalog, extra);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(std::fs::read(&catalog).unwrap(), CATALOG_BYTES);
    }
    // Un MP4 qui n'en est pas un (catalogue renommé) : refusé même avec --force.
    let fake = victim_dir.join("faux.mp4");
    std::fs::write(&fake, CATALOG_BYTES).unwrap();
    let out = run_preview(&folder, &music, &fake, &["--force"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("n'est pas une vidéo MP4"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(std::fs::read(&fake).unwrap(), CATALOG_BYTES);

    // Extensions interdites et musique.
    for name in ["sortie.jpg", "sortie.mov", "sortie"] {
        let out = run_preview(&folder, &music, &victim_dir.join(name), &["--force"]);
        assert_eq!(out.status.code(), Some(1), "{name}");
        assert!(!victim_dir.join(name).exists(), "{name}");
    }
    let before = std::fs::read(&music).unwrap();
    let out = run_preview(&folder, &music, &music, &["--force"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(std::fs::read(&music).unwrap(), before);
}

/// Test 4 de l'audit : le CLI ne supprime aucun `.part` d'autrui du dossier de sortie.
#[test]
fn foreign_part_files_in_the_output_folder_survive() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    build_lightroom_export(&folder);
    let music = dir.path().join("musique.wav");
    write_sine_wav(&music, 26, 44_100);
    let out_dir = dir.path().join("sortie");
    std::fs::create_dir_all(&out_dir).unwrap();
    let foreign = [
        out_dir.join("telechargement.zip.part"),
        out_dir.join("autre.mp4.part"),
        out_dir.join("autre.mp4.cpal-part"),
    ];
    for f in &foreign {
        std::fs::write(f, b"d'autrui").unwrap();
    }
    let out = run_preview(&folder, &music, &out_dir.join("video.mp4"), &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    for f in &foreign {
        assert_eq!(std::fs::read(f).unwrap(), b"d'autrui", "{}", f.display());
    }
}

/// F-10 : une photo disparue arrête le CLI par défaut ; `--skip-unreadable` la saute en le disant.
#[test]
fn missing_photo_is_an_error_unless_skip_unreadable() {
    use diaporama_core::project::{self, CreditsSource, Music, Project};

    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    build_lightroom_export(&folder);
    let music = dir.path().join("musique.wav");
    write_sine_wav(&music, 30, 44_100);
    let scan = diaporama_core::source::scan(&folder).unwrap();
    let mut p = Project::from_scan(&scan, project::now_rfc3339(), CreditsSource::Lightroom);
    p.music = Some(Music {
        path: music.to_string_lossy().into_owned(),
        title: None,
        artist: None,
    });
    let project_dir = dir.path().join("projet");
    project::save(&project_dir, &p).unwrap();
    std::fs::remove_file(folder.join("0003.jpg")).unwrap();
    let project_json = project_dir.join("project.json");
    let output = dir.path().join("sortie.mp4");

    let out = cli(&[
        "--project",
        project_json.to_str().unwrap(),
        output.to_str().unwrap(),
        "--preview",
    ]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("0003.jpg") && stderr.contains("--skip-unreadable"),
        "{stderr}"
    );
    assert!(!output.exists());

    let out = cli(&[
        "--project",
        project_json.to_str().unwrap(),
        output.to_str().unwrap(),
        "--preview",
        "--skip-unreadable",
    ]);
    let stderr = text(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(stderr.contains("Photo ignorée"), "{stderr}");
    assert!(stderr.contains("0003.jpg"), "{stderr}");
    assert!(output.exists());
}

/// Test 10 de l'audit (M-11) : un JPEG tronqué (export en cours) est refusé avec son nom,
/// avant le rendu ; `--skip-unreadable` le saute.
#[test]
fn truncated_jpeg_is_refused_before_rendering() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    build_lightroom_export(&folder);
    let music = dir.path().join("musique.wav");
    write_sine_wav(&music, 30, 44_100);
    let broken = folder.join("0002.jpg");
    let bytes = std::fs::read(&broken).unwrap();
    std::fs::write(&broken, &bytes[..bytes.len() * 2 / 3]).unwrap();
    let output = dir.path().join("sortie.mp4");

    let out = run_preview(&folder, &music, &output, &[]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = text(&out.stderr);
    assert!(stderr.contains("0002.jpg"), "{stderr}");
    assert!(
        !stderr.contains("Rendu :"),
        "le rendu ne doit pas commencer : {stderr}"
    );
    assert!(!output.exists());

    let out = run_preview(&folder, &music, &output, &["--skip-unreadable"]);
    let stderr = text(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(stderr.contains("0002.jpg"), "{stderr}");
    assert!(output.exists());
}

/// F-12 : un argument non Unicode ne fait pas paniquer le CLI (erreur normale, code 1).
#[cfg(unix)]
#[test]
fn non_unicode_argument_does_not_panic() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempdir().unwrap();
    let bad = std::ffi::OsStr::from_bytes(b"/inexistant/caf\xe9");
    let out = Command::new(env!("CARGO_BIN_EXE_diaporama-cli"))
        .arg(bad)
        .arg("m.wav")
        .arg(dir.path().join("o.mp4"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("panicked"));
}

/// F-11 : Ctrl-C (SIGINT) annule le rendu proprement : code 1, message, ni sortie ni `.part`.
#[cfg(unix)]
#[test]
fn sigint_cancels_cleanly_without_leaving_part_file() {
    use std::io::Read;
    use std::process::Stdio;

    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    build_lightroom_export(&folder);
    let music = dir.path().join("musique.wav");
    write_sine_wav(&music, 120, 44_100);
    let out_dir = dir.path().join("sortie");
    std::fs::create_dir_all(&out_dir).unwrap();
    let output = out_dir.join("video.mp4");

    let mut child = Command::new(env!("CARGO_BIN_EXE_diaporama-cli"))
        .args([
            folder.to_str().unwrap(),
            music.to_str().unwrap(),
            output.to_str().unwrap(),
            "--preview",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let mut seen = Vec::new();
    let mut buf = [0u8; 256];
    // Attend le début du rendu, puis interrompt.
    while !String::from_utf8_lossy(&seen).contains("Rendu :") {
        let n = stderr.read(&mut buf).unwrap();
        assert!(
            n > 0,
            "le CLI s'est arrêté avant le rendu : {}",
            text(&seen)
        );
        seen.extend_from_slice(&buf[..n]);
    }
    let status = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let mut rest = Vec::new();
    stderr.read_to_end(&mut rest).unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(1), "{}", text(&rest));
    assert!(text(&rest).contains("annulé"), "{}", text(&rest));
    assert!(!output.exists());
    assert!(
        std::fs::read_dir(&out_dir).unwrap().next().is_none(),
        "dossier de sortie non vide : {:?}",
        std::fs::read_dir(&out_dir).unwrap().collect::<Vec<_>>()
    );
}

/// Test 2 de l'audit : catalogue SQLite réel (faux, créé ici) verrouillé en exclusif, comme par
/// Lightroom ouvert, dans le dossier source **et** comme victime désignée comme sortie. Après les
/// rendus et les refus : mêmes octets, `integrity_check = ok`, données intactes.
#[test]
fn locked_catalog_survives_rendering_and_refusals() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("export");
    build_lightroom_export(&folder);
    let music = dir.path().join("musique.wav");
    write_sine_wav(&music, 26, 44_100);
    let out_dir = dir.path().join("sortie");
    std::fs::create_dir_all(&out_dir).unwrap();

    let make_catalog = |path: &Path| {
        let conn = rusqlite::Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE Adobe_images(id INTEGER PRIMARY KEY, name TEXT);
             INSERT INTO Adobe_images(name) VALUES ('a'), ('b');",
        )
        .unwrap();
    };
    let in_source = folder.join("Test.lrcat");
    let victim = dir.path().join("Victime.lrcat");
    make_catalog(&in_source);
    make_catalog(&victim);
    let source_before = snapshot(&folder);
    let victim_before = std::fs::read(&victim).unwrap();

    // « Lightroom ouvert » : verrous exclusifs tenus pendant tous les rendus.
    let lock = |path: &Path| {
        let conn = rusqlite::Connection::open(path).unwrap();
        conn.execute_batch("BEGIN EXCLUSIVE").unwrap();
        conn
    };
    let held = [lock(&in_source), lock(&victim)];

    let output = out_dir.join("video.mp4");
    let out = run_preview(&folder, &music, &output, &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    for target in [&victim, &in_source] {
        for extra in [&[][..], &["--force"][..]] {
            let out = run_preview(&folder, &music, target, extra);
            assert_eq!(out.status.code(), Some(1), "{}", target.display());
        }
    }

    for conn in held {
        conn.execute_batch("ROLLBACK").unwrap();
        let check: String = conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(check, "ok");
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM Adobe_images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);
    }
    assert_eq!(snapshot(&folder), source_before);
    assert_eq!(std::fs::read(&victim).unwrap(), victim_before);
}
