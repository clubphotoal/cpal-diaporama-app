//! Tests d'intégration de `render.rs` : rendu bout en bout avec un ffmpeg réel (fuite vers le
//! disque, synchronisation audio/vidéo A-01/A-02, première/dernière photo A-03/A-04, clôture, annulation
//! A-10). Si ffmpeg est introuvable sur la machine de test, chaque test l'indique sur stderr et
//! réussit trivialement (voir `ffmpeg_or_skip`).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::photos_fixtures::{encode_jpeg, write_file};
use diaporama_core::audio;
use diaporama_core::compose::{self, Overlays, PhotoTitleCorner};
use diaporama_core::photos::PhotoItem;
use diaporama_core::render::{self, FfmpegTools, Quality, RenderError, RenderJob, RenderProgress};
use diaporama_core::timeline::{self, IntroSpec, OutroSpec, TimelineParams};
use image::{Rgb, RgbImage};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

/// Renvoie les outils ffmpeg, ou `None` en affichant le message prévu si absents (le test
/// appelant doit alors réussir trivialement sans rien vérifier).
fn ffmpeg_or_skip() -> Option<FfmpegTools> {
    match render::locate_ffmpeg(None) {
        Ok(tools) => Some(tools),
        Err(_) => {
            eprintln!("ffmpeg absent, test ignoré");
            None
        }
    }
}

fn no_progress(_: RenderProgress) {}

/// Couleur moyenne d'un carré `(2*half+1)²` centré en `(cx, cy)` (coupé aux bords). Plus robuste
/// qu'un pixel isolé face au flou d'encodage/mise à l'échelle près des bords d'une photo.
fn average_color(img: &RgbImage, cx: u32, cy: u32, half: u32) -> [f64; 3] {
    let (w, h) = img.dimensions();
    let x0 = cx.saturating_sub(half);
    let y0 = cy.saturating_sub(half);
    let x1 = (cx + half).min(w - 1);
    let y1 = (cy + half).min(h - 1);
    let mut sum = [0f64; 3];
    let mut n = 0f64;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = img.get_pixel(x, y).0;
            for c in 0..3 {
                sum[c] += p[c] as f64;
            }
            n += 1.0;
        }
    }
    [sum[0] / n, sum[1] / n, sum[2] / n]
}

fn is_close_avg(avg: [f64; 3], target: [u8; 3], tol: f64) -> bool {
    avg.iter()
        .zip(target.iter())
        .all(|(&a, &b)| (a - b as f64).abs() <= tol)
}

