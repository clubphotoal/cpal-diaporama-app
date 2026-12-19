//! CPAL Diaporama : application Tauri (phase 3). La logique est dans `state` (indépendante de
//! Tauri, testée sans fenêtre) ; `commands` ne fait que l'exposer à l'interface.

pub mod commands;
pub mod images;
pub mod instance;
pub mod journal;
pub mod logging;
pub mod paths;
pub mod preset;
pub mod recent;
pub mod render_job;
pub mod state;
pub mod updates;
pub mod views;

#[cfg(test)]
mod ipc_tests;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use crate::paths::Paths;
use crate::state::Backend;

pub const fn os_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

/// Garde des journaux, conservé jusqu'à la fin du programme.
struct LogGuard(#[allow(dead_code)] Option<tracing_appender::non_blocking::WorkerGuard>);

/// Verrou d'instance unique, conservé jusqu'à la fin du programme.
struct InstanceGuard(std::sync::Mutex<Option<instance::InstanceLock>>);

/// Libère le verrou avant un redémarrage (la nouvelle instance doit pouvoir le prendre).
pub(crate) fn release_instance_lock<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(guard) = app.try_state::<InstanceGuard>()
        && let Ok(mut lock) = guard.0.lock()
    {
        lock.take();
    }
}

/// Une seule confirmation de fermeture à la fois.
static CLOSE_ASKED: AtomicBool = AtomicBool::new(false);

/// Un rendu est en cours : demande confirmation avant de quitter (fermeture de la fenêtre ou
/// demande de sortie du système, F-4). Le fichier partiel est de toute façon supprimé, jamais
/// laissé au nom final.
fn ask_quit(app: &tauri::AppHandle, backend: Arc<Backend>) {
    if CLOSE_ASKED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    app.clone()
        .dialog()
        .message(
            "Une vidéo est en cours de création. Quitter quand même ? La création sera annulée.",
        )
        .title("Fermeture")
        .buttons(MessageDialogButtons::YesNo)
        .show(move |yes| {
            CLOSE_ASKED.store(false, Ordering::SeqCst);
            if yes {
                backend.cancel_render();
                // Laisse au rendu le temps de supprimer son fichier partiel.
                for _ in 0..50 {
                    if !backend.is_rendering() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                app.exit(0);
            }
        });
}

fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            let app = window.app_handle().clone();
            let Some(backend) = app.try_state::<Arc<Backend>>() else {
                return;
            };
            let backend = Arc::clone(&*backend);
            if backend.is_rendering() {
                api.prevent_close();
                ask_quit(&app, backend);
            }
        }
        tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
            // Un dossier (ou un JPEG, donc son dossier) ouvre un projet ; le reste est refusé
            // avec un message (événement `folder-drop-refused`).
            match paths::classify_drop(paths) {
                Some(paths::DropOutcome::Folder(folder)) => {
                    let _ = window.emit("folder-dropped", folder.to_string_lossy().into_owned());
                }
                Some(paths::DropOutcome::Refused(message)) => {
                    let _ = window.emit("folder-drop-refused", message);
                }
                None => {}
            }
        }
        _ => {}
    }
}

/// Demande de sortie du système (Cmd+Q, « Quitter ») : même confirmation que la fermeture de la
/// fenêtre si un rendu est en cours (F-4). Une sortie demandée par le code (`exit(code)`) passe.
fn on_run_event(app: &tauri::AppHandle, event: tauri::RunEvent) {
    if let tauri::RunEvent::ExitRequested { api, code, .. } = event
        && code.is_none()
        && let Some(backend) = app.try_state::<Arc<Backend>>()
        && backend.is_rendering()
    {
        api.prevent_exit();
        ask_quit(app, Arc::clone(&*backend));
    }
}

/// Une autre instance tient le verrou : message clair, puis fermeture, sans fenêtre ni accès aux
/// données.
fn run_notice(mut context: tauri::Context<tauri::Wry>) {
    context.config_mut().app.windows.clear();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            app.dialog()
                .message(instance::ALREADY_RUNNING)
                .title("CPAL Diaporama")
                .buttons(MessageDialogButtons::Ok)
                .show(move |_| handle.exit(0));
            Ok(())
        })
        .run(context)
        .expect("erreur lors du lancement de l'application Tauri");
}

