//! Parcours complet de la couche des commandes (`Backend`), sans fenêtre : ouvrir un dossier,
//! saisir l'auteur, retoucher les photos, choisir une musique, produire un aperçu MP4 et le
//! vérifier avec ffprobe. Demande ffmpeg et ffprobe (comme les tests du CLI).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use cpal_diaporama_app::paths::Paths;
use cpal_diaporama_app::state::{Backend, JobKind};
use cpal_diaporama_app::views::{JobState, ProgressEvent};
use diaporama_core::project::{self, Slideshow};

#[path = "../../../crates/diaporama-core/tests/common/lightroom_export.rs"]
mod lightroom_export;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Dossier d'export synthétique : JPEG numérotés `0001.jpg`…, de tailles variées.
fn make_export(root: &Path, count: u32) -> PathBuf {
    let dir = root.join("Sortie d'automne");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 1..=count {
        let (w, h) = if i % 2 == 0 { (640, 400) } else { (400, 640) };
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([
                (x * 255 / w) as u8,
                (y * 255 / h) as u8,
                (i * 40 % 256) as u8,
            ])
        });
        img.save_with_format(dir.join(format!("{i:04}.jpg")), image::ImageFormat::Jpeg)
            .unwrap();
    }
    std::fs::write(dir.join("notes.txt"), "ignoré").unwrap();
    dir
}

fn make_wav(path: &Path, seconds: u32) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!(
            "sine=frequency=440:duration={seconds}:sample_rate=44100"
        ))
        .args(["-c:a", "pcm_s16le"])
        .arg(path)
        .status()
        .expect("ffmpeg requis");
    assert!(status.success());
}

fn ffprobe(path: &Path) -> serde_json::Value {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,width,height,nb_frames:format=duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .expect("ffprobe requis");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn backend(root: &Path) -> Arc<Backend> {
    Arc::new(Backend::new(Paths::new(
        root.join("data"),
        root.join("cache"),
    )))
}

/// Lance un rendu et attend l'événement final.
fn render(backend: &Arc<Backend>, kind: JobKind, output: Option<&str>) -> ProgressEvent {
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let emit: Arc<dyn Fn(ProgressEvent) + Send + Sync> = Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    });
    backend.start_render(kind, output, emit).expect("lancement");
    loop {
        let event = rx
            .recv_timeout(Duration::from_secs(300))
            .expect("rendu trop long");
        if event.state != JobState::Running {
            return event;
        }
    }
}