/// `format_name` du conteneur selon ffprobe (« mov,mp4,m4a,3gp,3g2,mj2 » pour un MP4).
fn ffprobe_format_name(tools: &FfmpegTools, video: &Path) -> String {
    let out = Command::new(&tools.ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=format_name",
            "-of",
            "csv=p=0",
        ])
        .arg(video)
        .output()
        .expect("lancement d'ffprobe");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Crée une photo JPEG unie par couleur de `colors`, 1600×900 (16:9, même ratio que le cadre de
/// sortie — assez grande pour ne jamais déclencher l'agrandissement plafonné à 1,25× dans
/// `compose_slide`, afin que les marges mesurées restent exactement 5 % de la hauteur), dans
/// `dir`. Renvoie les `PhotoItem` correspondants (pas de passage par `photos::scan`, pour
/// contrôler précisément l'ordre et les couleurs).
fn make_solid_photos(dir: &Path, colors: &[[u8; 3]]) -> Vec<PhotoItem> {
    // Les photos vivent dans `dir/photos` : le moteur refuse une sortie dans le dossier des
    // photos (E1), et les sorties des tests sont dans `dir`.
    let dir = &dir.join("photos");
    std::fs::create_dir_all(dir).unwrap();
    colors
        .iter()
        .enumerate()
        .map(|(i, &color)| {
            let img = RgbImage::from_pixel(1600, 900, Rgb(color));
            let path = dir.join(format!("photo_{i}.jpg"));
            write_file(&path, &encode_jpeg(&img));
            PhotoItem {
                path,
                width: 1600,
                height: 900,
                orientation: 1,
                taken: None,
                id: None,
                author: None,
                title: None,
            }
        })
        .collect()
}

/// Génère un WAV sinusoïdal exact de `duration_s` secondes à `sample_rate` Hz (stéréo), via
/// ffmpeg lui-même (`lavfi`), dans `dir`. Un WAV PCM n'a ni délai ni remplissage d'encodeur : la
/// durée décodée par `audio::analyze` est donc exacte, à la différence d'un MP3 sans en-tête
/// Xing/LAME (voir le commentaire de module de `tests/audio.rs`).
fn make_synthetic_audio(
    tools: &FfmpegTools,
    dir: &Path,
    duration_s: f64,
    sample_rate: u32,
) -> PathBuf {
    let path = dir.join(format!("audio_{sample_rate}_{duration_s}.wav"));
    let status = Command::new(&tools.ffmpeg)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(format!(
            "sine=frequency=440:duration={duration_s}:sample_rate={sample_rate}"
        ))
        .args(["-ac", "2"])
        .arg(&path)
        .status()
        .expect("lancement d'ffmpeg pour générer l'audio de test");
    assert!(
        status.success(),
        "échec de la génération de l'audio de test"
    );
    path
}

/// Extrait la trame `index` de `video` en PNG dans `out_dir` et renvoie l'image décodée (RGB8).
fn extract_frame(tools: &FfmpegTools, video: &Path, index: u64, out_dir: &Path) -> RgbImage {
    let out = out_dir.join(format!("frame_{index}.png"));
    let select = format!("select=eq(n\\,{index})");
    let status = Command::new(&tools.ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(video)
        .args(["-vf", &select, "-vframes", "1", "-f", "image2"])
        .arg(&out)
        .status()
        .expect("lancement d'ffmpeg pour extraire une trame");
    assert!(
        status.success(),
        "échec de l'extraction de la trame {index}"
    );
    image::open(&out)
        .expect("décodage de la trame extraite")
        .to_rgb8()
}

/// Construit la chronologie et la job de rendu communes aux tests ci-dessous.
fn build_job(
    dir: &Path,
    photos: Vec<PhotoItem>,
    audio_path: PathBuf,
    fps: u32,
    output_name: &str,
) -> (RenderJob, u64, f64) {
    let audio_info = audio::analyze(&audio_path, 1).expect("analyse de l'audio de test");
    let n_frames = audio_info.slideshow_frames(fps);
    let params = TimelineParams {
        fps,
        ..TimelineParams::default()
    };
    let tl = timeline::plan(n_frames, photos.len(), &params).expect("chronologie");

    let overlays = Overlays {
        slideshow_title: "Vidéo de test".to_string(),
        slideshow_author: "Jean Dupont".to_string(),
        subtitle: "Sous-titre de test".to_string(),
        music_credit: Some("Musique : Test — Artiste".to_string()),
        end_text: "Merci de votre attention".to_string(),
        background: Default::default(),
        show_photo_titles: false,
        photo_title_corner: Default::default(),
    };

    let job = RenderJob {
        audio_path,
        audio_start: audio_info.audible_start,
        audio_end: audio_info.audible_end,
        audio_duration_s: audio_info.audible_duration_s(),
        photos,
        timeline: tl,
        overlays,
        intro: IntroSpec::default(),
        outro: OutroSpec::default(),
        quality: Quality::Preview,
        output: dir.join(output_name),
    };

    (job, n_frames, audio_info.audible_duration_s())
}

/// Vrai si la trame est blanche (aux défauts d'encodage près).
fn is_blank(img: &RgbImage) -> bool {
    img.pixels().all(|p| p.0.iter().all(|&c| c >= 245))
}

/// Plages de lignes `(y0, y1)` contenant de l'encre (pixel nettement non blanc).
fn ink_rows(img: &RgbImage) -> Vec<(u32, u32)> {
    let mut bands = Vec::new();
    let mut current: Option<(u32, u32)> = None;
    for y in 0..img.height() {
        let ink = (0..img.width()).any(|x| img.get_pixel(x, y).0.iter().any(|&c| c < 160));
        current = match (ink, current) {
            (true, None) => Some((y, y)),
            (true, Some((y0, _))) => Some((y0, y)),
            (false, Some(band)) => {
                bands.push(band);
                None
            }
            (false, None) => None,
        };
    }
    bands.extend(current);
    bands
}

/// Boîte englobante `(x0, y0, x1, y1)` de l'encre (pixel nettement non blanc), bornes incluses.
fn ink_bbox(img: &RgbImage) -> Option<(u32, u32, u32, u32)> {
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for (x, y, p) in img.enumerate_pixels() {
        if p.0.iter().any(|&c| c < 160) {
            bbox = Some(match bbox {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    bbox
}

/// Volume maximal (dB) de l'audio de `video` sur `[start_s, start_s + duration_s)`
/// (`volumedetect`) ; `-inf` (silence numérique) donne `f64::NEG_INFINITY`.
fn max_volume_db(tools: &FfmpegTools, video: &Path, start_s: f64, duration_s: f64) -> f64 {
    let output = Command::new(&tools.ffmpeg)
        .args([
            "-hide_banner",
            "-nostats",
            "-ss",
            &start_s.to_string(),
            "-t",
        ])
        .arg(duration_s.to_string())
        .arg("-i")
        .arg(video)
        .args(["-vn", "-af", "volumedetect", "-f", "null", "-"])
        .output()
        .expect("lancement d'ffmpeg pour mesurer le volume");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let value = stderr
        .lines()
        .find_map(|l| l.split("max_volume:").nth(1))
        .expect("max_volume dans la sortie de volumedetect")
        .trim()
        .trim_end_matches("dB")
        .trim();
    if value == "-inf" {
        f64::NEG_INFINITY
    } else {
        value.parse().expect("volume numérique")
    }
}

/// MP4 (`format_name` contient `mp4`), A-01 (pas de musique coupée), A-02 (fin exacte < 1
/// trame), nombre de trames exact (ouverture de 10 s + photos + clôture de 8 s), ouverture
/// blanc 3 s → page titre 5 s (titre, auteur, sous-titre) → blanc 2 s à la trame près, A-03
/// (première trame après l'ouverture = photo 1, sans bandeau), A-04 (dernière photo nette
/// jusqu'à sa disparition vers le blanc), clôture blanc 2 s → crédit musical 4 s (bas droite) →
/// blanc 2 s, sans logo ; la musique démarre exactement à la fin de l'ouverture.
#[test]
fn full_render_matches_sync_and_frame_criteria_across_fps_and_audio() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };

    let colors: [[u8; 3]; 3] = [[220, 40, 40], [40, 180, 40], [40, 40, 220]];

    // Les deux profils audio demandés par le plan (44,1 kHz et 48 kHz), avec des durées non
    // multiples de la cadence (3 photos × 4 s minimum = 12 s).
    let cases: [(u32, f64, u32); 2] = [(30, 13.37, 44_100), (30, 12.123, 48_000)];

    for (fps, duration_s, sample_rate) in cases {
        let dir = tempdir().unwrap();
        let photos = make_solid_photos(dir.path(), &colors);
        let audio_path = make_synthetic_audio(&tools, dir.path(), duration_s, sample_rate);
        let (job, n_frames, audio_duration_s) =
            build_job(dir.path(), photos, audio_path, fps, "sortie.mp4");
        let output = job.output.clone();

        let cancel = CancellationToken::new();
        let report = render::render(&tools, &job, &no_progress, &cancel).unwrap_or_else(|e| {
            panic!("échec du rendu fps={fps} dur={duration_s} sr={sample_rate} : {e}")
        });

        assert!(output.exists(), "fichier final absent (fps={fps})");
        assert!(
            ffprobe_format_name(&tools, &output).contains("mp4"),
            "fps={fps} : conteneur MP4 attendu"
        );
        assert!(
            !dir.path().join("sortie.mp4.cpal-part").exists(),
            "fichier .part résiduel (fps={fps})"
        );

        let intro = job.intro.frames(fps);
        let outro = job.outro.frames(fps);
        let f = fps as u64;

        // A-01 : pas de musique coupée (elle commence après l'ouverture de 10 s).
        assert!(
            report.audio_duration_s >= 10.0 + audio_duration_s - 0.001,
            "fps={fps} : audio rendu {} s < référence {} s",
            report.audio_duration_s,
            audio_duration_s
        );
        // A-02 : fin exacte (écart < 1 trame).
        let diff = (report.video_duration_s - report.audio_duration_s).abs();
        assert!(
            diff < 1.0 / fps as f64,
            "fps={fps} : désynchronisation de {diff} s"
        );
        // Nombre de trames exact.
        assert_eq!(
            report.video_frames,
            intro + n_frames + outro,
            "fps={fps} : nombre de trames"
        );
        assert!(
            (report.video_duration_s - (10.0 + n_frames as f64 / fps as f64 + 9.0)).abs() < 0.001
        );

        // Ouverture : blanc pendant [0, 3 s) et [8 s, 10 s), page de présentation sur [3 s, 8 s).
        for index in [0, 3 * f - 1, 8 * f, intro - 1] {
            let img = extract_frame(&tools, &output, index, dir.path());
            assert!(
                is_blank(&img),
                "fps={fps} : trame {index} devrait être blanche"
            );
        }
        // Les trames extrêmes de la page (3 s et 8 s − 1 trame) sont à peine visibles (flou
        // maximal, opacité ≈ 5 %) : la fenêtre exacte est vérifiée par
        // `timeline::intro_card_opacity` ; ici, le milieu des fondus et de la page.
        for index in [3 * f + f / 2, 5 * f, 8 * f - f / 2] {
            let img = extract_frame(&tools, &output, index, dir.path());
            assert!(
                !is_blank(&img),
                "fps={fps} : trame {index} devrait montrer la page de présentation"
            );
        }
        // Au milieu de la page : titre, filet, auteur et sous-titre seuls.
        let card = extract_frame(&tools, &output, 5 * f + f / 2, dir.path());
        let rows = ink_rows(&card);
        assert_eq!(
            rows.len(),
            4,
            "fps={fps} : titre, filet, auteur et sous-titre attendus, bandes {rows:?}"
        );

        // Musique : silence pendant l'ouverture, présente juste après (sinus lavfi ≈ −18 dB).
        assert!(
            max_volume_db(&tools, &output, 0.0, 9.9) < -80.0,
            "fps={fps} : son pendant l'ouverture"
        );
        assert!(
            max_volume_db(&tools, &output, 10.05, 0.5) > -30.0,
            "fps={fps} : musique absente au début des photos"
        );
        // Départ de la musique à 10 s (à quelques dizaines de ms près).
        assert!(
            max_volume_db(&tools, &output, 9.95, 0.04) < -60.0,
            "fps={fps} : musique avant 10 s"
        );
        assert!(
            max_volume_db(&tools, &output, 10.01, 0.04) > -30.0,
            "fps={fps} : musique en retard après 10 s"
        );

        // Apparition de la première photo depuis le blanc, du flou vers la netteté : la première
        // trame est encore très claire (pas de coupe franche du blanc vers la photo).
        let first = extract_frame(&tools, &output, intro, dir.path());
        let (w, h) = first.dimensions();
        let first_center = average_color(&first, w / 2, h / 2, 8);
        assert!(
            first_center.iter().all(|&c| c > 200.0),
            "fps={fps} : première trame des photos = {first_center:?}, attendue presque blanche"
        );

        // A-03 : dès la fin de l'apparition (1 s), photo 1 (rouge) nette, sans bandeau de titre.
        let entry_end = intro + job.timeline.entry_frames();
        let frame0 = extract_frame(&tools, &output, entry_end, dir.path());
        let (w, h) = frame0.dimensions();
        let corner0 = average_color(&frame0, 80, 80, 8);
        assert!(
            is_close_avg(corner0, colors[0], 30.0),
            "fps={fps} : trame 0 (coin) = {corner0:?}, attendu ≈ {:?}",
            colors[0]
        );
        let center = average_color(&frame0, w / 2, h / 2, 8);
        assert!(
            is_close_avg(center, colors[0], 30.0),
            "fps={fps} : centre de la trame 0 = {center:?} (bandeau de titre inattendu, devrait être la photo rouge)"
        );

        // A-04 : dernière photo (bleue) nette jusqu'à sa disparition vers le blanc (1 s), sans
        // bandeau de crédit musical (il n'apparaît plus qu'après les photos).
        let exit_start = intro + n_frames - job.timeline.exit_frames();
        let last_sharp = extract_frame(&tools, &output, exit_start - 1, dir.path());
        let (w, h) = last_sharp.dimensions();
        let corner_last = average_color(&last_sharp, 80, h - 80, 8);
        assert!(
            is_close_avg(corner_last, colors[2], 30.0),
            "fps={fps} : dernière photo (coin) = {corner_last:?}, attendu ≈ {:?}",
            colors[2]
        );
        let bottom_center = average_color(&last_sharp, w / 2, h - 37, 8);
        assert!(
            is_close_avg(bottom_center, colors[2], 40.0),
            "fps={fps} : bandeau de crédit musical inattendu sur la dernière photo = {bottom_center:?}"
        );
        // Dernière trame des photos : presque blanche (pas de coupe franche vers le blanc).
        let last_photo_frame = extract_frame(&tools, &output, intro + n_frames - 1, dir.path());
        let last_center = average_color(&last_photo_frame, w / 2, h / 2, 8);
        assert!(
            last_center.iter().all(|&c| c > 200.0),
            "fps={fps} : dernière trame des photos = {last_center:?}, attendue presque blanche"
        );

        // Clôture : blanc pendant [0, 2 s) et [7 s, 9 s), dernière trame comprise.
        let outro_start = intro + n_frames;
        for index in [
            outro_start,
            outro_start + 2 * f - 1,
            outro_start + 7 * f + f / 4,
            outro_start + outro - 1,
        ] {
            let img = extract_frame(&tools, &output, index, dir.path());
            assert!(
                is_blank(&img),
                "fps={fps} : trame {index} de la clôture devrait être blanche"
            );
        }
        // Page de fin nette au milieu de ses 5 s : texte, filet puis crédit musical, centrés.
        let page = extract_frame(&tools, &output, outro_start + 4 * f + f / 2, dir.path());
        let (px0, py0, px1, py1) =
            ink_bbox(&page).unwrap_or_else(|| panic!("fps={fps} : page de fin absente"));
        let bands = ink_rows(&page);
        assert_eq!(
            bands.len(),
            3,
            "fps={fps} : texte, filet et crédit attendus : {bands:?}"
        );
        assert!(
            (px0 + px1).abs_diff(w) <= 4 && (py0 + py1).abs_diff(h) <= 6,
            "fps={fps} : page de fin non centrée, boîte ({px0},{py0})-({px1},{py1})"
        );
        // Après la page (7 s à 9 s) : blanc, aucun logo ni nom.
        for index in [
            outro_start + 7 * f,
            outro_start + 8 * f,
            outro_start + 9 * f - f / 4,
        ] {
            let img = extract_frame(&tools, &output, index, dir.path());
            let ink = ink_bbox(&img);
            assert!(ink.is_none(), "fps={fps} : trame {index} : encre {ink:?}");
        }
        // Musique terminée avant la clôture : silence (complété par `apad`).
        let outro_start_s = outro_start as f64 / fps as f64;
        assert!(
            max_volume_db(&tools, &output, outro_start_s + 0.1, 8.8) < -80.0,
            "fps={fps} : son pendant la clôture"
        );
    }
}

/// A-10 : annulation à 10 %, 50 % et 90 % — aucun fichier final ni `.part` résiduel.
/// Le jeton est annulé depuis la fonction de progression elle-même dès que la fraction demandée
/// est atteinte : déterministe (pas de minuterie), vérifié entre deux lots par `write_frames`.
#[test]
fn cancellation_at_various_points_leaves_no_output_or_part_file() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };

    let colors: [[u8; 3]; 3] = [[220, 40, 40], [40, 180, 40], [40, 40, 220]];

    for fraction in [0.1, 0.5, 0.9] {
        let dir = tempdir().unwrap();
        let photos = make_solid_photos(dir.path(), &colors);
        // Vidéo assez longue (500+ trames à 25 i/s) pour que les lots de 16 trames donnent une
        // granularité fine entre les trois points d'annulation demandés.
        let audio_path = make_synthetic_audio(&tools, dir.path(), 20.0, 44_100);
        let (job, _n_frames, _audio_duration_s) =
            build_job(dir.path(), photos, audio_path, 25, "sortie.mp4");
        let output = job.output.clone();

        let cancel = CancellationToken::new();
        let cancel_for_progress = cancel.clone();
        let on_progress = move |p: RenderProgress| {
            if p.total > 0 && p.frame as f64 / p.total as f64 >= fraction {
                cancel_for_progress.cancel();
            }
        };

        let result = render::render(&tools, &job, &on_progress, &cancel);
        assert!(
            matches!(result, Err(RenderError::Cancelled)),
            "annulation à {fraction} : résultat {result:?}"
        );
        assert!(
            !output.exists(),
            "fichier final présent après annulation à {fraction}"
        );
        assert!(
            !dir.path().join("sortie.mp4.cpal-part").exists(),
            "fichier .part résiduel après annulation à {fraction}"
        );
    }
}

/// Photos unies (quasi blanche, quasi noire, bleu moyen) avec auteur ; titres sauf pour la 3e.
fn make_titled_photos(dir: &Path) -> Vec<PhotoItem> {
    let mut photos = make_solid_photos(dir, &[[245, 245, 240], [20, 20, 25], [60, 90, 200]]);
    for (i, p) in photos.iter_mut().enumerate() {
        p.author = Some(format!("Auteur {i}"));
        p.title = (i != 2).then(|| format!("Titre de la photo {i}"));
    }
    photos
}

/// Pixels gris sombres (encre du titre) dans la bande de marge du coin (au-dessus ou au-dessous
/// de la photo, `compose::photo_title_band`), près du bord gauche ou droit. La photo n'entre
/// jamais dans cette bande ; l'ombre portée y reste claire (> 130).
fn title_ink(img: &RgbImage, corner: PhotoTitleCorner) -> usize {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let band = compose::photo_title_band(img.height()) as f32;
    let span = h * 0.15;
    let (x0, x1) = if matches!(
        corner,
        PhotoTitleCorner::TopRight | PhotoTitleCorner::BottomRight
    ) {
        (w - span, w)
    } else {
        (0.0, span)
    };
    let (y0, y1) = if matches!(
        corner,
        PhotoTitleCorner::BottomLeft | PhotoTitleCorner::BottomRight
    ) {
        (h - band, h)
    } else {
        (0.0, band)
    };
    (y0 as u32..y1 as u32)
        .flat_map(|y| (x0 as u32..x1 as u32).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = img.get_pixel(x, y);
            p[0] < 130 && p[0].abs_diff(p[2]) < 12
        })
        .count()
}

/// Rendu d'aperçu réel : le titre de la photo (sans l'auteur) est lisible dans chaque coin, sur
/// photos claire et sombre ; la photo sans titre n'a aucun titre (jamais le nom de fichier) ;
/// avec `show_photo_titles` faux, plus aucun titre. Si `CPAL_FRAMES_OUT` est défini, les
/// trames sont aussi écrites en PNG dans ce dossier (contrôle visuel).
#[test]
fn photo_title_is_rendered_without_author_and_only_when_present() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let keep = std::env::var_os("CPAL_FRAMES_OUT").map(PathBuf::from);
    let dir = tempdir().unwrap();
    // 3 photos × 4 s minimum.
    let audio = make_synthetic_audio(&tools, dir.path(), 13.0, 44_100);

    // (coin, titres affichés)
    let cases = [
        (PhotoTitleCorner::TopLeft, true),
        (PhotoTitleCorner::TopRight, true),
        (PhotoTitleCorner::BottomLeft, true),
        (PhotoTitleCorner::BottomRight, true),
        (PhotoTitleCorner::TopLeft, false),
    ];
    for (n, (corner, shown)) in cases.into_iter().enumerate() {
        let photos = make_titled_photos(dir.path());
        let (mut job, _, _) =
            build_job(dir.path(), photos, audio.clone(), 30, &format!("c{n}.mp4"));
        job.overlays.show_photo_titles = shown;
        job.overlays.photo_title_corner = corner;
        let output = job.output.clone();
        render::render(&tools, &job, &no_progress, &CancellationToken::new()).expect("rendu");
        let intro = job.intro.frames(30);
        for (k, slot) in job.timeline.slots.iter().enumerate() {
            let index = intro + slot.start + slot.len / 2;
            let img = extract_frame(&tools, &output, index, dir.path());
            if let Some(out) = &keep {
                std::fs::create_dir_all(out).unwrap();
                img.save(out.join(format!("{n}_{corner:?}_{shown}_photo{k}.png")))
                    .unwrap();
            }
            let ink = title_ink(&img, corner);
            if shown && k != 2 {
                assert!(ink > 100, "cas {n} photo {k} : titre illisible ({ink})");
            } else {
                assert_eq!(ink, 0, "cas {n} photo {k} : aucun titre attendu");
            }
        }
    }
}