/// Greffon de mises à jour : la clé publique vient du code (la configuration ne porte qu'une
/// valeur vide) et aucun appel ne vient de l'interface (aucune permission `updater:*`).
fn updater_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry, tauri_plugin_updater::Config> {
    tauri_plugin_updater::Builder::new()
        .pubkey(updates::UPDATER_PUBKEY)
        .build()
}

pub fn run(context: tauri::Context<tauri::Wry>) {
    // Instance unique (audit E2) : verrou dans le dossier des données, avant tout accès à celles-ci.
    let early_root = diaporama_core::data_root();
    let mut early_lock = None;
    let mut lock_error = None;
    if let Some(root) = &early_root {
        match instance::InstanceLock::acquire(root) {
            Ok(lock) => early_lock = Some(lock),
            Err(instance::LockError::Busy) => return run_notice(context),
            Err(instance::LockError::Io(e)) => lock_error = Some(e.to_string()),
        }
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(updater_plugin())
        .setup(move |app| {
            let data_root = early_root
                .unwrap_or_else(|| app.path().app_data_dir().expect("dossier des données"));
            let cache = app.path().app_cache_dir()?;
            let paths = Paths::new(data_root.clone(), cache);
            app.manage(LogGuard(logging::init(&paths.logs_dir())));
            if let Some(e) = &lock_error {
                tracing::warn!("verrou d'instance unique indisponible : {e}");
            }
            if early_lock.is_none() && lock_error.is_none() {
                // Cas rare : pas de dossier de données standard, repli sur celui de Tauri.
                match instance::InstanceLock::acquire(&data_root) {
                    Ok(lock) => early_lock = Some(lock),
                    Err(instance::LockError::Busy) => {
                        let handle = app.handle().clone();
                        app.dialog()
                            .message(instance::ALREADY_RUNNING)
                            .title("CPAL Diaporama")
                            .buttons(MessageDialogButtons::Ok)
                            .show(move |_| handle.exit(0));
                        return Ok(());
                    }
                    Err(instance::LockError::Io(e)) => {
                        tracing::warn!("verrou d'instance unique indisponible : {e}");
                    }
                }
            }
            app.manage(InstanceGuard(std::sync::Mutex::new(early_lock.take())));
            let backend = Arc::new(Backend::new(paths));
            backend.startup_cleanup();
            // F-2 : ancien fichier temporaire fixe de la v1.0 dans les paramètres de Lightroom.
            preset::cleanup_orphan_tmp(preset::current_presets_dir().as_deref());
            app.manage(backend);
            Ok(())
        })
        .on_window_event(on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::set_default_author,
            commands::clear_cache,
            commands::open_logs,
            commands::open_releases,
            commands::open_link,
            commands::preset_status,
            commands::install_preset,
            commands::save_preset_file,
            commands::new_project,
            commands::recent_projects,
            commands::forget_project,
            commands::open_project,
            commands::reread_folder,
            commands::thumbnail,
            commands::set_photo_title,
            commands::suggest_missing_titles,
            commands::accept_suggested_titles,
            commands::reorder,
            commands::exclude,
            commands::set_credits_source,
            commands::set_slideshow,
            commands::set_presentation,
            commands::preview_title_page,
            commands::preview_end_page,
            commands::preview_photo,
            commands::choose_music,
            commands::music_info,
            commands::set_music_tags,
            commands::measure_music,
            commands::check_videos_sound,
            commands::cancel_sound_check,
            commands::render_preview,
            commands::create_video,
            commands::cancel_render,
            commands::open_file,
            commands::reveal_file,
            commands::update_status,
            commands::set_update_mode,
            commands::check_update,
            commands::skip_update,
            commands::install_update,
            commands::restart_app,
        ])
        .build(context)
        .expect("erreur lors du lancement de l'application Tauri");
    app.run(on_run_event);
}