fn full_flow(folder: &Path, expect_photos: usize) {
    let root = tempfile::tempdir().unwrap();
    let b = backend(root.path());
    assert!(
        b.app_info(None).ffmpeg_error.is_none(),
        "ffmpeg requis pour ce test"
    );

    // Ouverture : lecture du dossier, projet créé, rien écrit dans le dossier source.
    let before: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    let view = b.open_project(&folder.to_string_lossy()).unwrap();
    assert_eq!(view.photos.len(), expect_photos);
    assert!(view.photos.iter().all(|p| p.width > 0 && p.height > 0));
    assert!(
        !view.slideshow.title.is_empty(),
        "titre proposé : nom du dossier"
    );
    let after: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(before.len(), after.len());
    assert!(
        b.preview_title_page()
            .unwrap()
            .starts_with("data:image/jpeg;base64,")
    );

    // Sans auteur : bloquant, message en français.
    let slideshow = Slideshow {
        title: view.slideshow.title.clone(),
        author: String::new(),
        subtitle: String::new(),
    };
    b.set_slideshow(&slideshow, true).unwrap();
    let wav = root.path().join("musique.wav");
    make_wav(&wav, 26);
    b.choose_music(&wav.to_string_lossy()).unwrap();
    let err = b
        .start_render(JobKind::Preview, None, Arc::new(|_| {}))
        .unwrap_err();
    assert!(err.contains("auteur"), "{err}");
    assert!(!b.is_rendering());

    // Auteur saisi, photos retouchées.
    b.set_slideshow(
        &Slideshow {
            author: "Hélène Tremblay".into(),
            ..slideshow
        },
        true,
    )
    .unwrap();
    let files: Vec<String> = view.photos.iter().map(|p| p.file.clone()).collect();
    b.set_photo_title(&files[0], "  Brume sur le lac  ")
        .unwrap();
    b.exclude(&files[1], true).unwrap();
    let mut order: Vec<String> = files.iter().filter(|f| **f != files[1]).cloned().collect();
    order.reverse();
    b.reorder(&order).unwrap();
    let thumb = b.thumbnail(&files[0], 320).unwrap();
    assert!(thumb.starts_with("data:image/jpeg;base64,"));
    assert!(root.path().join("cache/thumbs").is_dir());
    assert!(
        b.preview_photo(0)
            .unwrap()
            .starts_with("data:image/jpeg;base64,")
    );
    assert!(b.thumbnail("../x.jpg", 320).is_err());

    // Le projet est enregistré à chaque modification.
    let saved = project::load_file(
        &project::project_dir(&root.path().join("data"), folder).join("project.json"),
    )
    .unwrap();
    assert_eq!(saved.slideshow.author, "Hélène Tremblay");
    assert_eq!(
        saved
            .photos
            .iter()
            .find(|p| p.file == files[0])
            .unwrap()
            .title
            .as_deref(),
        Some("Brume sur le lac")
    );
    assert!(
        saved
            .photos
            .iter()
            .find(|p| p.file == files[1])
            .unwrap()
            .excluded
    );
    assert_eq!(saved.included().next().unwrap().file, order[0]);
    assert_eq!(saved.music.as_ref().unwrap().path, wav.to_string_lossy());

    // Aperçu MP4 540p, vérifié avec ffprobe.
    b.set_music_tags("Sinus", "Générateur", true).unwrap();
    let event = render(&b, JobKind::Preview, None);
    assert_eq!(event.state, JobState::Done, "{:?}", event.message);
    let output = PathBuf::from(event.output.clone().unwrap());
    assert!(output.starts_with(root.path().join("cache/previews")));
    let probe = ffprobe(&output);
    let streams = probe["streams"].as_array().unwrap();
    let video = streams.iter().find(|s| s["codec_type"] == "video").unwrap();
    assert_eq!(
        (video["width"].as_u64(), video["height"].as_u64()),
        (Some(960), Some(540))
    );
    assert!(streams.iter().any(|s| s["codec_type"] == "audio"));
    let duration: f64 = probe["format"]["duration"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    // 10 s d'ouverture + 26 s de musique + clôture avec crédit.
    assert!((36.0..50.0).contains(&duration), "durée {duration}");
    assert!((event.duration_s.unwrap() - duration).abs() < 0.5);
    assert!(b.check_openable(&output.to_string_lossy()).is_ok());
    assert!(b.check_openable(&wav.to_string_lossy()).is_err());

    // Création finale refusée dans le dossier source, acceptée ailleurs (1080p).
    let inside = folder.join("video.mp4");
    assert!(
        b.start_render(
            JobKind::Video,
            Some(&inside.to_string_lossy()),
            Arc::new(|_| {})
        )
        .is_err()
    );
    assert!(!inside.exists());
    let out_dir = root.path().join("Vidéos");
    std::fs::create_dir_all(&out_dir).unwrap();
    let target = out_dir.join("sortie");
    let event = render(&b, JobKind::Video, Some(&target.to_string_lossy()));
    assert_eq!(event.state, JobState::Done, "{:?}", event.message);
    let final_path = out_dir.join("sortie.mp4");
    assert!(final_path.is_file() && !out_dir.join("sortie.mp4.cpal-part").exists());
    assert_eq!(
        event.size_bytes,
        Some(std::fs::metadata(&final_path).unwrap().len())
    );
    let video = &ffprobe(&final_path)["streams"][0];
    assert_eq!(video["width"], 1920);
    assert_eq!(b.app_info(None).videos_dir, out_dir.to_string_lossy());

    // Réouverture dans une nouvelle session : tout est retrouvé.
    let b2 = backend(root.path());
    let recents = b2.recent_projects();
    assert_eq!(recents.len(), 1);
    assert_eq!(recents[0].photo_count, expect_photos - 1);
    let again = b2.open_project(&folder.to_string_lossy()).unwrap();
    assert_eq!(again.slideshow.author, "Hélène Tremblay");
    assert!(again.author_confirmed);
    assert!(
        again
            .photos
            .iter()
            .find(|p| p.file == files[1])
            .unwrap()
            .excluded
    );
    let music = again.music.expect("musique du projet");
    assert!(music.tags_confirmed);
    assert_eq!(music.title.as_deref(), Some("Sinus"));
    assert!(music.playback_path.is_some());
}

#[test]
fn full_flow_on_synthetic_export() {
    let root = tempfile::tempdir().unwrap();
    full_flow(&make_export(root.path(), 6), 6);
}

/// Vrais exports Lightroom, locaux seulement (dossier ignoré par git) : sauté s'il est absent.
#[test]
fn full_flow_on_local_lightroom_export() {
    let folder = repo_root().join("fixtures/exports/Diaporama");
    if !folder.is_dir() {
        eprintln!("fixtures/exports/Diaporama absent : test sauté");
        return;
    }
    let count = std::fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("jpg"))
        })
        .count();
    // L'auteur est écrasé par le test : seuls les parcours comptent ici.
    full_flow(&folder, count);
}

#[test]
fn short_music_is_refused_with_the_e4_message() {
    let root = tempfile::tempdir().unwrap();
    let folder = make_export(root.path(), 8);
    let b = backend(root.path());
    b.open_project(&folder.to_string_lossy()).unwrap();
    b.set_slideshow(
        &Slideshow {
            title: "T".into(),
            author: "A".into(),
            subtitle: String::new(),
        },
        true,
    )
    .unwrap();
    let fixture = repo_root().join("crates/diaporama-core/tests/fixtures/audio/tags_complets.mp3");
    let music = b.choose_music(&fixture.to_string_lossy()).unwrap();
    // Étiquettes proposées, mais pas confirmées d'office.
    assert!(music.title.is_some() && music.artist.is_some());
    assert!(!music.tags_confirmed);
    let err = b
        .start_render(JobKind::Preview, None, Arc::new(|_| {}))
        .unwrap_err();
    assert!(
        err.contains("Musique trop courte") && err.contains("8 photos"),
        "{err}"
    );
    assert!(!b.is_rendering());
}