/// Page titre : titre, filet, auteur du diaporama et sous-titre ; sans sous-titre, trois bandes ; sans
/// auteur ni sous-titre, une seule (pas de filet).
#[test]
fn title_page_shows_title_author_and_optional_subtitle() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let dir = tempdir().unwrap();
    let audio = make_synthetic_audio(&tools, dir.path(), 8.5, 44_100);
    for (subtitle, expected_rows) in [("Un sous-titre", 4usize), ("", 3)] {
        let photos = make_solid_photos(dir.path(), &[[220, 40, 40], [40, 40, 220]]);
        let (mut job, _, _) = build_job(dir.path(), photos, audio.clone(), 30, "titre.mp4");
        job.overlays.subtitle = subtitle.to_string();
        render::render(&tools, &job, &no_progress, &CancellationToken::new()).unwrap();
        let card = extract_frame(&tools, &job.output, 5 * 30 + 15, dir.path());
        assert_eq!(
            ink_rows(&card).len(),
            expected_rows,
            "sous-titre {subtitle:?}"
        );
    }
}

/// Clôture sans page de fin : un simple blanc de 2 s ; ouverture personnalisée : la
/// musique démarre exactement à la fin de l'ouverture ; la vidéo reste en MP4.
#[test]
fn custom_intro_and_blank_outro_follow_the_specs() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let fps = 30u32;
    let dir = tempdir().unwrap();
    let audio = make_synthetic_audio(&tools, dir.path(), 8.5, 44_100);
    let photos = make_solid_photos(dir.path(), &[[220, 40, 40], [40, 40, 220]]);
    let (mut job, n_frames, audible_s) = build_job(dir.path(), photos, audio, fps, "spec.mp4");
    job.intro = IntroSpec {
        lead_blank_s: 1,
        card_s: 3,
        tail_blank_s: 1,
    };
    job.outro = OutroSpec::for_page(false);
    job.overlays.music_credit = None;
    job.overlays.end_text.clear();
    let report = render::render(&tools, &job, &no_progress, &CancellationToken::new()).unwrap();

    assert_eq!(report.video_frames, 5 * 30 + n_frames + 2 * 30);
    assert!(ffprobe_format_name(&tools, &job.output).contains("mp4"));
    assert!(report.audio_duration_s >= 5.0 + audible_s - 0.001);

    // Musique : silence pendant l'ouverture de 5 s, présente juste après.
    assert!(max_volume_db(&tools, &job.output, 0.0, 4.9) < -80.0);
    assert!(max_volume_trimmed_db(&tools, &job.output, 5.0 + 0.03, 0.2) > -30.0);
    assert!(max_volume_trimmed_db(&tools, &job.output, 4.9, 0.08) < -40.0);

    // Clôture : 2 s de blanc, sans encre.
    let outro_start = 5 * 30 + n_frames;
    for index in [outro_start, outro_start + 30, outro_start + 59] {
        let img = extract_frame(&tools, &job.output, index, dir.path());
        assert!(is_blank(&img), "trame {index} de la clôture non blanche");
    }
    // Page titre à l'intérieur de [1 s, 4 s).
    let card = extract_frame(&tools, &job.output, 75, dir.path());
    assert!(!is_blank(&card));
    assert!(is_blank(&extract_frame(&tools, &job.output, 5, dir.path())));
}

