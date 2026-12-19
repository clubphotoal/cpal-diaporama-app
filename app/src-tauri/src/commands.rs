//! Commandes Tauri : de fines enveloppes autour de `Backend` (voir `state.rs`). Les noms, les
//! paramètres et les types de retour correspondent à `app/src/lib/api.ts` / `api.tauri.ts`. Les
//! erreurs sont des messages en français. Le travail lourd s'exécute hors du fil de l'interface
//! (`spawn_blocking`, ou `command(async)` pour les commandes qui prennent le verrou de l'état : aucune ne bloque le fil principal). Les fenêtres de choix (dossier, musique, enregistrement) sont ouvertes par
//! l'interface avec le greffon `dialog` ; tout chemin reçu ici est revalidé. Seule exception :
//! « Vérifier le son de vidéos… » (`check_videos_sound`), dont la boîte de sélection est ouverte
//! ici, côté Rust (aucun chemin ne vient de l'interface).

use std::path::PathBuf;
use std::sync::Arc;

use diaporama_core::project::{Presentation, Slideshow};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use tauri_plugin_opener::OpenerExt;

use crate::preset::{self, PresetStatus};
use crate::recent::RecentProject;
use crate::state::{Backend, JobKind};
use crate::updates::{self, UpdateMode};
use crate::views::{
    AppInfo, MusicSound, MusicView, ProgressEvent, ProjectView, RereadResult, SuggestResult,
    UpdateStatus, VideoSoundCheck,
};

type CmdResult<T> = Result<T, String>;
type Shared<'a> = State<'a, Arc<Backend>>;

/// Page des versions (« Vérifier les mises à jour »).
pub const RELEASES_URL: &str = "https://github.com/clubphotoal/cpal-diaporama-app/releases";

/// Liens de la fenêtre « À propos ». L'interface ne transmet que le nom du lien, jamais une
/// adresse : seules ces adresses fixes peuvent être ouvertes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalLink {
    /// Site web du Club photo AL.
    Club,
    /// Courriel au club (ouvre le logiciel de messagerie).
    Contact,
    /// Code source de l'application.
    Source,
}

impl ExternalLink {
    pub fn url(self) -> &'static str {
        match self {
            ExternalLink::Club => "https://www.clubphotoal.com",
            ExternalLink::Contact => "mailto:information@clubphotoal.com",
            ExternalLink::Source => "https://github.com/clubphotoal/cpal-diaporama-app",
        }
    }
}

/// Exécute `f` sur un fil du pool de calcul (les commandes lourdes ne bloquent pas l'interface).
async fn blocking<T, F>(state: &Shared<'_>, f: F) -> CmdResult<T>
where
    T: Send + 'static,
    F: FnOnce(&Backend) -> CmdResult<T> + Send + 'static,
{
    let backend = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || f(&backend))
        .await
        .map_err(|e| format!("Erreur interne : {e}"))?
}

fn opener_error(e: impl std::fmt::Display) -> String {
    format!("Impossible d'ouvrir ce fichier : {e}")
}

// --- Application -------------------------------------------------------------------------------

#[tauri::command(async)]
pub fn app_info(app: AppHandle, state: Shared<'_>) -> CmdResult<AppInfo> {
    Ok(state.app_info(app.path().video_dir().ok()))
}

#[tauri::command]
pub async fn clear_cache(state: Shared<'_>) -> CmdResult<()> {
    blocking(&state, |b| b.clear_cache()).await
}

#[tauri::command(async)]
pub fn open_logs(app: AppHandle, state: Shared<'_>) -> CmdResult<()> {
    let dir = state.paths.logs_dir();
    std::fs::create_dir_all(&dir).map_err(opener_error)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(opener_error)
}

#[tauri::command]
pub fn open_releases(app: AppHandle) -> CmdResult<()> {
    app.opener()
        .open_url(RELEASES_URL, None::<&str>)
        .map_err(|e| format!("Impossible d'ouvrir le navigateur : {e}"))
}

