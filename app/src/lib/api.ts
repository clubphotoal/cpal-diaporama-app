// Couche d'accès au backend : TOUT ce que l'interface demande au backend passe par l'objet
// `api` ci-dessous (interface `Api`). Deux implémentations, choisies au démarrage :
//  - dans Tauri (`window.__TAURI_INTERNALS__` présent) : `api.tauri.ts`, qui appelle `invoke`
//    avec les noms de commandes Rust en snake_case (étape B de la phase 3) ;
//  - sinon, en développement seulement (navigateur, `npm run dev`) : `api.mock.ts`, données
//    fictives du prototype ; en production, échec explicite (aucune donnée fictive).
// Les types échangés sont dans `types.ts` (miroirs des types `serde` de `diaporama-core`).

import type {
  AppInfo,
  CreditsSource,
  MusicInfo,
  MusicSound,
  Presentation,
  PresetStatus,
  ProjectView,
  RecentProject,
  RenderProgress,
  RereadResult,
  Slideshow,
  SoundCheckProgress,
  SuggestResult,
  Unlisten,
  UpdateMode,
  UpdateProgress,
  UpdateStatus,
  VideoSoundCheck,
} from "./types";

/** Liens de « À propos » ; les adresses sont fixées côté Rust (`ExternalLink`). */
export type ExternalLink = "club" | "contact" | "source";

export interface Api {
  // --- Application ---------------------------------------------------------------------------
  /** Version de l'application et du paramètre d'export, système, App Translocation. */
  appInfo(): Promise<AppInfo>;
  /** Enregistre l'auteur par défaut (vide : retiré) ; renvoie la valeur nettoyée. */
  setDefaultAuthor(author: string): Promise<string>;
  /** Vide le cache (vignettes, aperçus) : jamais les photos ni les projets. */
  clearCache(): Promise<void>;
  /** Ouvre le dossier des journaux dans le gestionnaire de fichiers. */
  openLogs(): Promise<void>;
  /** Ouvre la page des versions dans le navigateur (systèmes sans installation automatique). */
  openReleases(): Promise<void>;
  /** Ouvre un lien fixe de « À propos » : site du club, courriel au club, code source. */
  openLink(link: ExternalLink): Promise<void>;

  // --- Paramètre d'export Lightroom ----------------------------------------------------------
  presetStatus(): Promise<PresetStatus>;
  /** Copie le paramètre dans le dossier de Lightroom Classic (sur clic du membre). */
  installPreset(): Promise<PresetStatus>;
  /** Fenêtre d'enregistrement du fichier `.lrtemplate` ; renvoie le chemin, `null` si annulé. */
  savePresetFile(): Promise<string | null>;

  // --- Dossier d'images et projet ------------------------------------------------------------
  recentProjects(): Promise<RecentProject[]>;
  /**
   * « Retirer » un projet récent (D-41) : supprime seulement les fichiers de l'application pour
   * ce dossier (titres, ordre, réglages, vignettes) ; le dossier d'images n'est jamais touché.
   * Refusé pour le projet ouvert ; un projet inconnu ne fait rien.
   */
  forgetProject(sourceFolder: string): Promise<void>;
  /** « Nouveau diaporama » : oublie le projet courant et la musique (rien n'est supprimé). */
  newProject(): Promise<void>;
  /** Fenêtre de choix de dossier ; `null` si annulé. */
  chooseSourceFolder(): Promise<string | null>;
  /** Dossier déposé sur la fenêtre (glisser-déposer). */
  onFolderDropped(callback: (folder: string) => void): Promise<Unlisten>;
  /** Dépôt refusé (plusieurs éléments, fichier qui n'est pas un JPEG…) : message en français. */
  onFolderDropRefused(callback: (message: string) => void): Promise<Unlisten>;
  /**
   * Lit le dossier, crée ou recharge le projet ; le dossier source n'est jamais modifié. La
   * musique déjà choisie dans la session est conservée si le projet n'en a pas.
   */
  openProject(folder: string): Promise<ProjectView>;
  rereadFolder(): Promise<RereadResult>;

  // --- Photos --------------------------------------------------------------------------------
  /** Vignette JPEG/PNG en data-URL (`size` : plus grand côté, en pixels). */
  thumbnail(file: string, size: number): Promise<string>;
  setPhotoTitle(file: string, title: string): Promise<void>;
  /**
   * Propose un titre aux photos retenues sans titre (D-41), d'après la légende, les mots-clés et
   * le lieu de Lightroom ; ne touche jamais un titre existant. Renvoie le projet relu.
   */
  suggestMissingTitles(): Promise<SuggestResult>;
  /** Valide des titres suggérés : ils deviennent les titres du membre. */
  acceptSuggestedTitles(files: string[]): Promise<void>;
  /** Nouvel ordre complet (noms de fichiers des photos retenues). */
  reorder(files: string[]): Promise<void>;
  exclude(file: string, excluded: boolean): Promise<void>;
  /** « Titres et auteur de Lightroom » / « Saisir moi-même » (D-21, D-33) : renvoie le projet relu. */
  setCreditsSource(mode: CreditsSource): Promise<ProjectView>;