/// Fond noir (D-39) : ouverture, fondus, clôture et fin sur noir ; texte clair ; photos au
/// centre ; page de fin visible puis noir de 2 s ; sans page de fin, noir de 2 s.
#[test]
fn black_background_covers_the_whole_video() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let fps = 30u32;
    let f = fps as u64;
    let is_dark = |img: &RgbImage| img.pixels().all(|p| p.0.iter().all(|&c| c <= 12));
    for with_page in [true, false] {
        let dir = tempdir().unwrap();
        let audio = make_synthetic_audio(&tools, dir.path(), 12.5, 44_100);
        let photos = make_solid_photos(dir.path(), &[[220, 40, 40], [40, 180, 40]]);
        let (mut job, n_frames, _) = build_job(dir.path(), photos, audio, fps, "noir.mp4");
        job.overlays.background = diaporama_core::compose::Background::Black;
        job.overlays.show_photo_titles = false;
        if !with_page {
            job.outro = OutroSpec::for_page(false);
            job.overlays.music_credit = None;
            job.overlays.end_text.clear();
        }
        let report = render::render(&tools, &job, &no_progress, &CancellationToken::new()).unwrap();
        let outro = job.outro.frames(fps);
        assert_eq!(report.video_frames, 10 * f + n_frames + outro);
        assert_eq!(outro, if with_page { 9 * f } else { 2 * f });

        // Ouverture : noir, puis page titre en blanc sur noir, puis noir.
        for index in [0, 3 * f - 1, 8 * f, 10 * f - 1] {
            let img = extract_frame(&tools, &job.output, index, dir.path());
            assert!(is_dark(&img), "trame {index} de l'ouverture non noire");
        }
        let card = extract_frame(&tools, &job.output, 5 * f + f / 2, dir.path());
        assert!(
            card.get_pixel(0, 0).0.iter().all(|&c| c <= 12),
            "fond de page"
        );
        assert!(
            card.pixels().any(|p| p.0.iter().all(|&c| c > 200)),
            "texte blanc attendu sur la page titre"
        );
        // Photo : coins noirs (aucune ombre), centre de la couleur de la photo.
        let photo = extract_frame(&tools, &job.output, 10 * f + n_frames / 4, dir.path());
        let (w, h) = photo.dimensions();
        for (x, y) in [
            (2, 2),
            (w - 3, 2),
            (2, h - 3),
            (w - 3, h - 3),
            (w - 20, h - 12),
        ] {
            assert!(
                photo.get_pixel(x, y).0.iter().all(|&c| c <= 12),
                "({x},{y})"
            );
        }
        assert!(photo.get_pixel(w / 2, h / 2)[0] > 150, "photo au centre");

        // Clôture : noir ; page de fin claire sur noir ; noir jusqu'à la dernière trame.
        let outro_start = 10 * f + n_frames;
        let last = extract_frame(&tools, &job.output, outro_start + outro - 1, dir.path());
        assert!(is_dark(&last), "dernière trame non noire");
        let first = extract_frame(&tools, &job.output, outro_start, dir.path());
        assert!(is_dark(&first));
        if with_page {
            let page = extract_frame(&tools, &job.output, outro_start + 4 * f + f / 2, dir.path());
            assert!(page.pixels().any(|p| p.0.iter().all(|&c| c > 200)));
            assert!(page.get_pixel(0, 0).0.iter().all(|&c| c <= 12));
            let after = extract_frame(&tools, &job.output, outro_start + 8 * f, dir.path());
            assert!(is_dark(&after));
        }
    }
}