/// Page de fin (D-38) et fond (D-39) : réglages enregistrés dans le projet, aperçus du moteur,
/// et un nouveau projet repart en fond blanc avec la page de fin activée.
#[test]
fn end_page_and_background_settings_flow() {
    use diaporama_core::compose::Background;

    let root = tempfile::tempdir().unwrap();
    let folder = make_export(root.path(), 6);
    let b = backend(root.path());
    let view = b.open_project(&folder.to_string_lossy()).unwrap();
    let p = &view.presentation;
    assert_eq!(p.background, Background::White);
    assert!(p.end_page.enabled);
    assert_eq!(p.end_page.text, "Merci de votre attention");

    // Texte par défaut : page de fin affichée, sans crédit (musique pas encore confirmée).
    let url = |s: Option<String>| s.map(|u| u.starts_with("data:image/jpeg;base64,"));
    assert_eq!(url(b.preview_end_page().unwrap()), Some(true));
    let white_title = b.preview_title_page().unwrap();

    // Fond noir, texte sur 4 lignes : borné à 3 ; la page titre change.
    let mut pres = view.presentation.clone();
    pres.background = Background::Black;
    pres.end_page.text = "Un\nDeux\nTrois\nQuatre".into();
    b.set_presentation(&pres).unwrap();
    assert_ne!(b.preview_title_page().unwrap(), white_title);
    let saved_path = project::project_dir(&root.path().join("data"), &folder).join("project.json");
    let saved = project::load_file(&saved_path).unwrap();
    assert_eq!(saved.presentation.background, Background::Black);
    assert_eq!(saved.presentation.end_page.text, "Un\nDeux\nTrois");

    // Désactivée, ou activée sans texte ni crédit : rien à montrer.
    pres.end_page.enabled = false;
    b.set_presentation(&pres).unwrap();
    assert_eq!(b.preview_end_page().unwrap(), None);
    pres.end_page.enabled = true;
    pres.end_page.text = "  ".into();
    b.set_presentation(&pres).unwrap();
    assert_eq!(b.preview_end_page().unwrap(), None);

    // Crédit musical seul : seulement une fois confirmé.
    let fixture = repo_root().join("crates/diaporama-core/tests/fixtures/audio/tags_complets.mp3");
    b.choose_music(&fixture.to_string_lossy()).unwrap();
    assert_eq!(b.preview_end_page().unwrap(), None);
    b.set_music_tags("Titre", "", true).unwrap();
    assert_eq!(url(b.preview_end_page().unwrap()), Some(true));
    let saved = project::load_file(&saved_path).unwrap();
    assert_eq!(saved.music_credit().as_deref(), Some("Musique : Titre"));
    assert!(saved.has_end_page());

    // Un autre dossier : nouveau projet en fond blanc, page de fin activée.
    let other_root = tempfile::tempdir().unwrap();
    let other = make_export(other_root.path(), 5);
    let fresh = b.open_project(&other.to_string_lossy()).unwrap();
    assert_eq!(fresh.presentation.background, Background::White);
    assert!(fresh.presentation.end_page.enabled);
    assert_eq!(fresh.presentation.end_page.text, "Merci de votre attention");

    // Réouverture du premier projet dans une nouvelle session : réglages retrouvés.
    let b2 = backend(root.path());
    let again = b2.open_project(&folder.to_string_lossy()).unwrap();
    assert_eq!(again.presentation.background, Background::Black);
    assert!(again.presentation.end_page.enabled);
}

#[test]
fn errors_for_bad_input_are_french() {
    let root = tempfile::tempdir().unwrap();
    let b = backend(root.path());
    assert!(
        b.set_photo_title("0001.jpg", "x")
            .unwrap_err()
            .contains("dossier")
    );
    assert!(
        b.start_render(JobKind::Preview, None, Arc::new(|_| {}))
            .is_err()
    );
    assert!(
        b.open_project("/n/existe/pas")
            .unwrap_err()
            .contains("n'est pas un dossier")
    );
    let empty = root.path().join("vide");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(
        b.open_project(&empty.to_string_lossy())
            .unwrap_err()
            .contains("aucune photo JPEG")
    );
    let fake = root.path().join("faux.mp3");
    std::fs::write(&fake, b"pas de la musique").unwrap();
    assert!(
        b.choose_music(&fake.to_string_lossy())
            .unwrap_err()
            .contains("audio")
    );
    assert!(b.choose_music("/n/existe/pas.mp3").is_err());
}

#[test]
fn cancel_removes_partial_file() {
    let root = tempfile::tempdir().unwrap();
    let folder = make_export(root.path(), 6);
    let b = backend(root.path());
    b.open_project(&folder.to_string_lossy()).unwrap();
    b.set_slideshow(
        &Slideshow {
            title: "T".into(),
            author: "A".into(),
            subtitle: String::new(),
        },
        true,
    )
    .unwrap();
    let wav = root.path().join("m.wav");
    make_wav(&wav, 60);
    b.choose_music(&wav.to_string_lossy()).unwrap();
    let out_dir = root.path().join("out");
    std::fs::create_dir_all(&out_dir).unwrap();

    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let emit: Arc<dyn Fn(ProgressEvent) + Send + Sync> = Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    });
    b.start_render(
        JobKind::Video,
        Some(&out_dir.join("v.mp4").to_string_lossy()),
        emit,
    )
    .unwrap();
    // Un second rendu en même temps est refusé.
    assert!(
        b.start_render(JobKind::Preview, None, Arc::new(|_| {}))
            .unwrap_err()
            .contains("en cours")
    );
    b.cancel_render();
    loop {
        let e = rx.recv_timeout(Duration::from_secs(60)).unwrap();
        match e.state {
            JobState::Running => continue,
            state => {
                assert_eq!(state, JobState::Cancelled, "{:?}", e.message);
                break;
            }
        }
    }
    assert_eq!(std::fs::read_dir(&out_dir).unwrap().count(), 0);
}

