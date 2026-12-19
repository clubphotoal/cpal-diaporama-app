//! État de l'application et logique des commandes, indépendants de Tauri (donc testables sans
//! fenêtre) : projet courant, musique de la session, réglages, ffmpeg, rendu en cours.
//!
//! Règles : le projet est écrit (atomiquement) à chaque modification ; le dossier source n'est
//! jamais modifié ; tout nom de fichier venu de l'interface est validé (`paths`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use diaporama_core::audio::{self, AudioInfo};
use diaporama_core::loudness;
use diaporama_core::metadata::MAX_STRING_CHARS;
use diaporama_core::photos::{self, ExternalPhoto, PhotoItem};
use diaporama_core::project::{
    self, AuthorProposal, CreditsSource, LoadOutcome, Music, Presentation, Project, Slideshow,
};
use diaporama_core::render::{self, FfmpegTools};
use diaporama_core::settings::{self, Settings};
use diaporama_core::{source, tags, text};
use tokio_util::sync::CancellationToken;

use crate::images;
use crate::journal;
use crate::paths::{self, Paths};
use crate::recent::{self, RecentProject};
use crate::updates::{self, UpdateMode};
use crate::views::{
    self, AppInfo, JobName, MusicSound, MusicView, ProgressEvent, ProjectView, RereadResult,
    SoundProgress, SuggestResult, UpdateInfo, UpdateStatus, VideoSoundCheck,
};

type Res<T> = Result<T, String>;

const WAVEFORM_BUCKETS: usize = 160;
const MAX_TITLE_CHARS: usize = 200;
/// Au-delà, le dossier d'images d'aperçu est vidé avant d'écrire.
const MAX_STAGE_FILES: usize = 300;
const AUDIO_EXTENSIONS: [&str; 7] = ["mp3", "flac", "wav", "ogg", "oga", "m4a", "aac"];

pub const MSG_NO_PROJECT: &str = "Choisissez d'abord un dossier d'images.";
const MSG_RENDERING: &str = "Une création de vidéo est en cours. Attendez la fin ou annulez-la.";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Limite le nombre de calculs d'images simultanés (2 cœurs : l'interface doit rester fluide).
struct Gate {
    permits: Mutex<usize>,
    cv: Condvar,
}

struct GatePermit<'a>(&'a Gate);

impl Gate {
    fn new(n: usize) -> Self {
        Self {
            permits: Mutex::new(n),
            cv: Condvar::new(),
        }
    }

    fn acquire(&self) -> GatePermit<'_> {
        let mut n = lock(&self.permits);
        while *n == 0 {
            n = self.cv.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        *n -= 1;
        GatePermit(self)
    }
}

impl Drop for GatePermit<'_> {
    fn drop(&mut self) {
        *lock(&self.0.permits) += 1;
        self.0.cv.notify_one();
    }
}

/// Musique choisie dans la session : indépendante du projet (recopiée dans le projet ouvert).
#[derive(Clone)]
struct SessionMusic {
    info: AudioInfo,
    title: Option<String>,
    artist: Option<String>,
    confirmed: bool,
    /// Copie dans le cache pour la lecture dans l'interface.
    playback: Option<PathBuf>,
}

struct Session {
    project: Project,
    dir: PathBuf,
    id: String,
    items: HashMap<String, PhotoItem>,
    ignored: usize,
    author_confirmed: bool,
}

struct Inner {
    settings: Settings,
    /// Faux tant que la lecture de `settings.json` a échoué (F-5) : on n'écrit alors rien.
    settings_loaded: bool,
    tools: Result<FfmpegTools, String>,
    session: Option<Session>,
    music: Option<SessionMusic>,
    /// Fichiers produits par l'application que l'interface peut ouvrir (`open_file`).
    outputs: HashSet<PathBuf>,
}

/// Drapeau « installation en cours », relâché à la sortie.
pub struct InstallGuard<'a>(&'a AtomicBool);

impl Drop for InstallGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub struct Backend {
    pub paths: Paths,
    inner: Mutex<Inner>,
    /// Mise à jour trouvée par la dernière vérification (installée par `install_update`).
    pending_update: Mutex<Option<tauri_plugin_updater::Update>>,
    /// Mise à jour déjà installée (macOS) : il ne reste qu'à redémarrer, rien n'est retéléchargé.
    installed_update: Mutex<Option<UpdateInfo>>,
    /// Une installation est en cours : exclut un rendu et une seconde installation.
    installing: AtomicBool,
    /// Le canal vient de changer : une vérification est permise après 60 s (au lieu de 24 h).
    update_recheck: AtomicBool,
    render_token: Mutex<Option<CancellationToken>>,
    /// Annulation de « Vérifier le son de vidéos… » en cours.
    sound_check_token: Mutex<Option<CancellationToken>>,
    rendering: AtomicBool,
    /// Pris par le démarrage d'un rendu et par `clear_cache` : l'un exclut l'autre (F-7).
    render_lock: Mutex<()>,
    /// Génération du projet courant : change à chaque modification, ouverture ou nouveau
    /// projet (M-9 : un aperçu lancé avant une modification est « périmé »).
    project_gen: AtomicU64,
    /// Ouvertures de projet traitées une par une, dans l'ordre des demandes (M-8).
    open_queue: TurnQueue,
    gate: Gate,
}

/// File d'attente par tickets : `wait` rend la main quand tous les tickets précédents sont finis.
struct TurnQueue {
    next: AtomicU64,
    serving: Mutex<u64>,
    cv: Condvar,
}

struct Turn<'a> {
    queue: &'a TurnQueue,
}

impl TurnQueue {
    fn new() -> Self {
        Self {
            next: AtomicU64::new(0),
            serving: Mutex::new(0),
            cv: Condvar::new(),
        }
    }

    /// Prend un ticket maintenant ; l'appel bloque jusqu'à son tour.
    fn wait(&self) -> Turn<'_> {
        let ticket = self.next.fetch_add(1, Ordering::SeqCst);
        let mut serving = lock(&self.serving);
        while *serving != ticket {
            serving = self.cv.wait(serving).unwrap_or_else(|e| e.into_inner());
        }
        Turn { queue: self }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *lock(&self.queue.serving) += 1;
        self.queue.cv.notify_all();
    }
}

/// Droit d'effectuer un rendu (M-16) : tant que cette valeur existe, `rendering` est vrai et le
/// jeton d'annulation est publié. Elle est libérée quoi qu'il arrive (erreur, panique) ; elle
/// efface alors l'entrée du journal du fichier de travail.
pub struct RenderSlot {
    backend: Arc<Backend>,
    pub token: CancellationToken,
    journaled: bool,
}