/// Espace disque insuffisant : le contrôle préalable refuse le rendu final avant tout écrit.
#[test]
fn disk_check_refuses_when_space_is_insufficient() {
    let err = render::check_disk_space(600.0, 1_000_000).unwrap_err();
    assert!(matches!(err, RenderError::InsufficientDisk { .. }));
    assert!(err.to_string().starts_with("Espace disque insuffisant"));
    assert!(render::check_disk_space(600.0, u64::MAX).is_ok());
}

/// Comme [`max_volume_db`] (`-inf` si silence numérique), mais découpe à l'échantillon près (`atrim` après décodage) : utilisable
/// sur des fenêtres d'une seule trame vidéo.
fn max_volume_trimmed_db(tools: &FfmpegTools, video: &Path, start_s: f64, duration_s: f64) -> f64 {
    let output = Command::new(&tools.ffmpeg)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(video)
        .arg("-vn")
        .arg("-af")
        .arg(format!(
            "atrim=start={start_s}:duration={duration_s},volumedetect"
        ))
        .args(["-f", "null", "-"])
        .output()
        .expect("lancement d'ffmpeg pour mesurer le volume");
    let stderr = String::from_utf8_lossy(&output.stderr);
    // Silence numérique pur : `volumedetect` n'affiche aucune statistique.
    stderr
        .lines()
        .find_map(|l| l.split("max_volume:").nth(1))
        .map_or(f64::NEG_INFINITY, |v| {
            v.trim()
                .trim_end_matches("dB")
                .trim()
                .parse()
                .expect("volume numérique")
        })
}

