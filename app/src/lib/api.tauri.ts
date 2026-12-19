// Implémentation Tauri de `Api` : un `invoke` par appel, noms de commandes en snake_case.
// Les commandes Rust correspondantes sont dans `app/src-tauri/src/commands.rs`. Les fenêtres de choix (dossier,
// musique, enregistrement) viennent du greffon `dialog` : capacités `dialog:allow-open` et
// `dialog:allow-save` seulement. Ouvrir et révéler un fichier passent par des commandes Rust,
// jamais par une permission `opener` côté interface (D-03).

import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { Api } from "./api";
import type { AppInfo, RenderProgress, SoundCheckProgress, UpdateProgress } from "./types";

/** Les erreurs des commandes sont des chaînes en français : on les relance en `Error`. */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (e) {
    throw new Error(typeof e === "string" ? e : e instanceof Error ? e.message : String(e));
  }
}

const AUDIO_EXTENSIONS = ["mp3", "flac", "wav", "ogg", "oga", "m4a", "aac"];

export const tauriApi: Api = {
  appInfo: () => call("app_info"),
  setDefaultAuthor: (author) => call("set_default_author", { author }),
  clearCache: () => call("clear_cache"),
  openLogs: () => call("open_logs"),
  openReleases: () => call("open_releases"),
  openLink: (link) => call("open_link", { link }),

  presetStatus: () => call("preset_status"),
  installPreset: () => call("install_preset"),
  async savePresetFile() {
    const path = await save({
      title: "Enregistrer le fichier du paramètre",
      defaultPath: "CPAL Diaporama.lrtemplate",
      filters: [{ name: "Paramètre d'export Lightroom", extensions: ["lrtemplate"] }],
    });
    if (!path) return null;
    await call("save_preset_file", { path });
    return path;
  },

  newProject: () => call("new_project"),
  recentProjects: () => call("recent_projects"),
  forgetProject: (sourceFolder) => call("forget_project", { sourceFolder }),
  async chooseSourceFolder() {
    const info = await call<AppInfo>("app_info").catch(() => null);
    const folder = await open({
      directory: true,
      multiple: false,
      title: "Choisir le dossier d'images",
      defaultPath: info?.last_source_folder ?? undefined,
    });
    return typeof folder === "string" ? folder : null;
  },
  // Le backend (Rust) filtre : un dossier (ou le dossier d'un JPEG) déposé émet `folder-dropped`, le reste `folder-drop-refused`.
  onFolderDropped: (callback) => listen<string>("folder-dropped", (e) => callback(e.payload)),
  onFolderDropRefused: (callback) => listen<string>("folder-drop-refused", (e) => callback(e.payload)),
  openProject: (folder) => call("open_project", { folder }),
  rereadFolder: () => call("reread_folder"),

  thumbnail: (file, size) => call("thumbnail", { file, size }),
  setPhotoTitle: (file, title) => call("set_photo_title", { file, title }),
  suggestMissingTitles: () => call("suggest_missing_titles"),
  acceptSuggestedTitles: (files) => call("accept_suggested_titles", { files }),
  reorder: (files) => call("reorder", { files }),
  exclude: (file, excluded) => call("exclude", { file, excluded }),
  setCreditsSource: (mode) => call("set_credits_source", { mode }),

  setSlideshow: (slideshow, authorConfirmed) => call("set_slideshow", { slideshow, authorConfirmed }),
  setPresentation: (presentation) => call("set_presentation", { presentation }),
  previewTitlePage: () => call("preview_title_page"),
  previewEndPage: () => call("preview_end_page"),
  previewPhoto: (index) => call("preview_photo", { index }),

  async chooseMusic() {
    const path = await open({
      multiple: false,
      title: "Choisir une musique",
      filters: [{ name: "Musique", extensions: AUDIO_EXTENSIONS }],
    });
    return typeof path === "string" ? call("choose_music", { path }) : null;
  },
  musicInfo: () => call("music_info"),
  setMusicTags: (title, artist, confirmed) => call("set_music_tags", { title, artist, confirmed }),
  measureMusic: () => call("measure_music"),

  renderPreview: () => call("render_preview"),
  async chooseVideoOutput(suggestedName) {
    const info = await call<AppInfo>("app_info").catch(() => null);
    const dir = info?.videos_dir ?? "";
    const sep = dir.includes("\\") ? "\\" : "/";
    return save({
      title: "Créer la vidéo",
      defaultPath: dir ? `${dir.replace(/[\\/]$/, "")}${sep}${suggestedName}.mp4` : `${suggestedName}.mp4`,
      filters: [{ name: "Vidéo MP4", extensions: ["mp4"] }],
    });
  },
  createVideo: (output) => call("create_video", { output }),
  cancelRender: () => call("cancel_render"),
  onProgress: (callback) => listen<RenderProgress>("render-progress", (e) => callback(e.payload)),
  openFile: (path) => call("open_file", { path }),
  revealFile: (path) => call("reveal_file", { path }),
  // La boîte de sélection des vidéos est ouverte côté Rust : aucune permission `dialog` de plus.
  checkVideosSound: () => call("check_videos_sound"),
  cancelSoundCheck: () => call("cancel_sound_check"),
  onSoundProgress: (callback) => listen<SoundCheckProgress>("sound://progress", (e) => callback(e.payload)),
  // Mises à jour : adresses et clé de signature figées côté Rust, aucune permission `updater:*`.
  updateStatus: () => call("update_status"),
  setUpdateMode: (mode) => call("set_update_mode", { mode }),
  checkUpdate: (manual) => call("check_update", { manual }),
  skipUpdate: (version) => call("skip_update", { version }),
  installUpdate: () => call("install_update"),
  restartApp: () => call("restart_app"),
  onUpdateProgress: (callback) => listen<UpdateProgress>("update://progress", (e) => callback(e.payload)),
  mediaUrl: (path) => convertFileSrc(path),
};