// --- Cas limites : chaque refus est un message clair en français, sans rendu bloqué ---------------

/// Backend avec un dossier de `count` photos, l'auteur confirmé et une musique de 60 s.
fn ready(root: &Path, count: u32) -> (Arc<Backend>, PathBuf) {
    let folder = make_export(root, count);
    let b = backend(root);
    b.open_project(&folder.to_string_lossy()).unwrap();
    b.set_slideshow(
        &Slideshow {
            title: "T".into(),
            author: "A".into(),
            subtitle: String::new(),
        },
        true,
    )
    .unwrap();
    let wav = root.join("m.wav");
    make_wav(&wav, 60);
    b.choose_music(&wav.to_string_lossy()).unwrap();
    (b, folder)
}

fn refused(b: &Arc<Backend>, kind: JobKind, output: Option<&str>) -> String {
    let err = b
        .start_render(kind, output, Arc::new(|_| {}))
        .expect_err("le rendu aurait dû être refusé");
    assert!(!b.is_rendering(), "état bloqué après le refus : {err}");
    err
}

#[test]
fn photo_gone_before_render_is_refused_by_name() {
    let root = tempfile::tempdir().unwrap();
    let (b, folder) = ready(root.path(), 6);
    std::fs::remove_file(folder.join("0003.jpg")).unwrap();
    let err = refused(&b, JobKind::Preview, None);
    assert!(err.contains("0003.jpg") && err.contains("disparu"), "{err}");
}

#[test]
fn corrupt_photo_is_refused_by_name() {
    let root = tempfile::tempdir().unwrap();
    let (b, folder) = ready(root.path(), 6);
    std::fs::write(folder.join("0002.jpg"), b"pas une image").unwrap();
    let err = refused(&b, JobKind::Preview, None);
    assert!(
        err.contains("0002.jpg") && err.contains("illisible"),
        "{err}"
    );
}

#[test]
fn folder_gone_before_render_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (b, folder) = ready(root.path(), 6);
    std::fs::rename(&folder, root.path().join("renommé")).unwrap();
    let err = refused(&b, JobKind::Preview, None);
    assert!(err.contains("dossier d'images est introuvable"), "{err}");
}

#[test]
fn music_gone_before_render_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (b, _folder) = ready(root.path(), 6);
    std::fs::remove_file(root.path().join("m.wav")).unwrap();
    let err = refused(&b, JobKind::Preview, None);
    assert!(err.contains("musique est introuvable"), "{err}");
}

#[test]
fn unwritable_or_missing_output_folder_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (b, folder) = ready(root.path(), 6);
    let missing = root.path().join("absent").join("v.mp4");
    let err = refused(&b, JobKind::Video, Some(&missing.to_string_lossy()));
    assert!(err.contains("n'existe pas"), "{err}");

    let inside = folder.join("v.mp4");
    let err = refused(&b, JobKind::Video, Some(&inside.to_string_lossy()));
    assert!(err.contains("hors du dossier d'images"), "{err}");

    let err = refused(&b, JobKind::Video, None);
    assert!(err.contains("Choisissez où enregistrer"), "{err}");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = root.path().join("verrouillé");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        // En tant que root, le dossier reste inscriptible : rien à vérifier.
        if std::fs::File::create(locked.join(".essai")).is_err() {
            let err = refused(
                &b,
                JobKind::Video,
                Some(&locked.join("v.mp4").to_string_lossy()),
            );
            assert!(err.contains("accessible en écriture"), "{err}");
        }
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn more_than_2000_photos_is_refused_clearly() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("énorme");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 1..=2001 {
        std::fs::write(dir.join(format!("{i:04}.jpg")), b"x").unwrap();
    }
    let b = backend(root.path());
    let err = b.open_project(&dir.to_string_lossy()).unwrap_err();
    assert!(err.contains("2000") && err.contains("limite"), "{err}");
}

#[test]
fn missing_ffmpeg_is_explained_and_does_not_block() {
    let root = tempfile::tempdir().unwrap();
    let folder = make_export(root.path(), 6);
    let b = Arc::new(Backend::with_parts(
        Paths::new(root.path().join("data"), root.path().join("cache")),
        Default::default(),
        Err(
            "ffmpeg est introuvable ou incomplet (libx264 requis). Réinstallez CPAL Diaporama."
                .into(),
        ),
    ));
    assert!(b.app_info(None).ffmpeg_error.is_some());
    b.open_project(&folder.to_string_lossy()).unwrap();
    let err = refused(&b, JobKind::Preview, None);
    assert!(
        err.contains("ffmpeg") && err.contains("introuvable"),
        "{err}"
    );
}