  // --- Présentation --------------------------------------------------------------------------
  setSlideshow(slideshow: Slideshow, authorConfirmed: boolean): Promise<void>;
  setPresentation(presentation: Presentation): Promise<void>;
  /** Page titre composée par le moteur (data-URL). */
  previewTitlePage(): Promise<string>;
  /** Page de fin composée par le moteur (data-URL) ; `null` s'il n'y a ni texte ni crédit à montrer. */
  previewEndPage(): Promise<string | null>;
  /** Photo `index` (rang dans les photos retenues) composée par le moteur (data-URL). */
  previewPhoto(index: number): Promise<string>;

  // --- Musique -------------------------------------------------------------------------------
  /**
   * Fenêtre de choix du fichier, puis analyse (durée audible, forme d'onde, étiquettes). Ne
   * demande pas de projet : le backend garde la musique de la session.
   */
  chooseMusic(): Promise<MusicInfo | null>;
  musicInfo(): Promise<MusicInfo | null>;
  setMusicTags(title: string, artist: string, confirmed: boolean): Promise<void>;
  /**
   * Niveau sonore de la musique de la session (D-40, prévention) : plage audible entière,
   * en arrière-plan. Ne renvoie jamais d'erreur pour une raison de son (`source: null`).
   */
  measureMusic(): Promise<MusicSound>;

  // --- Vidéo ---------------------------------------------------------------------------------
  /** Aperçu 540p : la progression arrive par `onProgress`. */
  renderPreview(): Promise<void>;
  /** Fenêtre d'enregistrement, ouverte à chaque fois ; chemin complet `.mp4`, `null` si annulé. */
  chooseVideoOutput(suggestedName: string): Promise<string | null>;
  /** Lance la création ; la progression arrive par `onProgress`. Un seul rendu à la fois. */
  createVideo(output: string): Promise<void>;
  cancelRender(): Promise<void>;
  onProgress(callback: (event: RenderProgress) => void): Promise<Unlisten>;
  /** « Lire » : ouvre le fichier avec l'application par défaut du système. */
  openFile(path: string): Promise<void>;
  /** « Afficher dans le Finder / l'Explorateur ». */
  revealFile(path: string): Promise<void>;

  // --- Niveau sonore du club (D-40) ----------------------------------------------------------
  /**
   * « Vérifier le son de vidéos… » : boîte native de sélection multiple ouverte côté Rust, puis
   * un verdict par vidéo. `null` si la boîte est fermée sans choix ou si la vérification est
   * annulée. Rien n'est conservé.
   */
  checkVideosSound(): Promise<VideoSoundCheck[] | null>;
  cancelSoundCheck(): Promise<void>;
  onSoundProgress(callback: (event: SoundCheckProgress) => void): Promise<Unlisten>;

  // --- Mises à jour (greffon officiel, côté Rust seulement) ------------------------------------
  /** État des mises à jour : jamais de réseau. */
  updateStatus(): Promise<UpdateStatus>;
  /** Enregistre le choix de l'usager (« off », « stable » ou « beta ») : jamais de réseau. */
  setUpdateMode(mode: UpdateMode): Promise<UpdateStatus>;
  /**
   * Vérification. Automatique (`manual` faux) : seulement en mode « stable »/« beta » sur un
   * système pris en charge, au plus une fois par 24 h, ignore la version sautée. Manuelle : dans
   * tous les modes (sans canal choisi, celui de la version installée), 60 s minimum entre deux
   * vérifications. Erreur réseau : message français court.
   */
  checkUpdate(manual: boolean): Promise<UpdateStatus>;
  /** « Ignorer cette version » : elle n'est plus proposée par les vérifications automatiques. */
  skipUpdate(version: string): Promise<UpdateStatus>;
  /** Télécharge et installe la mise à jour trouvée ; refusé pendant un rendu. */
  installUpdate(): Promise<void>;
  /** Redémarre l'application après l'installation. */
  restartApp(): Promise<void>;
  onUpdateProgress(callback: (event: UpdateProgress) => void): Promise<Unlisten>;

  /**
   * URL lisible par `<video>` / `<audio>` pour un fichier du cache (aperçu, copie de la
   * musique) : protocole d'asset dans Tauri, `null` dans le navigateur (mode démonstration).
   */
  mediaUrl(path: string): string | null;
}

/** Vrai quand la page tourne dans la fenêtre Tauri. */
export const inTauri: boolean = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/**
 * Le backend fictif n'existe que pour `npm run dev` dans un navigateur et pour les tests
 * (vitest : `DEV` vrai). Dans un paquet de production, il n'est ni choisi ni embarqué (M-17).
 */
export const useMock: boolean = !inTauri && import.meta.env.DEV;

export const BACKEND_UNAVAILABLE =
  "Le moteur de l'application est introuvable : CPAL Diaporama ne peut pas fonctionner. Fermez-la puis relancez-la, ou réinstallez-la.";

/** Production sans Tauri : chaque appel échoue avec un message clair, jamais de données fictives. */
function unavailableApi(): Api {
  return new Proxy({} as Api, {
    get: (_t, name) => (name === "mediaUrl" ? () => null : () => Promise.reject(new Error(BACKEND_UNAVAILABLE))),
  });
}

export const api: Api = inTauri
  ? (await import("./api.tauri")).tauriApi
  : import.meta.env.DEV
    ? (await import("./api.mock")).mockApi
    : unavailableApi();