#[tauri::command]
pub fn open_link(app: AppHandle, link: ExternalLink) -> CmdResult<()> {
    app.opener().open_url(link.url(), None::<&str>).map_err(|e| match link {
        ExternalLink::Contact => {
            format!("Impossible d'ouvrir le logiciel de messagerie : {e}. Écrivez à information@clubphotoal.com.")
        }
        _ => format!("Impossible d'ouvrir le navigateur : {e}"),
    })
}

/// Auteur par défaut des diaporamas (« Paramètres ») ; rend la valeur enregistrée.
#[tauri::command(async)]
pub fn set_default_author(state: Shared<'_>, author: String) -> CmdResult<String> {
    Ok(state.set_default_author(&author))
}

// --- Mises à jour (voir `updates.rs`) --------------------------------------------------------

/// État des mises à jour. Jamais de réseau.
#[tauri::command(async)]
pub fn update_status(state: Shared<'_>) -> CmdResult<UpdateStatus> {
    Ok(state.update_status())
}

/// Enregistre le choix de l'usager (`ask`, `off`, `stable`, `beta`). Jamais de réseau.
#[tauri::command(async)]
pub fn set_update_mode(state: Shared<'_>, mode: UpdateMode) -> CmdResult<UpdateStatus> {
    Ok(state.set_update_mode(mode))
}

/// Vérifie les mises à jour. Automatique : réseau seulement en mode stable ou bêta, si prises en
/// charge, une fois par 24 h. Manuelle (bouton) : dans tous les modes, 60 s d'écart.
#[tauri::command]
pub async fn check_update<R: Runtime>(
    app: AppHandle<R>,
    state: Shared<'_>,
    manual: bool,
) -> CmdResult<UpdateStatus> {
    updates::check(&app, state.inner(), manual).await
}

/// « Ignorer cette version ».
#[tauri::command(async)]
pub fn skip_update(state: Shared<'_>, version: String) -> CmdResult<UpdateStatus> {
    state.skip_update(&version)
}

/// Télécharge et installe la mise à jour trouvée (événement `update://progress`).
#[tauri::command]
pub async fn install_update<R: Runtime>(app: AppHandle<R>, state: Shared<'_>) -> CmdResult<()> {
    updates::install(&app, state.inner()).await
}

/// Relance l'application après l'installation. Refusée pendant un rendu.
#[tauri::command(async)]
pub fn restart_app<R: Runtime>(app: AppHandle<R>, state: Shared<'_>) -> CmdResult<()> {
    if state.is_rendering() {
        return Err(updates::MSG_RENDERING.into());
    }
    // Libère le verrou d'instance unique : la nouvelle instance démarre avant la fin de celle-ci.
    crate::release_instance_lock(&app);
    app.restart()
}

// --- Paramètre d'export Lightroom ----------------------------------------------------------------

#[tauri::command(async)]
pub fn preset_status() -> CmdResult<PresetStatus> {
    Ok(preset::status(preset::current_presets_dir().as_deref()))
}

#[tauri::command(async)]
pub fn install_preset(state: Shared<'_>) -> CmdResult<PresetStatus> {
    // F-1 : une version personnalisée est sauvegardée dans les données de l'application, jamais
    // dans le dossier des paramètres de Lightroom.
    let backup = state.paths.data_root.join("preset-backup");
    preset::install(preset::current_presets_dir().as_deref(), Some(&backup))
}

#[tauri::command(async)]
pub fn save_preset_file(path: String) -> CmdResult<()> {
    preset::save_to(&PathBuf::from(path))
}

// --- Projet ----------------------------------------------------------------------------------

#[tauri::command(async)]
pub fn new_project(state: Shared<'_>) -> CmdResult<()> {
    state.new_project();
    Ok(())
}

#[tauri::command]
pub async fn recent_projects(state: Shared<'_>) -> CmdResult<Vec<RecentProject>> {
    blocking(&state, |b| Ok(b.recent_projects())).await
}