#[test]
fn unreadable_music_is_refused_and_keeps_the_previous_one() {
    let root = tempfile::tempdir().unwrap();
    let (b, _folder) = ready(root.path(), 6);
    let before = b.music_info().unwrap();
    let bad = root.path().join("corrompu.mp3");
    std::fs::write(&bad, vec![0u8; 4096]).unwrap();
    let err = b.choose_music(&bad.to_string_lossy()).unwrap_err();
    assert!(!err.is_empty() && !err.contains("panicked"), "{err}");
    assert_eq!(b.music_info().unwrap().path, before.path);
    let other = root.path().join("notes.txt");
    std::fs::write(&other, b"x").unwrap();
    let err = b.choose_music(&other.to_string_lossy()).unwrap_err();
    assert!(err.contains("pris en charge"), "{err}");
}

#[test]
fn render_state_is_clean_after_a_refusal() {
    // Après un refus, un rendu valide repart aussitôt (aucun verrou resté pris).
    let root = tempfile::tempdir().unwrap();
    let (b, folder) = ready(root.path(), 6);
    let gone = folder.join("0003.jpg");
    let bytes = std::fs::read(&gone).unwrap();
    std::fs::remove_file(&gone).unwrap();
    refused(&b, JobKind::Preview, None);
    std::fs::write(&gone, bytes).unwrap();
    let done = render(&b, JobKind::Preview, None);
    assert_eq!(done.state, JobState::Done, "{:?}", done.message);
}

// --- Audit : journal du fichier de travail (E2), garde RAII (M-16), réglages (F-5), etc. -----------

fn start(b: &Arc<Backend>, kind: JobKind, output: Option<&str>) -> mpsc::Receiver<ProgressEvent> {
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let emit: Arc<dyn Fn(ProgressEvent) + Send + Sync> = Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    });
    b.start_render(kind, output, emit).expect("lancement");
    rx
}

fn last_event(rx: &mpsc::Receiver<ProgressEvent>) -> ProgressEvent {
    loop {
        let e = rx.recv_timeout(Duration::from_secs(120)).unwrap();
        if e.state != JobState::Running {
            return e;
        }
    }
}

/// E2 : le chemin exact du `.cpal-part` est journalisé avant ffmpeg, puis effacé en fin de rendu ;
/// au lancement suivant, seul ce chemin est supprimé (un `autre.zip.part` survit).
#[test]
fn part_file_is_journaled_then_only_that_path_is_cleaned() {
    let root = tempfile::tempdir().unwrap();
    let (b, _folder) = ready(root.path(), 6);
    let out_dir = root.path().join("out");
    std::fs::create_dir_all(&out_dir).unwrap();
    let journal = root.path().join("data").join("active-render.json");

    let rx = start(
        &b,
        JobKind::Video,
        Some(&out_dir.join("v.mp4").to_string_lossy()),
    );
    let text = std::fs::read_to_string(&journal).expect("journal écrit avant ffmpeg");
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        Path::new(value["part"].as_str().unwrap()),
        out_dir.join("v.mp4.cpal-part")
    );
    b.cancel_render();
    assert_eq!(last_event(&rx).state, JobState::Cancelled);
    assert!(!journal.exists(), "entrée effacée après l'annulation");

    // Succès : entrée effacée aussi.
    let done = render(
        &b,
        JobKind::Video,
        Some(&out_dir.join("w.mp4").to_string_lossy()),
    );
    assert_eq!(done.state, JobState::Done, "{:?}", done.message);
    assert!(!journal.exists());

    // Crash simulé : journal + fichier de travail + fichiers d'autrui dans le même dossier.
    let own = out_dir.join("crash.mp4.cpal-part");
    let other_render = out_dir.join("autre.mp4.cpal-part");
    let foreign = out_dir.join("autre.zip.part");
    for p in [&own, &other_render, &foreign] {
        std::fs::write(p, b"x").unwrap();
    }
    std::fs::write(
        &journal,
        serde_json::json!({ "part": own.to_string_lossy() }).to_string(),
    )
    .unwrap();
    let b2 = backend(root.path());
    b2.startup_cleanup();
    assert!(!own.exists());
    assert!(other_render.exists() && foreign.exists());
    assert!(!journal.exists());
}

/// M-16 : la garde libère l'indicateur même si la préparation panique ; une annulation pendant la
/// préparation n'est pas perdue.
#[test]
fn render_slot_is_released_on_panic_and_keeps_early_cancel() {
    let root = tempfile::tempdir().unwrap();
    let b = backend(root.path());
    let b2 = Arc::clone(&b);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _slot = b2.acquire_slot().unwrap();
        assert!(b2.is_rendering());
        panic!("panique simulée pendant la préparation");
    }));
    assert!(result.is_err());
    assert!(!b.is_rendering(), "indicateur resté bloqué");

    let slot = b.acquire_slot().unwrap();
    assert!(b.acquire_slot().err().unwrap().contains("en cours"));
    b.cancel_render();
    assert!(slot.token.is_cancelled(), "annulation perdue");
    drop(slot);
    assert!(!b.is_rendering());
}