/// Silences des extrémités : seule la partie audible de la musique est utilisée. Musique de
/// 2 s de silence + 9 s de son + 3 s de silence : la première photo et le premier son démarrent
/// ensemble après l'ouverture, la dernière photo et le dernier son finissent ensemble avant la
/// clôture (tolérance : une trame), et le fichier d'origine n'est pas modifié.
#[test]
fn edge_silences_are_trimmed_and_photos_follow_audible_music() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let fps = 30;
    let sample_rate = 44_100;
    let dir = tempdir().unwrap();
    let audio_path = dir.path().join("silences.wav");
    let status = Command::new(&tools.ffmpeg)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(format!(
            "sine=frequency=440:duration=9:sample_rate={sample_rate}"
        ))
        .args(["-af", "adelay=2000:all=1,apad=pad_dur=3", "-ac", "2"])
        .arg(&audio_path)
        .status()
        .expect("lancement d'ffmpeg pour générer l'audio de test");
    assert!(status.success());
    let original = std::fs::read(&audio_path).unwrap();

    let info = audio::analyze(&audio_path, 1).unwrap();
    let frame_samples = (sample_rate / fps) as u64;
    assert!(info.audible_start.abs_diff(2 * sample_rate as u64) < frame_samples);
    assert!((info.trailing_silence_s() - 3.0).abs() < 1.0 / fps as f64);
    assert!((info.audible_duration_s() - 9.0).abs() < 1.0 / fps as f64);

    let photos = make_solid_photos(dir.path(), &[[220, 40, 40], [40, 40, 220]]);
    let (job, n_frames, _) = build_job(dir.path(), photos, audio_path.clone(), fps, "sortie.mp4");
    assert_eq!(n_frames, info.slideshow_frames(fps));
    assert_eq!(
        job.timeline.slots.last().map(|s| s.start + s.len),
        Some(n_frames)
    );
    let output = job.output.clone();
    let report = render::render(&tools, &job, &no_progress, &CancellationToken::new()).unwrap();
    let intro = job.intro.frames(fps);
    assert_eq!(
        report.video_frames,
        intro + n_frames + job.outro.frames(fps)
    );

    let frame_s = 1.0 / fps as f64;
    let start_s = intro as f64 * frame_s;
    let end_s = start_s + n_frames as f64 * frame_s;
    let silent = |db: f64| db < -40.0;
    let loud = |db: f64| db > -30.0;
    // Silence pendant l'ouverture, son dès la première trame de photo (± 1 trame).
    let before = max_volume_trimmed_db(&tools, &output, start_s - 0.5, 0.5 - frame_s);
    let first = max_volume_trimmed_db(&tools, &output, start_s + frame_s, frame_s);
    assert!(silent(before), "son pendant l'ouverture : {before} dB");
    assert!(loud(first), "pas de son au début des photos : {first} dB");
    // Son jusqu'à la dernière trame de photo, silence pendant la clôture (± 1 trame).
    let last = max_volume_trimmed_db(&tools, &output, end_s - 2.0 * frame_s, frame_s);
    let after = max_volume_trimmed_db(&tools, &output, end_s + frame_s, 0.5);
    assert!(loud(last), "son coupé avant la fin des photos : {last} dB");
    assert!(silent(after), "son pendant la clôture : {after} dB");

    assert_eq!(
        std::fs::read(&audio_path).unwrap(),
        original,
        "fichier d'origine modifié"
    );
}

/// Génère une musique compressée de 5 s de silence + 9 s de son + 7 s de silence dans `dir`,
/// encodée avec `codec` (`libmp3lame` ou `aac`) à `sample_rate` Hz vers `name`.
fn make_compressed_music_with_silences(
    tools: &FfmpegTools,
    dir: &Path,
    codec: &str,
    name: &str,
    sample_rate: u32,
) -> PathBuf {
    let path = dir.join(name);
    let status = Command::new(&tools.ffmpeg)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency=440:duration=9:sample_rate={sample_rate}"),
            "-af",
            "adelay=5000:all=1,apad=pad_dur=7",
            "-ac",
            "2",
            "-c:a",
            codec,
            "-b:a",
            "192k",
        ])
        .arg(&path)
        .status()
        .expect("lancement d'ffmpeg pour générer la musique compressée");
    assert!(status.success(), "échec de l'encodage {codec}");
    path
}

