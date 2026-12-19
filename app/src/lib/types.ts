// Types échangés avec le backend Rust. Ils reprennent les structures `serde` du moteur
// (`diaporama-core::project`, `audio`, `compose`) : mêmes noms de champs (snake_case), mêmes
// valeurs d'énumérations. L'étape B de la phase 3 implémente les commandes Tauri qui les
// produisent ; tant qu'elles ne sont pas là, `api.mock.ts` fournit des données fictives.

/** D'où viennent les titres et l'auteur (D-21, D-33). */
export type CreditsSource = "lightroom" | "manual";

/** Coin du titre des photos (`compose::PhotoTitleCorner`). */
export type PhotoTitleCorner = "top_left" | "top_right" | "bottom_left" | "bottom_right";

/** `unsupported` : pas de Lightroom Classic sur ce système (Linux), repli manuel seulement. */
export type PresetState = "absent" | "installed" | "update" | "unsupported";

export interface PresetStatus {
  state: PresetState;
  /** Version installée, `null` si le paramètre est absent. */
  installed_version: string | null;
  /** Version embarquée dans l'application. */
  available_version: string;
}

export interface Slideshow {
  title: string;
  author: string;
  subtitle: string;
}

/** Fond de toute la vidéo (`compose::Background`, D-39) : blanc (texte noir) ou noir (texte blanc). */
export type Background = "white" | "black";

/** Page de fin (D-38) : texte du membre (3 lignes, 120 caractères au plus), crédit musical en dessous. */
export interface EndPage {
  enabled: boolean;
  text: string;
}

export interface Presentation {
  photo_title_corner: PhotoTitleCorner;
  show_photo_titles: boolean;
  background: Background;
  end_page: EndPage;
}

/** Une photo du projet (`ProjectPhoto` enrichie de ce que la grille affiche). */
export interface PhotoView {
  /** Nom de fichier dans le dossier source : identifiant stable de la photo. */
  file: string;
  /** Rang d'affichage, à partir de 1 (toutes les photos, retirées comprises). */
  order: number;
  title: string | null;
  creator: string | null;
  /** Titre saisi ou modifié par le membre : jamais écrasé par Lightroom. */
  title_edited: boolean;
  /** Titre proposé par l'application d'après les métadonnées de Lightroom (D-41), à valider. */
  title_suggested: boolean;
  /** Retirée du diaporama (le fichier n'est jamais supprimé). */
  excluded: boolean;
  /** Ajoutée par « Relire le dossier ». */
  is_new: boolean;
  /** Profil colorimétrique ICC qui n'est pas sRGB. */
  non_srgb: boolean;
  /** Nom hors numérotation du paramètre prédéfini (placée à la fin). */
  out_of_sequence: boolean;
  width: number;
  height: number;
  /** Date de prise de vue, secondes Unix (`null` si inconnue). */
  taken_at: number | null;
}

export interface MusicInfo {
  path: string;
  file_name: string;
  /** Durée du fichier. */
  duration_s: number;
  /** Durée audible (silences d'extrémité retirés) : celle du diaporama. */
  audible_duration_s: number;
  /** Début de la partie audible dans le fichier, en secondes (lecture réelle). */
  audible_start_s?: number;
  /** Crêtes normalisées 0..=1. */
  waveform: number[];
  title: string | null;
  artist: string | null;
  /** « Ces informations sont correctes » : seul un crédit confirmé est écrit dans la vidéo. */
  tags_confirmed: boolean;
  /** Copie de la musique dans le cache, lue via le protocole d'asset (Tauri seulement). */
  playback_path?: string | null;
}

export interface ProjectView {
  source_folder: string;
  /** Nom du dossier (NFC). */
  folder_name: string;
  /** Fichiers non JPEG ignorés. */
  ignored_files: number;
  read_at: string;
  credits_source: CreditsSource;
  slideshow: Slideshow;
  /** L'auteur du diaporama a été confirmé (obligatoire s'il y a plusieurs auteurs). */
  author_confirmed: boolean;
  photos: PhotoView[];
  music: MusicInfo | null;
  presentation: Presentation;
}

export interface RecentProject {
  source_folder: string;
  name: string;
  photo_count: number;
  /** ISO 8601. */
  modified_at: string;
}

export interface RereadResult {
  project: ProjectView;
  /** Nouvelles photos ajoutées à la fin. */
  added: number;
  /** Photos disparues du dossier. */
  removed: number;
}

/** ← `views::SuggestResult` : « Suggérer les titres manquants » (D-41). */
export interface SuggestResult {
  /** Titres proposés cette fois-ci. */
  suggested: number;
  /** Photos retenues encore sans titre. */
  still_untitled: number;
  /** Projet relu, avec les titres suggérés. */
  project: ProjectView;
}