/// M-9 : un aperçu lancé avant une modification du projet est signalé périmé.
#[test]
fn preview_finished_after_an_edit_is_stale() {
    let root = tempfile::tempdir().unwrap();
    let (b, _folder) = ready(root.path(), 6);
    let rx = start(&b, JobKind::Preview, None);
    b.set_photo_title("0001.jpg", "Modifié pendant l'aperçu")
        .unwrap();
    let e = last_event(&rx);
    assert_eq!(e.state, JobState::Done, "{:?}", e.message);
    assert!(e.stale);
    let fresh = render(&b, JobKind::Preview, None);
    assert!(!fresh.stale);
}

/// F-5 : des réglages illisibles ne sont jamais remplacés par les valeurs par défaut.
#[cfg(unix)]
#[test]
fn unreadable_settings_are_never_overwritten() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    let folder = make_export(root.path(), 3);
    let data = root.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let file = data.join("settings.json");
    let original = r#"{"schema_version":1,"subtitle_template":"Perso {annee}","ffmpeg_path":""}"#;
    std::fs::write(&file, original).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read_to_string(&file).is_ok() {
        // Exécuté en super-utilisateur : le fichier reste lisible, rien à tester.
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        return;
    }
    let b = backend(root.path());
    b.open_project(&folder.to_string_lossy()).unwrap();
    b.set_presentation(&b.project_view().unwrap().presentation)
        .unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), original);

    // Une fois lisibles, les réglages sont relus puis enregistrés normalement.
    b.set_presentation(&b.project_view().unwrap().presentation)
        .unwrap();
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains("Perso {annee}") && saved.contains("show_photo_titles"));
}

/// M-8 : des ouvertures simultanées sont traitées une à une ; la session et le dernier dossier
/// enregistré restent cohérents.
#[test]
fn concurrent_opens_end_on_one_consistent_project() {
    let root = tempfile::tempdir().unwrap();
    let a = make_export(root.path(), 3);
    let other = root.path().join("Autre");
    std::fs::create_dir_all(&other).unwrap();
    image::RgbImage::new(64, 40)
        .save_with_format(other.join("0001.jpg"), image::ImageFormat::Jpeg)
        .unwrap();
    let b = backend(root.path());
    let handles: Vec<_> = [a.clone(), other.clone(), a.clone(), other.clone()]
        .into_iter()
        .map(|f| {
            let b = Arc::clone(&b);
            std::thread::spawn(move || b.open_project(&f.to_string_lossy()).unwrap())
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let view = b.project_view().unwrap();
    let last = b.app_info(None).last_source_folder.unwrap();
    assert_eq!(view.source_folder, last);
}

/// Invariant « dossier source intact » au niveau de la couche des commandes : faux catalogue,
/// dossier `.lrdata` et `.lrtemplate` voisins ; relecture, titres, ordre, aperçu, rendu final,
/// annulation et refus ne changent pas un octet (contenu, taille, date).
#[test]
fn source_folder_is_untouched_by_every_operation() {
    fn snapshot(root: &Path) -> Vec<(String, u64, std::time::SystemTime, Vec<u8>)> {
        fn walk(
            dir: &Path,
            root: &Path,
            out: &mut Vec<(String, u64, std::time::SystemTime, Vec<u8>)>,
        ) {
            let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                // fs::metadata, pas DirEntry::metadata : sous Windows, ce dernier lit l'index du
                // dossier parent, où NTFS met à jour la date d'un sous-dossier en différé (date
                // périmée au premier relevé, juste après la création de son contenu).
                let meta = std::fs::metadata(e.path()).unwrap();
                let rel = e
                    .path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if meta.is_dir() {
                    out.push((rel, 0, meta.modified().unwrap(), Vec::new()));
                    walk(&e.path(), root, out);
                } else {
                    out.push((
                        rel,
                        meta.len(),
                        meta.modified().unwrap(),
                        std::fs::read(e.path()).unwrap(),
                    ));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out
    }
    let root = tempfile::tempdir().unwrap();
    let (b, folder) = ready(root.path(), 6);
    std::fs::write(folder.join("Catalogue.lrcat"), b"SQLite format 3\0faux").unwrap();
    std::fs::create_dir_all(folder.join("Catalogue Previews.lrdata")).unwrap();
    std::fs::write(
        folder.join("Catalogue Previews.lrdata").join("p.lrprev"),
        b"p",
    )
    .unwrap();
    std::fs::write(folder.join("CPAL Diaporama.lrtemplate"), b"s = {}").unwrap();
    let before = snapshot(&folder);

    b.reread_folder().unwrap();
    b.set_photo_title("0002.jpg", "Titre").unwrap();
    b.exclude("0003.jpg", true).unwrap();
    let files: Vec<String> = b
        .project_view()
        .unwrap()
        .photos
        .iter()
        .filter(|p| !p.excluded)
        .map(|p| p.file.clone())
        .rev()
        .collect();
    b.reorder(&files).unwrap();
    b.preview_photo(0).unwrap();
    b.preview_title_page().unwrap();
    assert_eq!(render(&b, JobKind::Preview, None).state, JobState::Done);
    let out_dir = root.path().join("out");
    std::fs::create_dir_all(&out_dir).unwrap();
    let rx = start(
        &b,
        JobKind::Video,
        Some(&out_dir.join("v.mp4").to_string_lossy()),
    );
    b.cancel_render();
    last_event(&rx);
    let done = render(
        &b,
        JobKind::Video,
        Some(&out_dir.join("w.mp4").to_string_lossy()),
    );
    assert_eq!(done.state, JobState::Done, "{:?}", done.message);
    // Refus : sortie dans le dossier source, vers le catalogue.
    for bad in ["Catalogue.lrcat", "x.mp4"] {
        let _ = refused(
            &b,
            JobKind::Video,
            Some(&folder.join(bad).to_string_lossy()),
        );
    }
    b.clear_cache().unwrap();

    assert_eq!(snapshot(&folder), before);
}

// --- Niveau sonore du club (D-40) ------------------------------------------------------------------

/// Mesure de prévention de la musique, bilan sonore du rendu, puis « Vérifier le son de vidéos… »
/// sur la vidéo produite : étiquette lue, un verdict en une phrase, progression, chemins revalidés.
#[test]
fn club_sound_level_is_measured_reported_and_checkable() {
    let root = tempfile::tempdir().unwrap();
    let (b, _folder) = ready(root.path(), 3);

    let measured = b.measure_music().expect("mesure de la musique");
    assert!(measured.path.ends_with("m.wav"));
    assert!(
        measured.source.is_some() && measured.gain.is_some(),
        "{measured:?}"
    );

    let out = root.path().join("sortie.mp4");
    let event = render(&b, JobKind::Video, Some(&out.to_string_lossy()));
    assert_eq!(event.state, JobState::Done, "{event:?}");
    let sound = event.sound.expect("bilan sonore joint à la fin du rendu");
    assert!(
        sound.tag.starts_with("cpal-loudness=v1;target=-18.0;"),
        "{}",
        sound.tag
    );
    assert!(
        sound.output.is_some(),
        "contrôle du fichier produit : {sound:?}"
    );

    let progress = std::sync::Mutex::new(Vec::new());
    let missing = root.path().join("absente.mp4");
    let results = b
        .check_videos_sound(&[out.clone(), missing.clone()], &|p| {
            progress.lock().unwrap().push(p)
        })
        .unwrap()
        .expect("résultats");
    assert_eq!(results.len(), 1, "le fichier absent est écarté");
    assert_eq!(results[0].name, "sortie.mp4");
    assert!(!results[0].verdict.is_empty());
    let progress = progress.into_inner().unwrap();
    assert_eq!(progress.last().map(|p| (p.done, p.total)), Some((1, 1)));

    // Rien à vérifier : pas de résultat, pas d'erreur.
    assert!(b.check_videos_sound(&[missing], &|_| {}).unwrap().is_none());
}

/// Sans musique choisie, la mesure de prévention est refusée par un message, sans panique.
#[test]
fn measuring_without_music_is_a_clear_error() {
    let root = tempfile::tempdir().unwrap();
    let b = backend(root.path());
    assert!(b.measure_music().unwrap_err().contains("musique"));
}

// --- Projets récents : retirer (oublier) ------------------------------------------------------

/// Contenu de tous les fichiers d'un dossier (nom, octets), pour vérifier qu'il est intact.
fn snapshot(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut all: Vec<(String, Vec<u8>)> = std::fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).unwrap_or_default(),
            )
        })
        .collect();
    all.sort();
    all
}