#[tauri::command]
pub async fn forget_project(source_folder: String, state: Shared<'_>) -> CmdResult<()> {
    blocking(&state, move |b| b.forget_project(&source_folder)).await
}

#[tauri::command]
pub async fn open_project(folder: String, state: Shared<'_>) -> CmdResult<ProjectView> {
    blocking(&state, move |b| b.open_project(&folder)).await
}

#[tauri::command]
pub async fn reread_folder(state: Shared<'_>) -> CmdResult<RereadResult> {
    blocking(&state, |b| b.reread_folder()).await
}

// --- Photos ------------------------------------------------------------------------------------

#[tauri::command]
pub async fn thumbnail(file: String, size: u32, state: Shared<'_>) -> CmdResult<String> {
    blocking(&state, move |b| b.thumbnail(&file, size)).await
}

#[tauri::command(async)]
pub fn set_photo_title(file: String, title: String, state: Shared<'_>) -> CmdResult<()> {
    state.set_photo_title(&file, &title)
}

#[tauri::command(async)]
pub fn suggest_missing_titles(state: Shared<'_>) -> CmdResult<SuggestResult> {
    state.suggest_missing_titles()
}

#[tauri::command(async)]
pub fn accept_suggested_titles(files: Vec<String>, state: Shared<'_>) -> CmdResult<()> {
    state.accept_suggested_titles(&files)
}

#[tauri::command(async)]
pub fn reorder(files: Vec<String>, state: Shared<'_>) -> CmdResult<()> {
    state.reorder(&files)
}

#[tauri::command(async)]
pub fn exclude(file: String, excluded: bool, state: Shared<'_>) -> CmdResult<()> {
    state.exclude(&file, excluded)
}

#[tauri::command]
pub async fn set_credits_source(mode: String, state: Shared<'_>) -> CmdResult<ProjectView> {
    blocking(&state, move |b| b.set_credits_source(&mode)).await
}

// --- Présentation ------------------------------------------------------------------------------

#[tauri::command(async)]
pub fn set_slideshow(
    slideshow: Slideshow,
    author_confirmed: bool,
    state: Shared<'_>,
) -> CmdResult<()> {
    state.set_slideshow(&slideshow, author_confirmed)
}

#[tauri::command(async)]
pub fn set_presentation(presentation: Presentation, state: Shared<'_>) -> CmdResult<()> {
    state.set_presentation(&presentation)
}

#[tauri::command]
pub async fn preview_title_page(state: Shared<'_>) -> CmdResult<String> {
    blocking(&state, |b| b.preview_title_page()).await
}

#[tauri::command]
pub async fn preview_end_page(state: Shared<'_>) -> CmdResult<Option<String>> {
    blocking(&state, |b| b.preview_end_page()).await
}

#[tauri::command]
pub async fn preview_photo(index: usize, state: Shared<'_>) -> CmdResult<String> {
    blocking(&state, move |b| b.preview_photo(index)).await
}

// --- Musique -----------------------------------------------------------------------------------

#[tauri::command]
pub async fn choose_music(path: String, state: Shared<'_>) -> CmdResult<MusicView> {
    blocking(&state, move |b| b.choose_music(&path)).await
}

#[tauri::command(async)]
pub fn music_info(state: Shared<'_>) -> CmdResult<Option<MusicView>> {
    Ok(state.music_info())
}

#[tauri::command(async)]
pub fn set_music_tags(
    title: String,
    artist: String,
    confirmed: bool,
    state: Shared<'_>,
) -> CmdResult<()> {
    state.set_music_tags(&title, &artist, confirmed)
}

#[tauri::command]
pub async fn measure_music(state: Shared<'_>) -> CmdResult<MusicSound> {
    blocking(&state, |b| b.measure_music()).await
}

// --- Vidéo -------------------------------------------------------------------------------------