/// Décode l'audio de `video` en PCM f32 entrelacé (ffmpeg, `f32le`) ; renvoie
/// `(échantillons, canaux, fréquence)`.
fn decode_audio_f32(tools: &FfmpegTools, video: &Path) -> (Vec<f32>, usize, u32) {
    let probe = Command::new(&tools.ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=sample_rate,channels",
            "-of",
            "csv=p=0",
        ])
        .arg(video)
        .output()
        .expect("lancement d'ffprobe");
    let line = String::from_utf8_lossy(&probe.stdout).trim().to_string();
    let mut fields = line.split(',');
    let sample_rate: u32 = fields.next().unwrap().trim().parse().unwrap();
    let channels: usize = fields.next().unwrap().trim().parse().unwrap();
    let output = Command::new(&tools.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(video)
        .args([
            "-vn",
            "-map",
            "0:a:0",
            "-f",
            "f32le",
            "-acodec",
            "pcm_f32le",
            "-",
        ])
        .output()
        .expect("lancement d'ffmpeg pour décoder l'audio");
    assert!(
        output.status.success(),
        "échec du décodage de l'audio rendu"
    );
    let samples = output
        .stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect();
    (samples, channels, sample_rate)
}

/// Musique compressée (MP3 ou AAC) avec silences aux extrémités : dans la vidéo rendue, le son
/// commence exactement après l'ouverture (`IntroSpec::total_s()`, ± 1 trame) — régression : avec ffmpeg 7.1,
/// `adelay` après `atrim` perdait le délai pour une source AAC et la musique jouait pendant la
/// page de présentation —, finit `audible_duration_s()` plus tard (± 1 trame), la clôture est
/// muette et la durée audio égale la durée vidéo (± 1 trame). L'AAC est testé à 48 kHz : sans
/// rééchantillonnage vers les 48 kHz de sortie, rien ne réécrit les PTS fautifs d'`adelay`.
fn check_compressed_music_alignment(codec: &str, name: &str, source_rate: u32) {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let fps = 30;
    let dir = tempdir().unwrap();
    let audio_path =
        make_compressed_music_with_silences(&tools, dir.path(), codec, name, source_rate);
    let photos = make_solid_photos(dir.path(), &[[220, 40, 40], [40, 40, 220]]);
    let (job, _, audible_s) = build_job(dir.path(), photos, audio_path, fps, "sortie.mp4");
    let output = job.output.clone();
    let report = render::render(&tools, &job, &no_progress, &CancellationToken::new()).unwrap();

    let (samples, channels, sample_rate) = decode_audio_f32(&tools, &output);
    let threshold = 0.01f32;
    let frame_s = 1.0 / fps as f64;
    let to_s = |i: usize| (i / channels) as f64 / sample_rate as f64;
    let first = samples
        .iter()
        .position(|x| x.abs() >= threshold)
        .map(to_s)
        .expect("aucun son dans la vidéo rendue");
    let last = samples
        .iter()
        .rposition(|x| x.abs() >= threshold)
        .map(to_s)
        .unwrap();
    let audio_total_s = (samples.len() / channels) as f64 / sample_rate as f64;
    let video_s = report.video_frames as f64 * frame_s;
    let intro_s = job.intro.total_s() as f64;
    let outro_start_s = video_s - job.outro.total_s() as f64;
    eprintln!(
        "{codec} : premier son {first:.4} s (attendu {intro_s}), dernier {last:.4} s \
         (attendu {:.4}), audible {audible_s:.4} s, audio {audio_total_s:.4} s, vidéo {video_s:.4} s",
        intro_s + audible_s
    );

    assert!(
        first >= intro_s - frame_s,
        "{codec} : son pendant l'ouverture à {first} s"
    );
    assert!(
        (first - intro_s).abs() <= frame_s,
        "{codec} : premier son à {first} s, attendu {intro_s} s"
    );
    assert!(
        (last - (intro_s + audible_s)).abs() <= frame_s,
        "{codec} : dernier son à {last} s, attendu {} s",
        intro_s + audible_s
    );
    assert!(
        last < outro_start_s,
        "{codec} : son pendant la clôture ({last} s ≥ {outro_start_s} s)"
    );
    assert!(
        (audio_total_s - video_s).abs() <= frame_s,
        "{codec} : durée audio {audio_total_s} s ≠ durée vidéo {video_s} s"
    );
}

#[test]
fn mp3_music_with_edge_silences_starts_after_intro() {
    check_compressed_music_alignment("libmp3lame", "musique.mp3", 44_100);
}

#[test]
fn aac_music_with_edge_silences_starts_after_intro() {
    check_compressed_music_alignment("aac", "musique.m4a", 48_000);
}

// ─── niveau sonore du club (contrat son v1) ─────────────────────────────────

/// WAV de `duration_s` s généré par `aevalsrc` (expression `expr`, `channels` canaux identiques,
/// 48 kHz). Fixture synthétique à niveau connu, jamais de média réel.
fn make_eval_audio(
    tools: &FfmpegTools,
    dir: &Path,
    name: &str,
    expr: &str,
    channels: u32,
    duration_s: f64,
) -> PathBuf {
    let path = dir.join(name);
    let exprs = vec![expr; channels as usize].join("|");
    let status = Command::new(&tools.ffmpeg)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(format!("aevalsrc={exprs}:s=48000:d={duration_s}"))
        .args(["-c:a", "pcm_s16le"])
        .arg(&path)
        .status()
        .expect("lancement d'ffmpeg pour générer l'audio de test");
    assert!(status.success(), "échec de la génération de {name}");
    path
}

/// Étiquette `comment` du conteneur, lue par ffprobe.
fn comment_tag(tools: &FfmpegTools, video: &Path) -> Option<String> {
    render::probe_sound(tools, video).and_then(|p| p.comment)
}

/// Rend `audio` avec trois photos ; renvoie le rapport et le chemin de la vidéo.
fn render_with_music(
    tools: &FfmpegTools,
    dir: &Path,
    audio: PathBuf,
) -> (render::VerifyReport, PathBuf) {
    let photos = make_solid_photos(dir, &[[200, 60, 60], [60, 160, 60], [60, 60, 200]]);
    let (job, _, _) = build_job(dir, photos, audio, 25, "sortie.mp4");
    let report = render::render(tools, &job, &no_progress, &CancellationToken::new())
        .expect("rendu de la vidéo");
    assert!(job.output.exists());
    (report, job.output)
}