#[test]
fn forgetting_a_recent_project_removes_only_application_files() {
    let root = tempfile::tempdir().unwrap();
    let folder = make_export(root.path(), 3);
    let other = root.path().join("Autre");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::copy(folder.join("0001.jpg"), other.join("0001.jpg")).unwrap();
    let b = backend(root.path());
    b.open_project(&folder.to_string_lossy()).unwrap();
    let files = ["0001.jpg".to_string()];
    b.thumbnail(&files[0], 320).unwrap();
    b.preview_photo(0).unwrap();
    // Un autre projet devient le projet ouvert : le premier peut être retiré.
    b.open_project(&other.to_string_lossy()).unwrap();
    let id = project::project_id(&folder);
    let proj_dir = root.path().join("data/projects").join(&id);
    let thumbs = root.path().join("cache/thumbs").join(&id);
    assert!(proj_dir.join("project.json").is_file() && thumbs.is_dir());
    let names: Vec<String> = b.recent_projects().into_iter().map(|r| r.name).collect();
    assert!(names.contains(&"Sortie d'automne".to_string()));

    let before = snapshot(&folder);
    b.forget_project(&folder.to_string_lossy()).unwrap();
    assert_eq!(snapshot(&folder), before, "dossier source intact");
    assert!(!proj_dir.exists() && !thumbs.exists());
    assert!(!root.path().join("cache/stage").join(&id).exists());
    let names: Vec<String> = b.recent_projects().into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["Autre"]);
    // Le projet ouvert n'a pas bougé.
    assert_eq!(b.project_view().unwrap().folder_name, "Autre");
    // Idempotent.
    b.forget_project(&folder.to_string_lossy()).unwrap();
}