impl Drop for RenderSlot {
    fn drop(&mut self) {
        if self.journaled {
            journal::clear(&self.backend.paths.data_root);
        }
        *lock(&self.backend.render_token) = None;
        self.backend.rendering.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    Preview,
    Video,
}

impl JobKind {
    fn name(self) -> JobName {
        match self {
            Self::Preview => JobName::Preview,
            Self::Video => JobName::Video,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Fonctions pures

/// Texte saisi : NFC, espaces de bord retirés, caractères de contrôle retirés, longueur bornée.
pub fn clean_text(value: &str, max_chars: usize) -> String {
    let filtered: String = value.chars().filter(|c| !c.is_control()).collect();
    text::nfc(filtered.trim()).chars().take(max_chars).collect()
}

/// Nouvel ordre : les photos retenues prennent, dans l'ordre demandé, les places des photos
/// retenues ; les photos retirées gardent la leur. `files` doit contenir exactement les photos
/// retenues.
pub fn apply_order(project: &mut Project, files: &[String]) -> Res<()> {
    let kept: HashSet<&str> = project
        .photos
        .iter()
        .filter(|p| !p.excluded)
        .map(|p| p.file.as_str())
        .collect();
    let given: HashSet<&str> = files.iter().map(String::as_str).collect();
    if files.len() != kept.len() || given != kept {
        return Err("L'ordre des photos ne correspond pas aux photos du diaporama.".into());
    }
    let by_file: HashMap<String, project::ProjectPhoto> = project
        .photos
        .iter()
        .map(|p| (p.file.clone(), p.clone()))
        .collect();
    let mut rebuilt = project.photos.clone();
    let slots = project
        .photos
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.excluded)
        .map(|(i, _)| i);
    for (slot, file) in slots.zip(files) {
        rebuilt[slot] = by_file[file].clone();
    }
    for (i, p) in rebuilt.iter_mut().enumerate() {
        p.order = i as u32 + 1;
    }
    project.photos = rebuilt;
    Ok(())
}

fn music_to_project(music: &SessionMusic) -> Music {
    let credit = |v: &Option<String>| v.clone().filter(|_| music.confirmed);
    Music {
        path: music.info.path.to_string_lossy().into_owned(),
        title: credit(&music.title),
        artist: credit(&music.artist),
    }
}

fn music_view(music: &SessionMusic) -> MusicView {
    MusicView {
        path: music.info.path.to_string_lossy().into_owned(),
        file_name: music
            .info
            .path
            .file_name()
            .map(|n| text::nfc(&n.to_string_lossy()))
            .unwrap_or_default(),
        duration_s: music.info.duration_s,
        audible_duration_s: music.info.audible_duration_s(),
        audible_start_s: music.info.audible_start_s(),
        waveform: music.info.waveform.clone(),
        title: music.title.clone(),
        artist: music.artist.clone(),
        tags_confirmed: music.confirmed,
        playback_path: music
            .playback
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
    }
}

fn file_mtime(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// Lit les en-têtes de toutes les photos du projet (taille, orientation, date de prise de vue).
fn probe_items(project: &Project) -> HashMap<String, PhotoItem> {
    let files: Vec<ExternalPhoto> = project
        .photos
        .iter()
        .map(|p| ExternalPhoto {
            path: project.photo_path(p),
            id: Some(p.file.clone()),
            author: None,
            title: None,
        })
        .collect();
    photos::from_files(&project.source_folder, files, "")
        .map(|set| {
            set.photos
                .into_iter()
                .filter_map(|item| Some((item.id.clone()?, item)))
                .collect()
        })
        .unwrap_or_default()
}

fn has_credits_in_files(project: &Project) -> bool {
    project
        .photos
        .iter()
        .any(|p| p.title.is_some() || p.creator.is_some())
}

/// Par défaut, l'auteur n'est « confirmé » que s'il n'y a pas d'ambiguïté (D-33).
fn author_needs_confirmation(project: &Project) -> bool {
    project.credits_source == CreditsSource::Lightroom
        && matches!(
            project::propose_author(&project.photos),
            AuthorProposal::Majority { .. }
        )
}

fn ui_state_path(dir: &Path) -> PathBuf {
    dir.join("ui.json")
}

fn read_author_confirmed(dir: &Path) -> Option<bool> {
    let text = std::fs::read_to_string(ui_state_path(dir)).ok()?;
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()?
        .get("author_confirmed")?
        .as_bool()
}

fn write_author_confirmed(dir: &Path, confirmed: bool) {
    let json = serde_json::json!({ "author_confirmed": confirmed }).to_string();
    let _ = std::fs::create_dir_all(dir);
    let path = ui_state_path(dir);
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn trim_dir(dir: &Path, max: usize) {
    if std::fs::read_dir(dir).is_ok_and(|d| d.count() > max) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn current_month_year() -> (u32, i32) {
    // `now_rfc3339` : « 2026-11-29T19:03:00Z ».
    let now = project::now_rfc3339();
    let year = now.get(0..4).and_then(|y| y.parse().ok()).unwrap_or(2026);
    let month = now.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    (month, year)
}

// ---------------------------------------------------------------------------------------------

impl Backend {
    pub fn new(paths: Paths) -> Self {
        let (settings, loaded) = match settings::load(&paths.data_root) {
            Ok(s) => (s, true),
            Err(e) => {
                // F-5 : réglages par défaut en mémoire, mais jamais écrits sur le fichier.
                tracing::warn!("réglages illisibles, aucun enregistrement : {e}");
                (Settings::default(), false)
            }
        };
        let tools = locate_tools(&settings);
        let backend = Self::with_parts(paths, settings, tools);
        lock(&backend.inner).settings_loaded = loaded;
        backend
    }

    pub fn with_parts(paths: Paths, settings: Settings, tools: Res<FfmpegTools>) -> Self {
        Self {
            paths,
            inner: Mutex::new(Inner {
                settings,
                settings_loaded: true,
                tools,
                session: None,
                music: None,
                outputs: HashSet::new(),
            }),
            pending_update: Mutex::new(None),
            installed_update: Mutex::new(None),
            installing: AtomicBool::new(false),
            update_recheck: AtomicBool::new(false),
            render_token: Mutex::new(None),
            sound_check_token: Mutex::new(None),
            rendering: AtomicBool::new(false),
            render_lock: Mutex::new(()),
            project_gen: AtomicU64::new(0),
            open_queue: TurnQueue::new(),
            gate: Gate::new(2),
        }
    }

    pub fn is_rendering(&self) -> bool {
        self.rendering.load(Ordering::SeqCst)
    }

    /// Au lancement : aperçus et copies de musique de la session précédente, et le seul fichier
    /// de travail journalisé d'un rendu interrompu (audit E2 : jamais de nettoyage par motif
    /// dans le dossier de sortie). À appeler une fois le verrou d'instance unique acquis.
    pub fn startup_cleanup(&self) {
        let _ = std::fs::remove_dir_all(self.paths.previews_dir());
        let _ = std::fs::remove_dir_all(self.paths.music_dir());
        if journal::cleanup_at_startup(&self.paths.data_root) {
            tracing::info!("fichier de travail d'un rendu interrompu supprimé");
        }
    }

    pub fn project_gen(&self) -> u64 {
        self.project_gen.load(Ordering::SeqCst)
    }

    fn bump_gen(&self) {
        self.project_gen.fetch_add(1, Ordering::SeqCst);
    }

    /// Modifie les réglages et les enregistre, sauf si leur lecture a échoué (F-5) : on retente
    /// alors de les lire ; sans succès, la modification reste en mémoire et le fichier intact.
    fn change_settings(&self, inner: &mut Inner, change: impl FnOnce(&mut Settings)) {
        if !inner.settings_loaded {
            match settings::load(&self.paths.data_root) {
                Ok(s) => {
                    inner.settings = s;
                    inner.settings_loaded = true;
                }
                Err(e) => {
                    tracing::warn!("réglages toujours illisibles, non enregistrés : {e}");
                    change(&mut inner.settings);
                    return;
                }
            }
        }
        change(&mut inner.settings);
        if let Err(e) = settings::save(&self.paths.data_root, &inner.settings) {
            tracing::warn!("réglages non enregistrés : {e}");
        }
    }

    fn string_setting(&self, key: &str) -> Option<String> {
        lock(&self.inner)
            .settings
            .extra
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::to_string)
    }

    fn update_settings(&self, change: impl FnOnce(&mut Settings)) {
        let mut inner = lock(&self.inner);
        self.change_settings(&mut inner, change);
    }

    // --- Mises à jour (voir `updates.rs`) -----------------------------------------------------

    fn update_mode(&self) -> UpdateMode {
        UpdateMode::from_setting(self.string_setting("update_mode").as_deref())
    }

    fn update_last_check(&self) -> Option<u64> {
        lock(&self.inner)
            .settings
            .extra
            .get("update_last_check")
            .and_then(|v| v.as_u64())
    }

    /// État des mises à jour, sans réseau.
    pub fn update_status(&self) -> UpdateStatus {
        let installed = lock(&self.installed_update).clone();
        UpdateStatus {
            supported: updates::supported(),
            mode: self.update_mode(),
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            last_check: self.update_last_check(),
            restart_required: installed.is_some(),
            available: installed
                .or_else(|| lock(&self.pending_update).as_ref().map(updates::info_from)),
        }
    }

    /// Enregistre le choix de l'usager. Un changement de canal oublie la mise à jour trouvée mais
    /// PAS la date de dernière vérification : les plafonds (24 h, 60 s) valent pour tous les
    /// modes. Le nouveau canal peut être vérifié tout de suite, sous réserve de 60 s depuis la
    /// dernière requête.
    pub fn set_update_mode(&self, mode: UpdateMode) -> UpdateStatus {
        if mode != self.update_mode() {
            // Le mode est écrit AVANT de vider la mise à jour : un résultat de l'ancien canal
            // qui arrive ensuite est refusé par `store_found_update`.
            self.update_settings(|s| {
                s.extra.insert("update_mode".into(), mode.as_str().into());
            });
            self.update_recheck
                .store(mode.is_active(), Ordering::SeqCst);
            *lock(&self.pending_update) = None;
        }
        self.update_status()
    }

    /// Décide d'une vérification réseau et, si elle a lieu, enregistre l'horodatage AVANT la
    /// requête : un échec n'est jamais réessayé avant le créneau suivant. `Ok(None)` : rien à
    /// faire (automatique en mode inactif, non pris en charge ou trop tôt) ; `Err` : vérification
    /// manuelle trop rapprochée de la précédente. Une vérification manuelle est permise dans tous
    /// les modes et sur tous les systèmes (sous Linux, pour information : rien à installer).
    pub fn claim_update_check(&self, now: u64, manual: bool) -> Res<Option<UpdateMode>> {
        let allowed = if manual {
            updates::has_pubkey()
        } else {
            updates::supported()
        };
        self.claim_update_check_with(allowed, now, manual)
    }

    pub fn claim_update_check_with(
        &self,
        allowed: bool,
        now: u64,
        manual: bool,
    ) -> Res<Option<UpdateMode>> {
        if !allowed || lock(&self.installed_update).is_some() {
            return Ok(None);
        }
        // Mode et dernière vérification lus sous le même verrou que l'écriture.
        let mut inner = lock(&self.inner);
        let mode = UpdateMode::from_setting(
            inner
                .settings
                .extra
                .get("update_mode")
                .and_then(|v| v.as_str()),
        );
        let mode = updates::check_channel(mode, env!("CARGO_PKG_VERSION"), manual);
        if !mode.is_active() {
            return Ok(None);
        }
        let last = inner
            .settings
            .extra
            .get("update_last_check")
            .and_then(|v| v.as_u64());
        let short = manual || self.update_recheck.load(Ordering::SeqCst);
        if !updates::should_check(now, last, mode, short) {
            return if manual {
                Err(updates::MSG_TOO_SOON.into())
            } else {
                Ok(None)
            };
        }
        self.update_recheck.store(false, Ordering::SeqCst);
        self.change_settings(&mut inner, |s| {
            s.extra.insert("update_last_check".into(), now.into());
        });
        Ok(Some(mode))
    }

    /// Range le résultat d'une vérification (après filtrage : jamais de retour en arrière, ni de
    /// version ignorée en automatique, ni de bêta sur le canal stable). Ignoré si le canal a
    /// changé pendant la requête.
    pub fn store_found_update(
        &self,
        found: Option<tauri_plugin_updater::Update>,
        mode: UpdateMode,
        manual: bool,
    ) {
        let skipped = self.string_setting("update_skipped_version");
        let mut pending = lock(&self.pending_update);
        let channel = updates::check_channel(self.update_mode(), env!("CARGO_PKG_VERSION"), manual);
        if channel != mode || lock(&self.installed_update).is_some() {
            return;
        }
        *pending = found.filter(|u| {
            updates::accept_candidate(
                env!("CARGO_PKG_VERSION"),
                &u.version,
                mode,
                skipped.as_deref(),
                manual,
            )
        });
    }

    pub fn pending_update(&self) -> Option<tauri_plugin_updater::Update> {
        lock(&self.pending_update).clone()
    }

    /// Prend le droit d'installer (une installation à la fois, jamais pendant un rendu). Le
    /// rendu et l'installation s'excluent : chacun pose son drapeau puis lit celui de l'autre.
    pub fn begin_install(&self) -> Res<InstallGuard<'_>> {
        if self.installing.swap(true, Ordering::SeqCst) {
            return Err(updates::MSG_INSTALLING.into());
        }
        let guard = InstallGuard(&self.installing);
        if self.is_rendering() {
            return Err(updates::MSG_RENDERING.into());
        }
        Ok(guard)
    }

    /// Une installation est en cours.
    pub fn is_installing(&self) -> bool {
        self.installing.load(Ordering::SeqCst)
    }

    /// Installation réussie : la mise à jour n'est plus retéléchargeable, il faut redémarrer.
    pub fn mark_update_installed(&self, info: UpdateInfo) {
        *lock(&self.pending_update) = None;
        *lock(&self.installed_update) = Some(info);
    }

    /// « Ignorer cette version » : n'est plus proposée par les vérifications automatiques.
    pub fn skip_update(&self, version: &str) -> Res<UpdateStatus> {
        let v = version.trim();
        if v.is_empty()
            || v.len() > 64
            || semver::Version::parse(v.trim_start_matches('v')).is_err()
        {
            return Err("Version inconnue.".into());
        }
        if lock(&self.installed_update).is_some() {
            return Ok(self.update_status());
        }
        self.update_settings(|s| {
            s.extra
                .insert("update_skipped_version".into(), v.to_string().into());
        });
        let mut pending = lock(&self.pending_update);
        if pending
            .as_ref()
            .is_some_and(|u| u.version.trim_start_matches('v') == v.trim_start_matches('v'))
        {
            *pending = None;
        }
        drop(pending);
        Ok(self.update_status())
    }

    // --- Application ---------------------------------------------------------------------

    pub fn app_info(&self, videos_dir_fallback: Option<PathBuf>) -> AppInfo {
        let (ffmpeg, ffmpeg_error) = match &lock(&self.inner).tools {
            Ok(t) => (Some(t.version.clone()), None),
            Err(e) => (None, Some(e.clone())),
        };
        let last_output = self
            .string_setting("last_output_dir")
            .filter(|d| Path::new(d).is_dir());
        let videos_dir = last_output
            .or_else(|| videos_dir_fallback.map(|p| p.to_string_lossy().into_owned()))
            .unwrap_or_default();
        AppInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            preset_version: crate::preset::PRESET_VERSION.to_string(),
            os: crate::os_name(),
            translocated: std::env::current_exe().is_ok_and(|e| paths::is_translocated(&e)),
            videos_dir,
            last_source_folder: self
                .string_setting("last_source_folder")
                .filter(|d| Path::new(d).is_dir()),
            default_author: self.string_setting("default_author").unwrap_or_default(),
            ffmpeg,
            ffmpeg_error,
        }
    }

    /// Enregistre l'auteur par défaut (vide : retiré) et rend la valeur nettoyée.
    pub fn set_default_author(&self, author: &str) -> String {
        let author = clean_text(author, MAX_STRING_CHARS);
        self.update_settings(|s| {
            if author.is_empty() {
                s.extra.remove("default_author");
            } else {
                s.extra
                    .insert("default_author".into(), author.clone().into());
            }
        });
        author
    }

    pub fn clear_cache(&self) -> Res<()> {
        // Même verrou que le démarrage d'un rendu (F-7) : aucun rendu ne peut démarrer pendant
        // la suppression, et un rendu démarré la refuse.
        let _gate = lock(&self.render_lock);
        if self.is_rendering() {
            return Err(MSG_RENDERING.into());
        }
        for dir in ["thumbs", "stage", "previews", "music"] {
            let _ = std::fs::remove_dir_all(self.paths.cache.join(dir));
        }
        // La copie de la musique se fait hors du verrou de l'état (M-3).
        let music_path = lock(&self.inner)
            .music
            .as_ref()
            .map(|m| m.info.path.clone());
        if let Some(path) = music_path {
            let playback = self.copy_for_playback(&path);
            if let Some(music) = lock(&self.inner)
                .music
                .as_mut()
                .filter(|m| m.info.path == path)
            {
                music.playback = playback;
            }
        }
        tracing::info!("cache vidé");
        Ok(())
    }

    /// Un fichier produit par l'application (vidéo, aperçu) ou du cache : le seul que
    /// `open_file` / `reveal_file` acceptent.
    pub fn check_openable(&self, path: &str) -> Res<PathBuf> {
        let real =
            std::fs::canonicalize(path).map_err(|_| "Ce fichier est introuvable.".to_string())?;
        let known = lock(&self.inner).outputs.contains(&real);
        if known || paths::is_within(&real, &self.paths.cache) {
            Ok(real)
        } else {
            Err("Ce fichier ne peut pas être ouvert par l'application.".into())
        }
    }

    // --- Projet ----------------------------------------------------------------------------

    pub fn new_project(&self) {
        let _turn = self.open_queue.wait();
        let mut inner = lock(&self.inner);
        inner.session = None;
        inner.music = None;
        self.bump_gen();
        drop(inner);
        let _ = std::fs::remove_dir_all(self.paths.music_dir());
    }

    pub fn recent_projects(&self) -> Vec<RecentProject> {
        recent::list(&self.paths.projects_dir(), recent::MAX_RECENT)
    }

    /// « Retirer » un projet récent (D-41) : supprime seulement les fichiers de l'application
    /// pour ce dossier (projet, vignettes, aperçus composés). L'identifiant est recalculé à
    /// partir du dossier : rien de ce qui vient de l'interface ne désigne un chemin à supprimer.
    /// Le dossier d'images n'est jamais touché. Projet absent : rien à faire (idempotent).
    pub fn forget_project(&self, source_folder: &str) -> Res<()> {
        let _turn = self.open_queue.wait();
        let id = project::project_id(Path::new(source_folder));
        {
            let inner = lock(&self.inner);
            if inner.session.as_ref().is_some_and(|s| s.id == id) {
                return Err(
                    "Ce projet est ouvert : revenez à l'accueil avant de le retirer de la liste."
                        .into(),
                );
            }
        }
        let projects = self.paths.projects_dir();
        let dir = projects.join(&id);
        let is_real_dir = std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir());
        if !is_real_dir {
            return Ok(());
        }
        if !paths::is_within(&dir, &projects) || !dir.join("project.json").is_file() {
            return Err("Ce projet ne peut pas être retiré.".into());
        }
        std::fs::remove_dir_all(&dir)
            .map_err(|e| format!("Le projet n'a pas pu être retiré : {e}"))?;
        for cache in [self.paths.thumbs_dir(&id), self.paths.stage_dir(&id)] {
            if cache.is_dir() && paths::is_within(&cache, &self.paths.cache) {
                let _ = std::fs::remove_dir_all(&cache);
            }
        }
        tracing::info!("projet retiré de la liste");
        Ok(())
    }

    fn with_session<T>(&self, f: impl FnOnce(&mut Session) -> Res<T>) -> Res<T> {
        let mut inner = lock(&self.inner);
        f(inner.session.as_mut().ok_or(MSG_NO_PROJECT)?)
    }

    /// Mutation du projet courant, suivie de son écriture atomique.
    fn mutate<T>(&self, f: impl FnOnce(&mut Session) -> Res<T>) -> Res<T> {
        self.with_session(|session| {
            self.bump_gen();
            let out = f(session)?;
            Self::save(session)?;
            Ok(out)
        })
    }

    fn save(session: &Session) -> Res<()> {
        project::save(&session.dir, &session.project).map_err(|e| {
            tracing::error!("écriture du projet : {e}");
            format!("Le projet n'a pas pu être enregistré : {e}")
        })
    }

    fn view_of(&self, inner: &Inner) -> Res<ProjectView> {
        let s = inner.session.as_ref().ok_or(MSG_NO_PROJECT)?;
        Ok(views::build_project_view(
            &s.project,
            &s.items,
            s.ignored,
            s.author_confirmed,
            inner.music.as_ref().map(music_view),
        ))
    }

    pub fn project_view(&self) -> Res<ProjectView> {
        self.view_of(&lock(&self.inner))
    }

    /// Lit le dossier, recharge le projet de ce dossier ou en crée un.
    pub fn open_project(&self, folder: &str) -> Res<ProjectView> {
        // M-8 : une ouverture à la fois, dans l'ordre des demandes ; le backend finit donc sur
        // le dernier projet demandé.
        let _turn = self.open_queue.wait();
        let folder = PathBuf::from(folder);
        if !folder.is_dir() {
            return Err(format!("« {} » n'est pas un dossier.", folder.display()));
        }
        let id = project::project_id(&folder);
        let dir = self.paths.projects_dir().join(&id);

        let existing = match project::load_or_quarantine(&dir) {
            Ok(LoadOutcome::Loaded(p)) => Some(*p),
            Ok(LoadOutcome::Missing | LoadOutcome::Quarantined) => None,
            Err(e) => return Err(e.to_string()),
        };

        let (mut project, ignored, author_confirmed) = match existing {
            Some(previous) => {
                let (mut project, report) =
                    source::reread(&previous, &folder).map_err(|e| e.to_string())?;
                // Ces indicateurs ne sont pas enregistrés : ils viennent de la relecture.
                project.refresh_color_flags();
                let confirmed = read_author_confirmed(&dir)
                    .unwrap_or_else(|| !project.slideshow.author.trim().is_empty());
                (project, report.ignored_count, confirmed)
            }
            None => {
                let scan = source::scan(&folder).map_err(|e| e.to_string())?;
                let mut project =
                    Project::from_scan(&scan, project::now_rfc3339(), CreditsSource::Lightroom);
                if !has_credits_in_files(&project) {
                    project.credits_source = CreditsSource::Manual;
                }
                self.apply_defaults(&mut project);
                let confirmed = !author_needs_confirmation(&project);
                (project, scan.ignored_count, confirmed)
            }
        };
        project.refresh_color_flags();
        let items = probe_items(&project);

        // Musique : celle du projet si le fichier existe encore, sinon celle de la session.
        let project_music = project
            .music
            .clone()
            .filter(|m| Path::new(&m.path).is_file())
            .and_then(|m| self.load_music(&m));
        let mut inner = lock(&self.inner);
        let music = project_music.or_else(|| inner.music.take());
        match &music {
            Some(m) => project.music = Some(music_to_project(m)),
            None => project.music = None,
        }
        inner.music = music;

        let session = Session {
            project,
            dir: dir.clone(),
            id,
            items,
            ignored,
            author_confirmed,
        };
        Self::save(&session)?;
        write_author_confirmed(&dir, author_confirmed);
        inner.session = Some(session);
        self.bump_gen();
        let last = folder.to_string_lossy().into_owned();
        self.change_settings(&mut inner, |s| {
            s.extra.insert("last_source_folder".into(), last.into());
        });
        tracing::info!(
            photos = inner.session.as_ref().map_or(0, |s| s.project.photos.len()),
            "dossier ouvert"
        );
        self.view_of(&inner)
    }

    /// Titre, sous-titre et présentation d'un nouveau projet, d'après les réglages.
    fn apply_defaults(&self, project: &mut Project) {
        let inner = lock(&self.inner);
        let s = &inner.settings;
        // Fond blanc et page de fin activée (D-38, D-39) : jamais repris du projet précédent.
        project.presentation = Presentation {
            photo_title_corner: s.photo_title_corner,
            show_photo_titles: s.show_photo_titles,
            ..Presentation::default()
        };
        let (month, year) = current_month_year();
        project.slideshow.subtitle = settings::default_subtitle(&s.subtitle_template, month, year);
    }

    /// Relit le dossier source hors du verrou de l'état (M-3) : le résultat n'est appliqué que si
    /// le projet n'a pas changé entre-temps (numéro de génération), sinon on recommence.
    pub fn reread_folder(&self) -> Res<RereadResult> {
        for _ in 0..4 {
            let (previous, id, generation) =
                self.with_session(|s| Ok((s.project.clone(), s.id.clone(), self.project_gen())))?;
            let (project, report) =
                source::reread(&previous, &previous.source_folder).map_err(|e| e.to_string())?;
            let items = probe_items(&project);
            let mut inner = lock(&self.inner);
            let Some(s) = inner
                .session
                .as_mut()
                .filter(|s| s.id == id && self.project_gen() == generation)
            else {
                continue;
            };
            s.project = project;
            s.ignored = report.ignored_count;
            s.items = items;
            self.bump_gen();
            Self::save(s)?;
            let view = self.view_of(&inner)?;
            return Ok(RereadResult {
                project: view,
                added: report.added.len(),
                removed: report.removed.len(),
            });
        }
        Err("Le projet a changé pendant la relecture du dossier. Relancez la relecture.".into())
    }

    // --- Photos ------------------------------------------------------------------------------

    fn photo_item(&self, file: &str) -> Res<(PhotoItem, String)> {
        if !paths::is_plain_file_name(file) {
            return Err("Nom de photo invalide.".into());
        }
        let inner = lock(&self.inner);
        let s = inner.session.as_ref().ok_or(MSG_NO_PROJECT)?;
        s.items
            .get(file)
            .cloned()
            .map(|item| (item, s.id.clone()))
            .ok_or_else(|| "Cette photo n'est pas dans le projet.".to_string())
    }

    /// Vignette JPEG en data-URL ; mise en cache dans `<cache>/thumbs/<projet>/`.
    pub fn thumbnail(&self, file: &str, size: u32) -> Res<String> {
        let (item, id) = self.photo_item(file)?;
        let size = size.clamp(images::MIN_THUMB, images::MAX_THUMB);
        let cache = self
            .paths
            .thumbs_dir(&id)
            .join(format!("{file}-{}-{size}.jpg", file_mtime(&item.path)));
        let _permit = self.gate.acquire();
        let bytes = images::cached_or_build(&cache, || images::thumbnail_jpeg(&item, size))?;
        Ok(images::data_url(&bytes))
    }

    pub fn set_photo_title(&self, file: &str, title: &str) -> Res<()> {
        let title = clean_text(title, MAX_STRING_CHARS);
        self.mutate(|s| {
            let photo = s
                .project
                .photos
                .iter_mut()
                .find(|p| p.file == file)
                .ok_or("Cette photo n'est pas dans le projet.")?;
            photo.title = (!title.is_empty()).then_some(title);
            photo.title_edited = true;
            photo.title_suggested = false;
            Ok(())
        })
    }

    /// Propose un titre aux photos retenues qui n'en ont pas (D-41), d'après les légendes, mots-
    /// clés et lieux de Lightroom ; les titres existants ne sont jamais touchés.
    pub fn suggest_missing_titles(&self) -> Res<SuggestResult> {
        let (suggested, still_untitled) = self.mutate(|s| {
            let suggested = s.project.suggest_missing_titles();
            let still_untitled = s
                .project
                .included()
                .filter(|p| p.title.as_deref().is_none_or(|t| t.trim().is_empty()))
                .count();
            Ok((suggested, still_untitled))
        })?;
        Ok(SuggestResult {
            suggested,
            still_untitled,
            project: self.project_view()?,
        })
    }

    /// Valide des titres suggérés : ils deviennent les titres du membre. Chaque nom doit être
    /// une photo du projet ; une liste vide est refusée.
    pub fn accept_suggested_titles(&self, files: &[String]) -> Res<()> {
        if files.is_empty() {
            return Err("Aucun titre à valider.".into());
        }
        self.mutate(|s| {
            for file in files {
                if !s.project.photos.iter().any(|p| &p.file == file) {
                    return Err("Cette photo n'est pas dans le projet.".to_string());
                }
            }
            for file in files {
                s.project.accept_suggested_title(file);
            }
            Ok(())
        })
    }

    pub fn reorder(&self, files: &[String]) -> Res<()> {
        self.mutate(|s| apply_order(&mut s.project, files))
    }

    pub fn exclude(&self, file: &str, excluded: bool) -> Res<()> {
        self.mutate(|s| {
            let photo = s
                .project
                .photos
                .iter_mut()
                .find(|p| p.file == file)
                .ok_or("Cette photo n'est pas dans le projet.")?;
            photo.excluded = excluded;
            Ok(())
        })
    }

    pub fn set_credits_source(&self, mode: &str) -> Res<ProjectView> {
        let mode = match mode {
            "lightroom" => CreditsSource::Lightroom,
            "manual" => CreditsSource::Manual,
            _ => return Err("Choix inconnu.".into()),
        };
        self.mutate(|s| {
            s.project.set_credits_source(mode);
            Ok(())
        })?;
        self.project_view()
    }

    // --- Présentation ----------------------------------------------------------------------

    pub fn set_slideshow(&self, slideshow: &Slideshow, author_confirmed: bool) -> Res<()> {
        self.mutate(|s| {
            s.project.slideshow = Slideshow {
                title: clean_text(&slideshow.title, MAX_TITLE_CHARS),
                author: clean_text(&slideshow.author, MAX_TITLE_CHARS),
                subtitle: clean_text(&slideshow.subtitle, MAX_TITLE_CHARS),
            };
            s.author_confirmed = author_confirmed;
            write_author_confirmed(&s.dir, author_confirmed);
            Ok(())
        })
    }

    pub fn set_presentation(&self, presentation: &Presentation) -> Res<()> {
        let mut presentation = presentation.clone();
        presentation.end_page.text = project::limit_end_text(&presentation.end_page.text);
        let presentation = &presentation;
        self.mutate(|s| {
            s.project.presentation = presentation.clone();
            Ok(())
        })?;
        // Valeurs proposées aux prochains projets.
        self.update_settings(|st| {
            st.show_photo_titles = presentation.show_photo_titles;
            st.photo_title_corner = presentation.photo_title_corner;
        });
        Ok(())
    }

    /// Page titre composée par le moteur (data-URL JPEG).
    pub fn preview_title_page(&self) -> Res<String> {
        let (slideshow, background, id) = self.with_session(|s| {
            Ok((
                s.project.slideshow.clone(),
                s.project.presentation.background,
                s.id.clone(),
            ))
        })?;
        let dir = self.paths.stage_dir(&id);
        trim_dir(&dir, MAX_STAGE_FILES);
        let key = paths::digest(&[
            &slideshow.title,
            &slideshow.author,
            &slideshow.subtitle,
            &format!("{background:?}"),
        ]);
        let _permit = self.gate.acquire();
        let bytes = images::cached_or_build(&dir.join(format!("title-{key}.jpg")), || {
            images::encode_jpeg(&images::title_page(&slideshow, background))
        })?;
        Ok(images::data_url(&bytes))
    }

    /// Page de fin composée par le moteur (data-URL JPEG) ; `None` s'il n'y a ni texte ni crédit
    /// musical confirmé à montrer (page désactivée comprise).
    pub fn preview_end_page(&self) -> Res<Option<String>> {
        let (text, credit, background, id) = self.with_session(|s| {
            Ok((
                s.project.end_text(),
                s.project.end_credit(),
                s.project.presentation.background,
                s.id.clone(),
            ))
        })?;
        if text.is_empty() && credit.is_none() {
            return Ok(None);
        }
        let dir = self.paths.stage_dir(&id);
        trim_dir(&dir, MAX_STAGE_FILES);
        let key = paths::digest(&[
            &text,
            credit.as_deref().unwrap_or(""),
            &format!("{background:?}"),
        ]);
        let _permit = self.gate.acquire();
        let bytes = images::cached_or_build(&dir.join(format!("end-{key}.jpg")), || {
            let page = images::end_page(&text, credit.as_deref(), background)
                .ok_or("Pas de page de fin.")?;
            images::encode_jpeg(&page)
        })?;
        Ok(Some(images::data_url(&bytes)))
    }

    /// Photo `index` (rang parmi les photos retenues) avec son titre.
    pub fn preview_photo(&self, index: usize) -> Res<String> {
        let (item, title, show, corner, background, id) = self.with_session(|s| {
            let photo = s
                .project
                .included()
                .nth(index)
                .ok_or("Aucune photo à afficher.")?;
            let item = s
                .items
                .get(&photo.file)
                .cloned()
                .ok_or("Cette photo n'a pas pu être lue.")?;
            let p = &s.project.presentation;
            Ok((
                item,
                photo.title.clone(),
                p.show_photo_titles,
                p.photo_title_corner,
                p.background,
                s.id.clone(),
            ))
        })?;
        let dir = self.paths.stage_dir(&id);
        trim_dir(&dir, MAX_STAGE_FILES);
        let key = paths::digest(&[
            &item.path.to_string_lossy(),
            &file_mtime(&item.path).to_string(),
            title.as_deref().unwrap_or(""),
            &show.to_string(),
            &format!("{corner:?}"),
            &format!("{background:?}"),
        ]);
        let _permit = self.gate.acquire();
        let bytes = images::cached_or_build(&dir.join(format!("photo-{key}.jpg")), || {
            let slide = images::photo_slide(&item, title.as_deref(), show, corner, background)?;
            images::encode_jpeg(&slide)
        })?;
        Ok(images::data_url(&bytes))
    }

    // --- Musique ---------------------------------------------------------------------------

    /// Analyse un fichier de musique (durée audible, forme d'onde, étiquettes).
    fn analyze_music(path: &Path) -> Res<(AudioInfo, tags::MusicGuess)> {
        if !path.is_file() {
            return Err("Ce fichier de musique est introuvable.".into());
        }
        let ext_ok = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
        if !ext_ok {
            return Err("Ce fichier n'est pas un fichier de musique pris en charge (MP3, FLAC, WAV, OGG, M4A, AAC).".into());
        }
        let info = audio::analyze(path, WAVEFORM_BUCKETS).map_err(|e| e.to_string())?;
        Ok((info, tags::guess_from_file(path)))
    }

    /// Copie (ou lien dur) de la musique dans le cache, pour la lecture via le protocole d'asset
    /// (dont la portée se limite au cache).
    fn copy_for_playback(&self, source: &Path) -> Option<PathBuf> {
        let dir = self.paths.music_dir();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok()?;
        let ext = source.extension()?.to_string_lossy().to_ascii_lowercase();
        let dest = dir.join(format!(
            "musique-{}.{ext}",
            paths::digest(&[&source.to_string_lossy()])
        ));
        (std::fs::hard_link(source, &dest).is_ok() || std::fs::copy(source, &dest).is_ok())
            .then_some(dest)
    }

    /// Musique d'un projet rechargé : titre et artiste enregistrés = crédit confirmé.
    fn load_music(&self, saved: &Music) -> Option<SessionMusic> {
        let path = PathBuf::from(&saved.path);
        let (info, guess) = Self::analyze_music(&path).ok()?;
        let confirmed = saved.title.is_some() || saved.artist.is_some();
        let (title, artist) = if confirmed {
            (saved.title.clone(), saved.artist.clone())
        } else {
            (guess.title, guess.artist)
        };
        let playback = self.copy_for_playback(&path);
        Some(SessionMusic {
            info,
            title,
            artist,
            confirmed,
            playback,
        })
    }

    pub fn choose_music(&self, path: &str) -> Res<MusicView> {
        let path = PathBuf::from(path);
        let (info, guess) = Self::analyze_music(&path)?;
        let playback = self.copy_for_playback(&path);
        let music = SessionMusic {
            info,
            title: guess.title,
            artist: guess.artist,
            confirmed: false,
            playback,
        };
        let view = music_view(&music);
        self.set_session_music(Some(music))?;
        tracing::info!(duration_s = view.audible_duration_s, "musique choisie");
        Ok(view)
    }

    fn set_session_music(&self, music: Option<SessionMusic>) -> Res<()> {
        let mut inner = lock(&self.inner);
        self.bump_gen();
        inner.music = music;
        let saved = inner.music.as_ref().map(music_to_project);
        if let Some(s) = inner.session.as_mut() {
            s.project.music = saved;
            Self::save(s)?;
        }
        Ok(())
    }

    pub fn music_info(&self) -> Option<MusicView> {
        lock(&self.inner).music.as_ref().map(music_view)
    }

    pub fn set_music_tags(&self, title: &str, artist: &str, confirmed: bool) -> Res<()> {
        let mut music = lock(&self.inner)
            .music
            .clone()
            .ok_or("Choisissez d'abord une musique.")?;
        let clean = |v: &str| Some(clean_text(v, MAX_STRING_CHARS)).filter(|v| !v.is_empty());
        music.title = clean(title);
        music.artist = clean(artist);
        music.confirmed = confirmed;
        self.set_session_music(Some(music))
    }

    /// Niveau sonore de la musique de la session (D-40, prévention) : mesure de la plage audible
    /// entière, la coupe à la dernière photo n'étant pas encore connue. Jamais une erreur pour une
    /// raison de son (mesure impossible = `source: None`) ; `Err` seulement sans musique.
    pub fn measure_music(&self) -> Res<MusicSound> {
        let (path, start, end) = {
            let inner = lock(&self.inner);
            let info = &inner
                .music
                .as_ref()
                .ok_or("Choisissez d'abord une musique.")?
                .info;
            (info.path.clone(), info.audible_start, info.audible_end)
        };
        let source = audio::measure_range(&path, start, end, &|| false);
        Ok(MusicSound {
            path: path.to_string_lossy().into_owned(),
            gain: source.and_then(|s| loudness::compute_gain(s.integrated_lufs, s.true_peak_dbtp)),
            anomalies: loudness::source_anomalies(source.as_ref()),
            source,
        })
    }

    /// « Vérifier le son de vidéos… » : pour chaque fichier (revalidé : fichier local existant),
    /// lit l'étiquette `cpal-loudness` et mesure le son ; un verdict en une phrase par vidéo.
    /// Rien n'est conservé. `Ok(None)` si la liste est vide ou si l'opération est annulée.
    pub fn check_videos_sound(
        &self,
        paths: &[PathBuf],
        emit: &dyn Fn(SoundProgress),
    ) -> Res<Option<Vec<VideoSoundCheck>>> {
        let tools = lock(&self.inner).tools.clone()?;
        let files: Vec<&PathBuf> = paths.iter().filter(|p| p.is_file()).collect();
        if files.is_empty() {
            return Ok(None);
        }
        let token = CancellationToken::new();
        *lock(&self.sound_check_token) = Some(token.clone());
        let total = files.len();
        let mut out = Vec::with_capacity(total);
        let mut cancelled = false;
        for (done, path) in files.into_iter().enumerate() {
            emit(SoundProgress { done, total });
            if token.is_cancelled() {
                cancelled = true;
                break;
            }
            let verdict = render::check_video_sound(&tools, path, &|| token.is_cancelled());
            if token.is_cancelled() {
                cancelled = true;
                break;
            }
            out.push(VideoSoundCheck {
                name: path
                    .file_name()
                    .map(|n| text::nfc(&n.to_string_lossy()))
                    .unwrap_or_default(),
                verdict: verdict.verdict,
                anomalies: verdict.anomalies,
            });
        }
        *lock(&self.sound_check_token) = None;
        if cancelled {
            return Ok(None);
        }
        emit(SoundProgress { done: total, total });
        Ok(Some(out))
    }

    /// Annule « Vérifier le son de vidéos… » en cours (sans effet sinon).
    pub fn cancel_sound_check(&self) {
        if let Some(token) = lock(&self.sound_check_token).as_ref() {
            token.cancel();
        }
    }

    // --- Rendu ---------------------------------------------------------------------------------

    /// Prend le droit de rendre (un seul rendu à la fois) et publie tout de suite le jeton
    /// d'annulation, pour qu'une annulation pendant la préparation ne soit pas perdue (M-16).
    pub fn acquire_slot(self: &Arc<Self>) -> Res<RenderSlot> {
        let _gate = lock(&self.render_lock);
        if self.rendering.swap(true, Ordering::SeqCst) {
            return Err(MSG_RENDERING.into());
        }
        if self.installing.load(Ordering::SeqCst) {
            self.rendering.store(false, Ordering::SeqCst);
            return Err(updates::MSG_INSTALLING.into());
        }
        let token = CancellationToken::new();
        *lock(&self.render_token) = Some(token.clone());
        Ok(RenderSlot {
            backend: Arc::clone(self),
            token,
            journaled: false,
        })
    }

    /// Vérifie tout ce qui peut l'être avant de lancer, puis lance le rendu dans un fil. `emit`
    /// reçoit la progression et le résultat. Un seul rendu à la fois.
    pub fn start_render(
        self: &Arc<Self>,
        kind: JobKind,
        output: Option<&str>,
        emit: Arc<dyn Fn(ProgressEvent) + Send + Sync>,
    ) -> Res<()> {
        let mut slot = self.acquire_slot()?;
        let (job, tools, generation) = self.prepare_render(kind, output)?;
        let name = kind.name();
        if slot.token.is_cancelled() {
            emit(ProgressEvent::cancelled(name));
            return Ok(());
        }
        // E2 : le chemin exact du fichier de travail est journalisé avant de lancer ffmpeg.
        match journal::record(&self.paths.data_root, &render::part_path(&job.output)) {
            Ok(()) => slot.journaled = true,
            Err(e) => tracing::warn!("journal du fichier de travail non écrit : {e}"),
        }
        let token = slot.token.clone();
        let backend = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("rendu".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    crate::render_job::run(&tools, &job, name, &token, &*emit)
                }));
                let mut event = match result {
                    Ok(event) => event,
                    Err(_) => ProgressEvent::error(
                        name,
                        "La création de la vidéo s'est interrompue de façon inattendue.".into(),
                    ),
                };
                if event.state == views::JobState::Done
                    && let Some(out) = &event.output
                {
                    backend.remember_output(Path::new(out), kind);
                    // M-9 : un aperçu fait avant une modification du projet est périmé.
                    event.stale = kind == JobKind::Preview && backend.project_gen() != generation;
                }
                // Libère le rendu (et le journal) avant d'annoncer le résultat.
                drop(slot);
                emit(event);
            });
        if spawned.is_err() {
            return Err("Impossible de lancer la création de la vidéo.".into());
        }
        Ok(())
    }

    fn remember_output(&self, path: &Path, kind: JobKind) {
        if let Ok(real) = std::fs::canonicalize(path) {
            lock(&self.inner).outputs.insert(real);
        }
        if kind == JobKind::Video
            && let Some(dir) = path.parent()
        {
            let dir = dir.to_string_lossy().into_owned();
            self.update_settings(|s| {
                s.extra.insert("last_output_dir".into(), dir.into());
            });
        }
    }

    fn prepare_render(
        &self,
        kind: JobKind,
        output: Option<&str>,
    ) -> Res<(render::RenderJob, FfmpegTools, u64)> {
        let (project, music, tools, author_confirmed, generation) = {
            let inner = lock(&self.inner);
            let tools = inner.tools.clone()?;
            let s = inner.session.as_ref().ok_or(MSG_NO_PROJECT)?;
            (
                s.project.clone(),
                inner.music.clone(),
                tools,
                s.author_confirmed,
                self.project_gen(),
            )
        };
        let output = match kind {
            JobKind::Preview => self.new_preview_path()?,
            JobKind::Video => self.checked_output(
                &project,
                output.ok_or("Choisissez où enregistrer la vidéo.")?,
            )?,
        };
        crate::render_job::build_job(
            &project,
            music.as_ref().map(|m| &m.info),
            author_confirmed,
            kind == JobKind::Preview,
            output,
        )
        .map(|job| (job, tools, generation))
    }

    /// Nouveau fichier d'aperçu dans le cache (les anciens sont supprimés).
    fn new_preview_path(&self) -> Res<PathBuf> {
        let dir = self.paths.previews_dir();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("Cache inaccessible : {e}"))?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        Ok(dir.join(format!("apercu-{stamp}.mp4")))
    }

    fn checked_output(&self, project: &Project, output: &str) -> Res<PathBuf> {
        let output = paths::with_mp4_extension(Path::new(output));
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or("Choisissez un dossier d'enregistrement.")?;
        if !parent.is_dir() {
            return Err("Le dossier d'enregistrement n'existe pas.".into());
        }
        if paths::is_within(&output, &project.source_folder) {
            return Err(
                "Enregistrez la vidéo hors du dossier d'images : ce dossier n'est jamais modifié."
                    .into(),
            );
        }
        if let Err(e) = paths::check_writable(parent) {
            tracing::warn!("dossier de sortie non inscriptible : {e}");
            return Err(
                "Le dossier d'enregistrement n'est pas accessible en écriture. Choisissez-en un autre."
                    .into(),
            );
        }
        Ok(output)
    }

    pub fn cancel_render(&self) {
        if let Some(token) = lock(&self.render_token).as_ref() {
            token.cancel();
        }
    }
}

fn locate_tools(settings: &Settings) -> Res<FfmpegTools> {
    let configured = Some(settings.ffmpeg_path.as_str())
        .filter(|p| !p.is_empty())
        .map(Path::new);
    match render::locate_ffmpeg(configured) {
        Ok(tools) => {
            tracing::info!(
                source = ffmpeg_source(&tools, configured),
                version = %tools.version,
                "ffmpeg retenu"
            );
            Ok(tools)
        }
        Err(e) => {
            tracing::error!("ffmpeg introuvable");
            Err(e.to_string())
        }
    }
}

/// D'où vient l'ffmpeg retenu (F-6) : fourni avec l'application, réglages ou `PATH`.
pub fn ffmpeg_source(tools: &FfmpegTools, configured: Option<&Path>) -> &'static str {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf));
    let parent = tools.ffmpeg.parent().filter(|p| !p.as_os_str().is_empty());
    if parent.is_some() && parent == exe_dir.as_deref() {
        "fourni avec l'application"
    } else if parent.is_none() {
        "PATH du système (aucun ffmpeg fourni ni configuré n'a fonctionné)"
    } else if configured.is_some() {
        "chemin des réglages"
    } else {
        "autre emplacement"
    }
}
