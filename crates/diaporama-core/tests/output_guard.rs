//! Garde-fous de sortie du moteur et intégrité du dossier source (audit 2026-11-30 : E1, E2, E3,
//! M-1, M-2 ; tests 1, 3, 4, 8 du §8). Tout se passe dans des dossiers temporaires, avec des
//! fichiers générés (aucun média réel). Les tests qui lancent ffmpeg le disent et sont ignorés
//! sans ffmpeg.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::photos_fixtures::{encode_jpeg, write_file};
use diaporama_core::audio;
use diaporama_core::compose::Overlays;
use diaporama_core::photos::PhotoItem;
use diaporama_core::render::{self, FfmpegTools, Quality, RenderError, RenderJob};
use diaporama_core::timeline::{self, IntroSpec, OutroSpec, TimelineParams};
use image::{Rgb, RgbImage};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

const CATALOG_BYTES: &[u8] = b"SQLite format 3\0faux catalogue Lightroom pour les tests";

/// Dossier d'export synthétique : 3 JPEG, un faux catalogue, un `.lrdata`, un `.lrtemplate`, un
/// `.xmp`. Renvoie les photos.
fn make_export(folder: &Path) -> Vec<PhotoItem> {
    std::fs::create_dir_all(folder.join("Catalogue Previews.lrdata/ab")).unwrap();
    std::fs::write(folder.join("Catalogue.lrcat"), CATALOG_BYTES).unwrap();
    std::fs::write(folder.join("Catalogue.lrcat-wal"), b"journal").unwrap();
    std::fs::write(
        folder.join("Catalogue Previews.lrdata/ab/aperçu.lrprev"),
        b"apercu",
    )
    .unwrap();
    std::fs::write(folder.join("CPAL Diaporama.lrtemplate"), b"s = {}").unwrap();
    std::fs::write(folder.join("0001.xmp"), b"<x:xmpmeta/>").unwrap();
    (1..=3)
        .map(|i| {
            let img = RgbImage::from_pixel(640, 360, Rgb([40 * i as u8, 90, 200]));
            let path = folder.join(format!("{i:04}.jpg"));
            write_file(&path, &encode_jpeg(&img));
            PhotoItem {
                path,
                width: 640,
                height: 360,
                orientation: 1,
                taken: None,
                id: None,
                author: None,
                title: Some(format!("Photo {i}")),
            }
        })
        .collect()
}

/// Instantané récursif : chemin relatif → (type, taille, date de modification, contenu).
type Snapshot = BTreeMap<String, (&'static str, u64, std::time::SystemTime, Vec<u8>)>;

fn snapshot(root: &Path) -> Snapshot {
    fn walk(root: &Path, dir: &Path, out: &mut Snapshot) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if meta.is_dir() {
                out.insert(rel, ("dir", 0, meta.modified().unwrap(), Vec::new()));
                walk(root, &path, out);
            } else {
                out.insert(
                    rel,
                    (
                        "file",
                        meta.len(),
                        meta.modified().unwrap(),
                        std::fs::read(&path).unwrap(),
                    ),
                );
            }
        }
    }
    let mut out = Snapshot::new();
    walk(root, root, &mut out);
    out
}

fn ffmpeg_or_skip() -> Option<FfmpegTools> {
    match render::locate_ffmpeg(None) {
        Ok(tools) => Some(tools),
        Err(_) => {
            eprintln!("ffmpeg absent, test ignoré");
            None
        }
    }
}

/// Faux outils : suffisent aux refus, qui interviennent avant tout lancement d'ffmpeg.
fn fake_tools() -> FfmpegTools {
    FfmpegTools {
        ffmpeg: PathBuf::from("/nonexistent/ffmpeg"),
        ffprobe: PathBuf::from("/nonexistent/ffprobe"),
        version: "faux".into(),
    }
}

fn make_wav(tools: &FfmpegTools, path: &Path, seconds: u32, tags: &[(&str, &[u8])]) {
    let mut cmd = Command::new(&tools.ffmpeg);
    cmd.args([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
    ])
    .arg(format!(
        "sine=frequency=440:duration={seconds}:sample_rate=44100"
    ))
    .args(["-ac", "2"]);
    #[cfg(unix)]
    for (key, value) in tags {
        use std::os::unix::ffi::OsStrExt;
        let mut arg = std::ffi::OsString::from(format!("{key}="));
        arg.push(std::ffi::OsStr::from_bytes(value));
        cmd.arg("-metadata").arg(arg);
    }
    #[cfg(not(unix))]
    let _ = tags;
    let status = cmd.arg(path).status().expect("lancement d'ffmpeg");
    assert!(status.success());
}