#[tauri::command]
pub async fn render_preview(app: AppHandle, state: Shared<'_>) -> CmdResult<()> {
    let backend = Arc::clone(state.inner());
    // La préparation lit les en-têtes des photos : hors du fil de l'interface.
    tauri::async_runtime::spawn_blocking(move || {
        let handle = app.clone();
        let emit: Arc<dyn Fn(ProgressEvent) + Send + Sync> = Arc::new(move |event| {
            let _ = handle.emit("render-progress", event);
        });
        backend.start_render(JobKind::Preview, None, emit)
    })
    .await
    .map_err(|e| format!("Erreur interne : {e}"))?
}

#[tauri::command]
pub async fn create_video(output: String, app: AppHandle, state: Shared<'_>) -> CmdResult<()> {
    let backend = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let handle = app.clone();
        let emit: Arc<dyn Fn(ProgressEvent) + Send + Sync> = Arc::new(move |event| {
            let _ = handle.emit("render-progress", event);
        });
        backend.start_render(JobKind::Video, Some(&output), emit)
    })
    .await
    .map_err(|e| format!("Erreur interne : {e}"))?
}

#[tauri::command(async)]
pub fn cancel_render(state: Shared<'_>) -> CmdResult<()> {
    state.cancel_render();
    Ok(())
}

#[tauri::command(async)]
pub fn open_file(path: String, app: AppHandle, state: Shared<'_>) -> CmdResult<()> {
    let real = state.check_openable(&path)?;
    app.opener()
        .open_path(real.to_string_lossy(), None::<&str>)
        .map_err(opener_error)
}

#[tauri::command(async)]
pub fn reveal_file(path: String, app: AppHandle, state: Shared<'_>) -> CmdResult<()> {
    let real = state.check_openable(&path)?;
    app.opener().reveal_item_in_dir(real).map_err(opener_error)
}

// --- Niveau sonore du club (D-40) ----------------------------------------------------------------

/// Extensions proposées par la boîte « Vérifier le son de vidéos… ».
const VIDEO_EXTENSIONS: [&str; 5] = ["mp4", "mov", "m4v", "mkv", "avi"];

/// « Vérifier le son de vidéos… » : la boîte de sélection multiple est ouverte ici, côté Rust (aucun
/// chemin ne vient de l'interface), puis chaque fichier est contrôlé (`Backend::check_videos_sound`).
/// Progression : événement `sound://progress`. Rien n'est conservé ; pas de balayage de dossier.
/// `Ok(None)` : boîte fermée sans choix, ou vérification annulée (`cancel_sound_check`).
#[tauri::command]
pub async fn check_videos_sound(
    app: AppHandle,
    state: Shared<'_>,
) -> CmdResult<Option<Vec<VideoSoundCheck>>> {
    use tauri_plugin_dialog::DialogExt;

    let dialog_app = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        dialog_app
            .dialog()
            .file()
            .set_title("Vérifier le son de vidéos")
            .add_filter("Vidéos", &VIDEO_EXTENSIONS)
            .blocking_pick_files()
    })
    .await
    .map_err(|e| format!("Erreur interne : {e}"))?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let paths: Vec<PathBuf> = picked
        .into_iter()
        .filter_map(|f| f.into_path().ok())
        .collect();
    blocking(&state, move |b| {
        b.check_videos_sound(&paths, &|progress| {
            let _ = app.emit("sound://progress", progress);
        })
    })
    .await
}

#[tauri::command]
pub fn cancel_sound_check(state: Shared<'_>) {
    state.cancel_sound_check();
}

#[cfg(test)]
mod tests {
    use super::ExternalLink;

    #[test]
    fn liens_a_propos_fixes() {
        let lire = |nom: &str| serde_json::from_str::<ExternalLink>(&format!("\"{nom}\"")).unwrap();
        assert_eq!(lire("club").url(), "https://www.clubphotoal.com");
        assert_eq!(lire("contact").url(), "mailto:information@clubphotoal.com");
        assert_eq!(
            lire("source").url(),
            "https://github.com/clubphotoal/cpal-diaporama-app"
        );
        // Une adresse envoyée par l'interface n'est jamais acceptée.
        assert!(serde_json::from_str::<ExternalLink>("\"https://exemple.test\"").is_err());
    }
}