#[test]
fn forgetting_the_open_project_is_refused_and_unknown_folders_do_nothing() {
    let root = tempfile::tempdir().unwrap();
    let folder = make_export(root.path(), 2);
    let b = backend(root.path());
    b.open_project(&folder.to_string_lossy()).unwrap();
    let err = b.forget_project(&folder.to_string_lossy()).unwrap_err();
    assert!(err.contains("ouvert"), "{err}");
    let id = project::project_id(&folder);
    assert!(
        root.path()
            .join("data/projects")
            .join(&id)
            .join("project.json")
            .is_file()
    );

    let unknown = root.path().join("Inconnu");
    std::fs::create_dir_all(&unknown).unwrap();
    let projects_before: Vec<_> = std::fs::read_dir(root.path().join("data/projects"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    b.forget_project(&unknown.to_string_lossy()).unwrap();
    // Des valeurs hostiles ne désignent jamais autre chose que `projects/<id calculé>`.
    for hostile in ["../..", "/", "", "../../data/projects"] {
        let _ = b.forget_project(hostile);
    }
    let projects_after: Vec<_> = std::fs::read_dir(root.path().join("data/projects"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(projects_before, projects_after);
    assert!(root.path().join("data").is_dir() && folder.is_dir());
}

// --- Titres suggérés (D-41) -------------------------------------------------------------------

/// Export : `a.jpg` mots-clés + lieu, `b.jpg` aucune métadonnée, `c.jpg` titre Lightroom,
/// `d.jpg` légende.
fn make_suggestion_export(root: &Path) -> PathBuf {
    use lightroom_export::*;
    let dir = root.join("Suggestions");
    std::fs::create_dir_all(&dir).unwrap();
    let with = |xmp| with_segments(&jpeg(160, 120, [90, 120, 200]), &[xmp]);
    write(
        &dir.join("a.jpg"),
        &with(xmp_app1_rich(
            None,
            &[],
            None,
            &["héron", "lac"],
            None,
            Some("Alma"),
        )),
    );
    write(&dir.join("b.jpg"), &jpeg(160, 120, [10, 120, 20]));
    // Nom parlant, sans métadonnée : titre tiré du nom de fichier (dernier recours).
    write(
        &dir.join("Pont-de-Québec.jpg"),
        &jpeg(160, 120, [20, 20, 20]),
    );
    write(
        &dir.join("c.jpg"),
        &with(xmp_app1_rich(
            Some("Déjà titrée"),
            &[],
            None,
            &["mot"],
            None,
            None,
        )),
    );
    write(
        &dir.join("d.jpg"),
        &with(xmp_app1_rich(
            None,
            &[],
            Some("Brume du matin. Suite."),
            &[],
            None,
            None,
        )),
    );
    dir
}

fn photo<'a>(
    view: &'a cpal_diaporama_app::views::ProjectView,
    file: &str,
) -> &'a cpal_diaporama_app::views::PhotoView {
    view.photos.iter().find(|p| p.file == file).unwrap()
}

#[test]
fn suggested_titles_flow() {
    let root = tempfile::tempdir().unwrap();
    let folder = make_suggestion_export(root.path());
    let b = backend(root.path());
    b.open_project(&folder.to_string_lossy()).unwrap();
    let before = snapshot(&folder);
    let gen_before = b.project_gen();

    let result = b.suggest_missing_titles().unwrap();
    assert_eq!((result.suggested, result.still_untitled), (3, 1));
    assert!(b.project_gen() > gen_before, "aperçu périmé");
    let view = b.project_view().unwrap();
    assert_eq!(
        photo(&view, "a.jpg").title.as_deref(),
        Some("Héron, lac — Alma")
    );
    assert!(photo(&view, "a.jpg").title_suggested);
    assert_eq!(
        photo(&view, "d.jpg").title.as_deref(),
        Some("Brume du matin")
    );
    assert_eq!(
        photo(&view, "Pont-de-Québec.jpg").title.as_deref(),
        Some("Pont de Québec")
    );
    assert!(photo(&view, "b.jpg").title.is_none() && !photo(&view, "b.jpg").title_suggested);
    assert_eq!(photo(&view, "c.jpg").title.as_deref(), Some("Déjà titrée"));
    assert!(!photo(&view, "c.jpg").title_suggested);
    // Enregistré dans le projet.
    let saved = project::load_file(
        &project::project_dir(&root.path().join("data"), &folder).join("project.json"),
    )
    .unwrap();
    assert!(
        saved
            .photos
            .iter()
            .any(|p| p.file == "a.jpg" && p.title_suggested)
    );
    // Une seconde demande n'a plus rien à proposer et ne touche à rien.
    assert_eq!(b.suggest_missing_titles().unwrap().suggested, 0);

    // Relecture du dossier : la suggestion est gardée.
    b.reread_folder().unwrap();
    let view = b.project_view().unwrap();
    assert!(photo(&view, "a.jpg").title_suggested);

    // Validation : le titre devient celui du membre.
    assert!(b.accept_suggested_titles(&[]).is_err());
    assert!(b.accept_suggested_titles(&["../x.jpg".into()]).is_err());
    b.accept_suggested_titles(&["a.jpg".into()]).unwrap();
    let view = b.project_view().unwrap();
    assert!(!photo(&view, "a.jpg").title_suggested && photo(&view, "a.jpg").title_edited);
    assert_eq!(
        photo(&view, "a.jpg").title.as_deref(),
        Some("Héron, lac — Alma")
    );

    // Modifier un titre suggéré retire le marqueur.
    b.set_photo_title("d.jpg", "Brume sur le quai").unwrap();
    let view = b.project_view().unwrap();
    assert!(!photo(&view, "d.jpg").title_suggested && photo(&view, "d.jpg").title_edited);
    assert_eq!(snapshot(&folder), before, "dossier source intact");
}