fn job_for(music: &Path, photos: Vec<PhotoItem>, output: PathBuf) -> RenderJob {
    let info = audio::analyze(music, 10).expect("analyse de la musique de test");
    let params = TimelineParams::default();
    let tl = timeline::plan(info.slideshow_frames(30), photos.len(), &params).expect("plan");
    RenderJob {
        audio_path: music.to_path_buf(),
        audio_start: info.audible_start,
        audio_end: info.audible_end,
        audio_duration_s: info.audible_duration_s(),
        photos,
        timeline: tl,
        overlays: Overlays {
            slideshow_title: "Titre".into(),
            slideshow_author: "Auteur".into(),
            subtitle: String::new(),
            music_credit: None,
            end_text: "Merci".into(),
            background: Default::default(),
            show_photo_titles: true,
            photo_title_corner: Default::default(),
        },
        intro: IntroSpec::default(),
        outro: OutroSpec::default(),
        quality: Quality::Preview,
        output,
    }
}

/// Un job minimal pour les refus (rien n'est lu ni écrit : le refus précède tout).
fn refusal_job(music: &Path, photos: Vec<PhotoItem>, output: PathBuf) -> RenderJob {
    let params = TimelineParams::default();
    let tl = timeline::plan(30 * 60, photos.len(), &params).unwrap();
    RenderJob {
        audio_path: music.to_path_buf(),
        audio_start: 0,
        audio_end: 0,
        audio_duration_s: 60.0,
        photos,
        timeline: tl,
        overlays: Overlays {
            slideshow_title: "T".into(),
            slideshow_author: "A".into(),
            subtitle: String::new(),
            music_credit: None,
            end_text: String::new(),
            background: Default::default(),
            show_photo_titles: false,
            photo_title_corner: Default::default(),
        },
        intro: IntroSpec::default(),
        outro: OutroSpec::default(),
        quality: Quality::Preview,
        output,
    }
}

/// Test 3 de l'audit (E1) : un cas par cible ; le fichier visé reste identique.
#[test]
fn engine_refuses_dangerous_outputs_and_leaves_every_file_untouched() {
    let dir = tempdir().unwrap();
    let export = dir.path().join("Export");
    let photos = make_export(&export);
    let music = dir.path().join("musique.mp3");
    std::fs::write(&music, b"ID3 faux mp3").unwrap();
    let victim_dir = dir.path().join("Victime");
    std::fs::create_dir_all(&victim_dir).unwrap();
    std::fs::write(victim_dir.join("Test.lrcat"), CATALOG_BYTES).unwrap();
    std::fs::write(victim_dir.join("Test.mp4"), CATALOG_BYTES).unwrap();
    let outside = dir.path().join("sortie");
    std::fs::create_dir_all(&outside).unwrap();

    let before = snapshot(dir.path());
    let cases: Vec<(&str, PathBuf)> = vec![
        ("catalogue existant (.lrcat)", victim_dir.join("Test.lrcat")),
        (
            "cible existante qui n'est pas un MP4",
            victim_dir.join("Test.mp4"),
        ),
        ("JPEG du dossier source", photos[0].path.clone()),
        ("musique", music.clone()),
        ("sous le dossier source", export.join("video.mp4")),
        (
            "sous-dossier du source via ..",
            export.join("x/../y/video.mp4"),
        ),
        (
            "catalogue du dossier source",
            export.join("Catalogue.lrcat"),
        ),
        ("extension .jpg", outside.join("video.jpg")),
        ("extension .xmp", outside.join("video.xmp")),
        ("extension .mov", outside.join("video.mov")),
    ];
    for (label, output) in cases {
        let job = refusal_job(&music, photos.clone(), output);
        let err = render::render(&fake_tools(), &job, &|_| {}, &CancellationToken::new())
            .expect_err(label);
        assert!(
            matches!(err, RenderError::OutputRefused(_)),
            "{label} : {err:?}"
        );
        assert_eq!(
            snapshot(dir.path()),
            before,
            "{label} : l'arborescence a changé"
        );
    }
}

/// Même refus quand la musique est dans le dossier source et que la sortie la vise.
#[test]
fn engine_refuses_a_music_file_living_in_the_source_folder() {
    let dir = tempdir().unwrap();
    let export = dir.path().join("Export");
    let photos = make_export(&export);
    let music = export.join("fond.mp4");
    std::fs::write(&music, b"\0\0\0\x18ftypisom").unwrap();
    let before = snapshot(dir.path());
    let job = refusal_job(&music, photos, music.clone());
    let err = render::render(&fake_tools(), &job, &|_| {}, &CancellationToken::new()).unwrap_err();
    assert!(matches!(err, RenderError::OutputRefused(_)), "{err:?}");
    assert_eq!(snapshot(dir.path()), before);
}

