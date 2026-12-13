//! `diaporama-cli` : de « dossier d'export Lightroom + musique » à une vidéo MP4, avec le même
//! enchaînement que l'application (`source` → `metadata` → `project` → `audio` → `timeline` →
//! `render`). Sert aux tests de bout en bout, au dépannage et au développement sans Lightroom.
//!
//! Codes de sortie : 0 succès, 1 erreur, 2 usage. Messages en français ; la progression va sur
//! stderr.

mod args;

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use args::{Command, Credits};
use diaporama_core::project::{self, AuthorProposal, CreditsSource, Music, Project};
use diaporama_core::render::{self, Quality, RenderJob, RenderProgress};
use diaporama_core::tags::{self, Confidence};
use diaporama_core::{FPS, audio, output as engine_output, photos, source, timeline};
use tokio_util::sync::CancellationToken;

fn main() {
    let command = match args::parse(std::env::args_os().skip(1)) {
        Ok(Command::Help) => {
            println!("{}", args::USAGE);
            return;
        }
        Ok(command) => command,
        Err(message) => {
            eprintln!("{message}\n\n{}", args::USAGE);
            std::process::exit(2);
        }
    };
    if let Err(message) = run(command) {
        eprintln!("Erreur : {message}");
        std::process::exit(1);
    }
}