export interface AppInfo {
  version: string;
  preset_version: string;
  os: "macos" | "windows" | "linux";
  /** Mac : l'application tourne depuis le DMG ou Téléchargements (App Translocation). */
  translocated: boolean;
  /** Dossier proposé à l'enregistrement : dernier dossier de sortie, sinon Vidéos / Films. */
  videos_dir: string;
  /** Dernier dossier d'images ouvert (ouverture de la fenêtre de choix). */
  last_source_folder?: string | null;
  /** Auteur par défaut des diaporamas (« Paramètres ») ; vide = non configuré. */
  default_author: string;
  /** Première ligne de `ffmpeg -version` ; absent si ffmpeg est introuvable. */
  ffmpeg?: string | null;
  /** Message en français quand ffmpeg manque (la création de vidéo est alors impossible). */
  ffmpeg_error?: string | null;
}

export type RenderJob = "preview" | "video";
export type RenderState = "running" | "done" | "cancelled" | "error";

/** Événement `render-progress` émis par le backend. */
export interface RenderProgress {
  job: RenderJob;
  state: RenderState;
  /** 0..=100. */
  percent: number;
  eta_s: number | null;
  /** Fichier produit (état `done`). */
  output: string | null;
  size_bytes: number | null;
  duration_s: number | null;
  /** Message en français (état `error`). */
  message: string | null;
  /** Aperçu terminé après une modification du projet : à ne pas annoncer « prêt » (M-9). */
  stale?: boolean;
  /** Bilan sonore de la vidéo produite (état `done`, D-40) ; jamais une cause d'échec. */
  sound?: SoundReport | null;
}

// --- Niveau sonore du club (D-40, contrat commun avec CPAL Video) -------------------------------
// Miroirs de `diaporama_core::loudness` ; les libellés des anomalies viennent de Rust.

export type AnomalyCode =
  | "clipping"
  | "quieter"
  | "very_low"
  | "long_silence"
  | "output_peak"
  | "output_off"
  | "unmeasured";

export interface Anomaly {
  code: AnomalyCode;
  /** Libellé en français, identique dans CPAL Video. */
  message: string;
}

export interface SourceLoudness {
  integrated_lufs: number;
  true_peak_dbtp: number;
  clip_runs: number;
  longest_silence_s: number;
  duration_s: number;
}

export interface OutputLoudness {
  integrated_lufs: number;
  true_peak_dbtp: number;
}

export interface Gain {
  gain_db: number;
  target_gain_db: number;
  capped: boolean;
}

/** ← `loudness::SoundReport` : bilan sonore joint à la fin du rendu. */
export interface SoundReport {
  /** `null` : non mesurable (musique utilisée telle quelle). */
  source: SourceLoudness | null;
  gain: Gain | null;
  /** `null` : non contrôlé. */
  output: OutputLoudness | null;
  anomalies: Anomaly[];
  tag: string;
  /** « Son : niveau du club ✓ » ou « Son : à vérifier ». */
  status: string;
}

/** ← `views::MusicSound` : mesure de prévention de la musique choisie. */
export interface MusicSound {
  /** Fichier mesuré : un résultat périmé (autre musique) est ignoré. */
  path: string;
  source: SourceLoudness | null;
  gain: Gain | null;
  anomalies: Anomaly[];
}

/** ← `views::VideoSoundCheck` : une phrase par vidéo vérifiée. */
export interface VideoSoundCheck {
  name: string;
  verdict: string;
  anomalies: Anomaly[];
}

/** Événement `sound://progress`. */
export interface SoundCheckProgress {
  done: number;
  total: number;
}

export interface VideoResult {
  path: string;
  size_bytes: number;
  duration_s: number;
}

/** ← `settings.json` : `update_mode`. « ask » = pas encore choisi (aucune requête réseau). */
export type UpdateMode = "ask" | "off" | "stable" | "beta";

/** ← `views::UpdateInfo` : mise à jour trouvée par la dernière vérification. */
export interface UpdateInfo {
  version: string;
  prerelease: boolean;
  /** Notes de version en TEXTE BRUT (jamais de HTML). */
  notes: string;
  date: string | null;
}

/** ← `views::UpdateStatus` ; `last_check` en secondes Unix. */
export interface UpdateStatus {
  supported: boolean;
  mode: UpdateMode;
  current_version: string;
  last_check: number | null;
  available: UpdateInfo | null;
  /** Installée : il ne reste qu'à redémarrer (`available` décrit alors la version installée). */
  restart_required: boolean;
}

/** Événement `update://progress`. */
export interface UpdateProgress {
  phase: "download" | "install" | "done";
  downloaded: number;
  total: number | null;
}

export type Unlisten = () => void;