/// Sources à environ −9 et −30 LUFS (sinus 997 Hz stéréo) : la vidéo sort à −18 ± 0,5 LU, crête
/// vraie ≤ −1,3 dBTP, étiquette présente ; la synchronisation est vérifiée par `render` lui-même
/// (`verify`, nombre de trames et durées).
#[test]
fn loud_and_quiet_sources_come_out_at_club_level() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    // Sinus stéréo d'amplitude A : ≈ 20·log10(A) LUFS (−29,5 plutôt que −30 : +12 dB tout
    // juste déclencherait `very_low`, au centième près).
    for (name, amplitude, src_lufs) in [("fort", 0.355, -9.0), ("faible", 0.0335, -29.5)] {
        let dir = tempdir().unwrap();
        let audio = make_eval_audio(
            &tools,
            dir.path(),
            &format!("{name}.wav"),
            &format!("{amplitude}*sin(2*PI*997*t)"),
            2,
            12.0,
        );
        let (report, video) = render_with_music(&tools, dir.path(), audio);
        let sound = report.sound.expect("bilan sonore");
        let source = sound.source.expect("mesure de la source");
        assert!(
            (source.integrated_lufs - src_lufs).abs() < 0.5,
            "{name} : source {source:?}"
        );
        let gain = sound.gain.expect("gain");
        assert!(!gain.capped, "{name} : {gain:?}");
        let output = sound.output.expect("contrôle du fichier produit");
        assert!(
            (output.integrated_lufs - diaporama_core::loudness::TARGET_LUFS).abs() <= 0.5,
            "{name} : sortie {output:?}"
        );
        assert!(output.true_peak_dbtp <= -1.3, "{name} : sortie {output:?}");
        assert!(sound.anomalies.is_empty(), "{name} : {:?}", sound.anomalies);
        assert_eq!(sound.status, diaporama_core::loudness::STATUS_OK);
        let tag = comment_tag(&tools, &video).expect("étiquette cpal-loudness");
        assert_eq!(tag, sound.tag);
        assert!(
            matches!(
                diaporama_core::loudness::LoudnessTag::parse(&tag),
                Some(diaporama_core::loudness::LoudnessTag::Measured { capped: false, .. })
            ),
            "{name} : {tag}"
        );
        // « Vérifier le son de vidéos… » sur la vidéo produite : conforme.
        let verdict = render::check_video_sound(&tools, &video, &|| false);
        assert_eq!(verdict.verdict, "Conforme au niveau du club.", "{name}");
    }
}

/// Morceau très dynamique (fond à −26 LUFS, brèves crêtes à −1 dBFS, d'enveloppe gaussienne :
/// une crête à bords francs ferait déborder l'encodeur AAC) : gain plafonné par la
/// crête vraie, avertissement « moins forte », vidéo livrée avec une crête ≤ −1,3 dBTP.
#[test]
fn very_dynamic_source_is_capped_and_still_delivered() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let dir = tempdir().unwrap();
    let audio = make_eval_audio(
        &tools,
        dir.path(),
        "dynamique.wav",
        "(0.05+0.84*exp(-pow((mod(t\\,2)-1)/0.02\\,2)))*sin(2*PI*997*t)",
        2,
        12.0,
    );
    let (report, video) = render_with_music(&tools, dir.path(), audio);
    let sound = report.sound.expect("bilan sonore");
    let gain = sound.gain.expect("gain");
    assert!(gain.capped, "{gain:?}");
    let codes: Vec<_> = sound.anomalies.iter().map(|a| a.code).collect();
    assert_eq!(
        codes,
        [diaporama_core::loudness::AnomalyCode::Quieter],
        "{sound:?}"
    );
    assert_eq!(sound.status, diaporama_core::loudness::STATUS_CHECK);
    let output = sound.output.expect("contrôle du fichier produit");
    assert!(output.true_peak_dbtp <= -1.3, "{output:?}");
    let tag = comment_tag(&tools, &video).expect("étiquette");
    assert!(tag.contains(";capped=1;"), "{tag}");
}

/// Mesure impossible (8 canaux : format non mesuré) : aucun gain, étiquette « unmeasured »,
/// avertissement, et la vidéo est livrée normalement.
#[test]
fn unmeasurable_source_still_delivers_the_video() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let dir = tempdir().unwrap();
    let audio = make_eval_audio(
        &tools,
        dir.path(),
        "huit.wav",
        "0.1*sin(2*PI*997*t)",
        8,
        12.0,
    );
    let (report, video) = render_with_music(&tools, dir.path(), audio);
    let sound = report.sound.expect("bilan sonore");
    assert!(sound.source.is_none() && sound.gain.is_none());
    assert_eq!(
        sound.anomalies.first().map(|a| a.code),
        Some(diaporama_core::loudness::AnomalyCode::Unmeasured)
    );
    assert_eq!(
        comment_tag(&tools, &video).as_deref(),
        Some("cpal-loudness=v1;target=-18.0;status=unmeasured")
    );
}

/// « Vérifier le son de vidéos… » sur une vidéo sans étiquette (produite avant le contrôle).
#[test]
fn checking_an_untagged_video_measures_it() {
    let Some(tools) = ffmpeg_or_skip() else {
        return;
    };
    let dir = tempdir().unwrap();
    let video = dir.path().join("ancienne.mp4");
    let status = Command::new(&tools.ffmpeg)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg("color=c=white:s=320x180:d=6")
        .args(["-f", "lavfi", "-i"])
        .arg("aevalsrc=0.9*sin(2*PI*997*t)|0.9*sin(2*PI*997*t):s=48000:d=6")
        .args(["-c:v", "libx264", "-c:a", "aac", "-shortest"])
        .arg(&video)
        .status()
        .unwrap();
    assert!(status.success());
    let verdict = render::check_video_sound(&tools, &video, &|| false);
    assert!(verdict.tag.is_none());
    assert!(verdict.output.is_some());
    assert!(
        verdict
            .verdict
            .starts_with("Produite avant le contrôle du son."),
        "{}",
        verdict.verdict
    );
    let codes: Vec<_> = verdict.anomalies.iter().map(|a| a.code).collect();
    assert!(codes.contains(&diaporama_core::loudness::AnomalyCode::OutputOff));
}