fn run(command: Command) -> Result<(), String> {
    let started = Instant::now();
    let tools = render::locate_ffmpeg(None).map_err(|e| e.to_string())?;
    eprintln!("ffmpeg : {}", tools.version);

    let (project, preview, output, ignored, force, skip_unreadable) = match command {
        Command::Folder {
            folder,
            music,
            output,
            preview,
            force,
            skip_unreadable,
            credits,
            title,
            author,
            subtitle,
            look,
        } => {
            let scan = source::scan(&folder).map_err(|e| e.to_string())?;
            let mode = match credits {
                Credits::Lightroom => CreditsSource::Lightroom,
                Credits::None => CreditsSource::Manual,
            };
            let mut project = Project::from_scan(&scan, project::now_rfc3339(), mode);
            if let Some(title) = title {
                project.slideshow.title = title;
            }
            if let Some(author) = author {
                project.slideshow.author = author;
            }
            if let Some(subtitle) = subtitle {
                project.slideshow.subtitle = subtitle;
            }
            // Crédit musical : seulement si les étiquettes du fichier sont complètes.
            let guess = tags::guess_from_file(&music);
            let confirmed = guess.confidence == Confidence::High;
            project.music = Some(Music {
                path: music.to_string_lossy().into_owned(),
                title: confirmed.then(|| guess.title.clone()).flatten(),
                artist: confirmed.then(|| guess.artist.clone()).flatten(),
            });
            look.apply(&mut project.presentation);
            println!("Dossier : {}", folder.display());
            (
                project,
                preview,
                output,
                Some(scan.ignored_count),
                force,
                skip_unreadable,
            )
        }
        Command::Project {
            project: file,
            output,
            preview,
            force,
            skip_unreadable,
            look,
        } => {
            let mut project = project::load_file(&file).map_err(|e| e.to_string())?;
            project.refresh_color_flags();
            look.apply(&mut project.presentation);
            println!("Projet : {}", file.display());
            println!("Dossier : {}", project.source_folder.display());
            (project, preview, output, None, force, skip_unreadable)
        }
        Command::Help => unreachable!("traité dans main"),
    };

    // Une sortie qui existe déjà n'est remplacée qu'avec --force (E1). Les refus du moteur
    // (extension, catalogue, musique, dossier des photos) s'appliquent en plus, ci-dessous puis
    // dans `render()`.
    if output.symlink_metadata().is_ok() && !force {
        return Err(format!(
            "La sortie existe déjà : {}. Choisissez un autre nom ou ajoutez --force pour remplacer cette vidéo.",
            output.display()
        ));
    }

    summary(&project, ignored);

    let issues = project.blocking_issues();
    for issue in &issues {
        eprintln!("Bloquant : {issue}");
    }
    if !issues.is_empty() {
        return Err(
            "Le diaporama ne peut pas être généré. Corrigez avec --title / --author (ou dans le projet).".into(),
        );
    }
    for warning in project.warnings() {
        eprintln!("Avertissement : {warning}");
    }

    let music_path = project
        .music
        .as_ref()
        .map(|m| m.path.clone())
        .filter(|p| !p.trim().is_empty())
        .ok_or("Le projet ne contient aucune musique.")?;
    let music_path = Path::new(&music_path);
    match project.music_credit() {
        Some(credit) => println!("Crédit musical : {credit}"),
        None => println!("Crédit musical : aucun (étiquettes absentes ou non confirmées)."),
    }
    let background = match project.presentation.background {
        diaporama_core::compose::Background::White => "blanc",
        diaporama_core::compose::Background::Black => "noir",
    };
    println!("Fond : {background}");
    if project.has_end_page() {
        println!(
            "Page de fin : {}",
            match (
                project.end_text().replace('\n', " / "),
                project.end_credit()
            ) {
                (t, Some(_)) if t.is_empty() => "crédit musical".to_string(),
                (t, Some(_)) => format!("« {t} » et crédit musical"),
                (t, None) => format!("« {t} »"),
            }
        );
    } else {
        println!("Page de fin : aucune");
    }

    let audio_info = audio::analyze(music_path, 100).map_err(|e| e.to_string())?;
    println!(
        "Musique : {:.3} s au total, {:.3} s audibles ({} Hz, {} canal/canaux)",
        audio_info.duration_s,
        audio_info.audible_duration_s(),
        audio_info.sample_rate,
        audio_info.channels
    );

    let mut inputs = project.render_inputs().map_err(|e| e.to_string())?;
    // F-10 : une photo disparue ou illisible est une erreur, sauf avec --skip-unreadable
    // (jamais de photo retirée en silence).
    if !inputs.skipped.is_empty() && !skip_unreadable {
        let list: Vec<String> = inputs
            .skipped
            .iter()
            .map(|s| format!("{} ({})", s.path.display(), s.reason))
            .collect();
        return Err(format!(
            "Photo(s) disparue(s) ou illisible(s) : {}. Corrigez le dossier, ou ajoutez --skip-unreadable pour les ignorer.",
            list.join(", ")
        ));
    }
    for skipped in &inputs.skipped {
        eprintln!(
            "Photo ignorée (illisible) : {} ({})",
            skipped.path.display(),
            skipped.reason
        );
    }
    // M-11 : toutes les photos se décodent-elles ? Mieux vaut le savoir avant de rendre.
    let undecodable = photos::find_undecodable(&inputs.photos);
    if !undecodable.is_empty() {
        if !skip_unreadable {
            let list: Vec<String> = undecodable.iter().map(|(_, e)| e.to_string()).collect();
            return Err(format!(
                "{} photo(s) illisible(s) : {}. L'export Lightroom est-il terminé ? Ajoutez --skip-unreadable pour les ignorer.",
                list.len(),
                list.join(" ; ")
            ));
        }
        for (_, error) in &undecodable {
            eprintln!("Photo ignorée (illisible) : {error}");
        }
        let bad: std::collections::HashSet<usize> = undecodable.iter().map(|(i, _)| *i).collect();
        let mut index = 0;
        inputs.photos.retain(|_| {
            index += 1;
            !bad.contains(&(index - 1))
        });
        if inputs.photos.is_empty() {
            return Err("Plus aucune photo lisible.".into());
        }
    }
    // E1 : mêmes refus que le moteur, avant les calculs coûteux.
    engine_output::check_output(&output, music_path, &inputs.photos).map_err(|e| e.to_string())?;

    let quality = if preview {
        Quality::Preview
    } else {
        Quality::Final
    };
    let params = timeline::TimelineParams {
        fps: FPS,
        ..timeline::TimelineParams::default()
    };
    let tl = timeline::plan(
        audio_info.slideshow_frames(FPS),
        inputs.photos.len(),
        &params,
    )
    .map_err(|e| e.to_string())?;
    for warning in &tl.warnings {
        eprintln!("Avertissement : {warning:?}");
    }

    let intro = timeline::IntroSpec::default();
    let total_s = intro.total_s() as f64 + tl.duration_s() + inputs.outro.total_s() as f64;
    let (width, height) = quality.size();
    println!(
        "Vidéo prévue : {total_s:.1} s ({} s d'ouverture + {:.1} s de photos + {} s de clôture), {width}x{height}, {} photo(s)",
        intro.total_s(),
        tl.duration_s(),
        inputs.outro.total_s(),
        inputs.photos.len()
    );

    let job = RenderJob {
        audio_path: music_path.to_path_buf(),
        audio_start: audio_info.audible_start,
        audio_end: audio_info.audible_end,
        audio_duration_s: audio_info.audible_duration_s(),
        photos: inputs.photos,
        timeline: tl,
        overlays: inputs.overlays,
        intro,
        outro: inputs.outro,
        quality,
        output: output.clone(),
    };

    let last_percent = AtomicU64::new(u64::MAX);
    let on_progress = |p: RenderProgress| {
        let percent = p.frame * 100 / p.total.max(1);
        if last_percent.swap(percent, Ordering::Relaxed) != percent {
            let eta = p
                .eta_s
                .map(|s| format!(", environ {s:.0} s restantes"))
                .unwrap_or_default();
            eprint!(
                "\rRendu : {percent} % (trame {}/{}{eta})   ",
                p.frame, p.total
            );
        }
    };
    // F-11 : Ctrl-C annule proprement (ffmpeg arrêté, `.part` supprimé par le moteur).
    let cancel = CancellationToken::new();
    {
        let cancel = cancel.clone();
        if let Err(e) = ctrlc::set_handler(move || cancel.cancel()) {
            eprintln!("Avertissement : Ctrl-C non géré ({e}).");
        }
    }
    let result = render::render(&tools, &job, &on_progress, &cancel);
    eprintln!();
    let report = result.map_err(|e| e.to_string())?;

    let size = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
    println!(
        "Terminé : {} ({:.1} Mo), vidéo {:.3} s, audio {:.3} s, {} trames, en {:.1} s.",
        output.display(),
        size as f64 / 1_000_000.0,
        report.video_duration_s,
        report.audio_duration_s,
        report.video_frames,
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

fn summary(project: &Project, ignored: Option<usize>) {
    let total = project.photos.len();
    let used = project.included().count();
    let out_of_sequence: Vec<&str> = project
        .included()
        .filter(|p| p.out_of_sequence())
        .map(|p| p.file.as_str())
        .collect();
    print!("Photos : {used}");
    if used != total {
        print!(" retenues sur {total}");
    }
    if let Some(ignored) = ignored {
        print!(", fichiers ignorés : {ignored}");
    }
    println!(", hors numérotation : {}", out_of_sequence.len());
    if !out_of_sequence.is_empty() {
        println!(
            "  hors numérotation (placées à la fin) : {}",
            out_of_sequence.join(", ")
        );
    }
    println!("Titre du diaporama : « {} »", project.slideshow.title);
    if project.credits_source == CreditsSource::Lightroom {
        match project::propose_author(&project.photos) {
            AuthorProposal::None => println!("Auteur proposé : aucun dans les photos"),
            AuthorProposal::Single(name) => println!("Auteur proposé : « {name} »"),
            AuthorProposal::Majority {
                name,
                count,
                others,
            } => {
                let others: Vec<String> = others
                    .iter()
                    .map(|(n, c)| format!("« {n} » ({c})"))
                    .collect();
                println!(
                    "Auteur proposé : « {name} » (auteur le plus fréquent : {count} photo(s) ; autres : {})",
                    others.join(", ")
                );
            }
        }
    }
    println!("Auteur du diaporama : « {} »", project.slideshow.author);
    if !project.slideshow.subtitle.is_empty() {
        println!("Sous-titre : « {} »", project.slideshow.subtitle);
    }
    let without_title = project
        .included()
        .filter(|p| p.title.as_deref().is_none_or(str::is_empty))
        .count();
    println!("Photos sans titre : {without_title}");
}