/// Test 1 de l'audit : après rendu réussi, annulation et refus, le dossier source (faux `.lrcat`,
/// `.lrdata`, `.lrtemplate`, `.xmp`, JPEG) est identique à l'octet et à la date près. Test 4 :
/// les `.part` d'autrui du dossier de sortie survivent. (ffmpeg requis.)
#[test]
fn source_folder_is_untouched_by_render_cancel_and_refusal() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let dir = tempdir().unwrap();
    let export = dir.path().join("Export");
    let photos = make_export(&export);
    let music = dir.path().join("musique.wav");
    make_wav(&tools, &music, 14, &[]);
    let out_dir = dir.path().join("sortie");
    std::fs::create_dir_all(&out_dir).unwrap();
    let foreign = [
        out_dir.join("archive.zip.part"),
        out_dir.join("autre.mp4.part"),
        out_dir.join("autre.mp4.cpal-part"),
    ];
    for f in &foreign {
        std::fs::write(f, b"d'autrui").unwrap();
    }

    let source_before = snapshot(&export);

    // Rendu réussi.
    let output = out_dir.join("video.mp4");
    let job = job_for(&music, photos.clone(), output.clone());
    render::render(&tools, &job, &|_| {}, &CancellationToken::new()).expect("rendu");
    assert!(output.exists());
    assert!(!render::part_path(&output).exists());
    assert_eq!(snapshot(&export), source_before, "après rendu réussi");

    // Remplacement d'une vidéo existante (MP4) : accepté, atomique.
    render::render(&tools, &job, &|_| {}, &CancellationToken::new()).expect("second rendu");
    assert_eq!(snapshot(&export), source_before, "après remplacement");

    // Annulation immédiate.
    let cancel = CancellationToken::new();
    cancel.cancel();
    let err = render::render(&tools, &job, &|_| {}, &cancel).unwrap_err();
    assert!(matches!(err, RenderError::Cancelled), "{err:?}");
    assert!(!render::part_path(&output).exists());
    assert_eq!(snapshot(&export), source_before, "après annulation");

    // Refus (sortie dans le dossier source).
    let bad = job_for(&music, photos, export.join("video.mp4"));
    assert!(render::render(&tools, &bad, &|_| {}, &CancellationToken::new()).is_err());
    assert_eq!(snapshot(&export), source_before, "après refus");

    // `.part` d'autrui intacts, nom exact : rien n'a été nettoyé par motif.
    for f in &foreign {
        assert_eq!(std::fs::read(f).unwrap(), b"d'autrui", "{}", f.display());
    }
}

/// Test 8 (E3) : une musique dont les étiquettes ne sont pas de l'UTF-8 (Latin-1) se rend.
/// (ffmpeg requis ; octets non UTF-8 en argument : Unix seulement.)
#[cfg(unix)]
#[test]
fn music_with_latin1_tags_renders() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let dir = tempdir().unwrap();
    let music = dir.path().join("latin1.wav");
    make_wav(
        &tools,
        &music,
        14,
        &[
            ("title", b"Caf\xe9 cr\xe8me \xe0 la fran\xe7aise"),
            ("artist", b"Ren\xe9 \xc9mile"),
            ("comment", b"\xff\xfe\xfd octets invalides"),
        ],
    );
    let bytes = std::fs::read(&music).unwrap();
    assert!(
        bytes.windows(5).any(|w| w == b"Caf\xe9 "),
        "la fixture doit contenir une étiquette Latin-1 brute"
    );

    let export = dir.path().join("Export");
    let photos = make_export(&export);
    let output = dir.path().join("sortie/video.mp4");
    let job = job_for(&music, photos, output.clone());
    let report = render::render(&tools, &job, &|_| {}, &CancellationToken::new())
        .expect("le rendu doit réussir malgré les étiquettes Latin-1");
    assert!(output.exists());
    assert!(report.video_frames > 0);
}

/// M-2 : la vérification d'énergie voit une musique coupée (silence comblé par `apad`) et laisse
/// passer un rendu correct. (ffmpeg requis.)
#[test]
fn energy_check_detects_truncated_music_and_accepts_a_good_render() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let dir = tempdir().unwrap();
    let export = dir.path().join("Export");
    let photos = make_export(&export);
    let music = dir.path().join("musique.wav");
    make_wav(&tools, &music, 14, &[]);
    let output = dir.path().join("sortie/video.mp4");
    let job = job_for(&music, photos, output.clone());
    render::render(&tools, &job, &|_| {}, &CancellationToken::new()).expect("rendu");

    let intro = job.intro.total_s() as f64;
    let audible = job.audio_duration_s;
    render::verify_audible_energy(&tools, &output, intro, audible).expect("rendu correct");

    // Si la musique attendue était plus longue que celle présente (4 s de plus), la fin de la
    // plage serait du silence comblé : l'erreur doit le dire.
    let err = render::verify_audible_energy(&tools, &output, intro, audible + 4.0).unwrap_err();
    assert!(
        matches!(&err, RenderError::Verification(m) if m.contains("coupée")),
        "{err:?}"
    );
}
