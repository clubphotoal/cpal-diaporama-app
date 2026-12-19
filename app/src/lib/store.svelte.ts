// État de l'interface (runes Svelte 5) : un seul objet `app`, partagé par tous les composants.
// Les règles (ordre, filtre « Sans titre », éléments bloquants, durée, message E4) sont dans
// `logic.ts` (fonctions pures testées) ; ici on garde l'état, on appelle `api` et on annonce
// les changements aux lecteurs d'écran.

import { tick } from "svelte";
import { api } from "./api";
import {
  applyOrder,
  authorsOf,
  backgroundName,
  baseName,
  blockingItems,
  CORNER_CLASS,
  checks,
  clampIndex,
  countSuggested,
  countUntitled,
  defaultPresentation,
  endPageOf,
  filterSnapshot,
  filterStatus,
  formatDuration,
  hasTitle,
  included,
  limitEndText,
  monotonePercent,
  moveBefore,
  plural,
  presentationDefaults,
  preventionAnomalies,
  primaryAction,
  sortedOrder,
  suggestedVideoName,
  suggestionMessage,
  shouldAskUpdateMode,
  UPDATE_CHECK_DELAY_MS,
  UPDATE_RECHECK_MS,
  updatesEnabled,
  swapNeighbour,
  timelineStats,
  suggestedSnapshot,
  untitledSnapshot,
  visibleTiles,
  type CardNumber,
  type CheckItem,
  type PhotoFilter,
  type RenderStateName,
  type SortKey,
} from "./logic";
import { mockUi } from "./mockUi.svelte";
import { thumbCache } from "./thumbs";
import type {
  AppInfo,
  CreditsSource,
  MusicInfo,
  PhotoTitleCorner,
  Background,
  PhotoView,
  Presentation,
  PresetStatus,
  ProjectView,
  RecentProject,
  RenderProgress,
  Slideshow,
  MusicSound,
  SoundCheckProgress,
  SoundReport,
  UpdateMode,
  UpdateProgress,
  UpdateStatus,
  VideoSoundCheck,
} from "./types";

export type Screen = "home" | "app";
export type StageTab = "title" | "photo" | "end";

export interface Toast {
  id: number;
  message: string;
  action?: { label: string; run: () => void };
}

export interface FolderInfo {
  name: string;
  path: string;
  ignored: number;
}

export interface RenderView {
  state: RenderStateName;
  pct: number;
  eta: number | null;
  /** Nom du fichier `.mp4` choisi. */
  name: string;
  path: string | null;
  size: number | null;
  duration: number | null;
  message: string | null;
  /** Bilan sonore de la vidéo produite (D-40) ; `null` si absent. */
  sound: SoundReport | null;
}

export interface PreviewView {
  state: "idle" | "running" | "ready";
  pct: number;
  path: string | null;
}

export interface CardMeta {
  done: boolean;
  warn: boolean;
  summary: string;
  /** Carte Photos : texte avant le lien « N sans titre » et nombre de photos sans titre. */
  prefix: string;
  untitled: number;
}

const idleRender = (): RenderView => ({ state: "idle", pct: 0, eta: null, name: "", path: null, size: null, duration: null, message: null, sound: null });
const idlePreview = (): PreviewView => ({ state: "idle", pct: 0, path: null });

const TEXT_SIZE_KEY = "cpal-diaporama.text-size";
const TITLE_DEBOUNCE_MS = 300;
export const CARD_NAMES = ["Dossier d'images", "Photos", "Musique", "Page titre et page de fin", "Vidéo"] as const;
const SORT_LABELS: Record<Exclude<SortKey, "perso">, string> = {
  dossier: "ordre du dossier",
  date: "date de prise de vue",
  nom: "nom du fichier",
  alea: "ordre aléatoire",
};

const reduceMotion = (): boolean =>
  typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;

function readTextLarge(): boolean {
  try {
    return localStorage.getItem(TEXT_SIZE_KEY) === "large";
  } catch {
    return false;
  }
}

const errorMessage = (e: unknown): string => (e instanceof Error ? e.message : String(e));

class AppState {
  // --- Application -------------------------------------------------------------------------
  screen = $state<Screen>("home");
  info = $state<AppInfo | null>(null);
  preset = $state<PresetStatus | null>(null);
  recents = $state<RecentProject[]>([]);
  textLarge = $state(false);
  live = $state("");
  toasts = $state<Toast[]>([]);
  aboutOpen = $state(false);
  settingsOpen = $state(false);
  presetFileOpen = $state(false);
  /** Projet récent dont la fenêtre « Oublier ce projet ? » est ouverte. */
  forgetTarget = $state<RecentProject | null>(null);
  /** « Suggérer les titres manquants » en cours. */
  suggesting = $state(false);

  // --- Projet ------------------------------------------------------------------------------
  folder = $state<FolderInfo | null>(null);
  photos = $state<PhotoView[]>([]);
  credits = $state<CreditsSource>("lightroom");
  slideshow = $state<Slideshow>({ title: "", author: "", subtitle: "" });
  authorConfirmed = $state(true);
  presentation = $state<Presentation>(defaultPresentation());
  music = $state<MusicInfo | null>(null);

  // --- Cartes et photos --------------------------------------------------------------------
  openCard = $state<number>(1);
  filter = $state<PhotoFilter>("all");
  snapshot = $state<Set<string>>(new Set());
  sort = $state<SortKey>("dossier");
  stageTab = $state<StageTab>("title");
  previewIdx = $state(0);

  // --- Musique, aperçu, vidéo --------------------------------------------------------------
  playing = $state(false);
  playPos = $state(0);
  render = $state<RenderView>(idleRender());
  preview = $state<PreviewView>(idlePreview());

  // --- Niveau sonore du club (D-40) --------------------------------------------------------
  /** Mesure de prévention de la musique choisie (`null` : pas encore mesurée). */
  musicSound = $state<MusicSound | null>(null);
  /** « Vérifier le son de vidéos… » : état, progression, verdicts (rien n'est conservé). */
  soundCheckRunning = $state(false);
  soundCheckProgress = $state<SoundCheckProgress | null>(null);
  soundCheckResults = $state<VideoSoundCheck[] | null>(null);
  soundCheckError = $state<string | null>(null);
  #soundSeq = 0;

  // --- Mises à jour (accord de l'usager, canaux stable et bêta) ----------------------------
  /** `null` tant que le backend n'a pas répondu. */
  updateStatus = $state<UpdateStatus | null>(null);
  /** Une vérification est en cours (automatique ou manuelle). */
  updateChecking = $state(false);
  /** La fenêtre de confirmation (version, notes, boutons) est ouverte. */
  updateConfirmOpen = $state(false);
  /** Fermée sans réponse : la question est reposée au prochain lancement, pas avant. */
  updateQuestionDismissed = $state(false);
  updateInstalling = $state(false);
  updateProgress = $state<UpdateProgress | null>(null);
  /** Installation terminée : il ne reste qu'à redémarrer (état du backend, jamais retéléchargé). */
  updateReady = $derived(this.updateStatus?.restart_required ?? false);
  updateError = $state<string | null>(null);

  // --- Dérivés -----------------------------------------------------------------------------
  /** Question du premier lancement (mode « ask », système pris en charge). */
  updateQuestionOpen = $derived(shouldAskUpdateMode(this.updateStatus) && !this.updateQuestionDismissed);
  /** Mise à jour proposée par la dernière vérification. */
  updateAvailable = $derived(this.updateStatus?.available ?? null);
  /** Photos retenues, dans l'ordre. */
  kept = $derived(included(this.photos));
  photoCount = $derived(this.kept.length);
  /** Page de fin : texte, crédit musical confirmé, affichée ou non (D-38). */
  end = $derived(endPageOf(this.presentation, this.music));
  stats = $derived(timelineStats(this.photoCount, this.music, this.presentation));
  /** Avertissements sonores non bloquants de la musique choisie. */
  musicSoundWarnings = $derived(
    this.music && this.musicSound?.path === this.music.path ? preventionAnomalies(this.musicSound) : [],
  );
  items = $derived(
    checks({
      folderName: this.folder?.name ?? null,
      photos: this.photos,
      music: this.music,
      musicSoundWarnings: this.musicSoundWarnings,
      slideshow: this.slideshow,
      authorConfirmed: this.authorConfirmed,
    }),
  );
  missing = $derived(blockingItems(this.items));
  primary = $derived(primaryAction(this.items, this.render.state));
  untitledCount = $derived(countUntitled(this.photos));
  /** Titres suggérés (D-41) en attente de validation. */
  suggestedCount = $derived(countSuggested(this.photos));
  tiles = $derived(visibleTiles(this.photos, this.filter, this.snapshot));
  filterInfo = $derived(filterStatus(this.photos, this.filter, this.snapshot));
  authors = $derived(authorsOf(this.photos));
  /** Auteur par défaut (« Paramètres ») ; vide = non configuré. */
  defaultAuthor = $derived(this.info?.default_author ?? "");
  index = $derived(clampIndex(this.previewIdx, this.photoCount));
  stagePhoto = $derived<PhotoView | undefined>(this.kept[this.index]);
  rendering = $derived(this.render.state === "running");
  os = $derived(this.info?.os ?? "linux");
  /** Libellé du gestionnaire de fichiers selon le système. */
  fileManager = $derived(
    this.os === "macos" ? "le Finder" : this.os === "windows" ? "l'Explorateur" : "le gestionnaire de fichiers",
  );
  modalOpen = $derived(
    this.aboutOpen ||
    this.settingsOpen ||
    this.presetFileOpen ||
    this.forgetTarget !== null ||
    this.updateQuestionOpen ||
    this.updateConfirmOpen ||
    mockUi.dialog !== null,
  );

  // --- Minuteries internes -----------------------------------------------------------------
  #toastId = 0;
  #playTimer: ReturnType<typeof setInterval> | null = null;
  #audio: HTMLAudioElement | null = null;
  #audioUrl = "";
  /** Titres de photos en attente d'envoi (saisie récente), par fichier. */
  #titleTimers = new Map<string, { timer: ReturnType<typeof setTimeout>; value: string }>();
  #slideshowTimer: ReturnType<typeof setTimeout> | null = null;
  /** Change à chaque changement de projet : un toast ou une réponse d'un projet précédent est ignoré. */
  #projectGen = 0;
  /** Numéro de la dernière demande d'ouverture de dossier : les réponses plus anciennes sont périmées. */
  #openSeq = 0;
  #unlisten: Array<() => void> = [];
  #updateTimer: ReturnType<typeof setTimeout> | null = null;
  /** Le canal a changé pendant une vérification : on revérifie la nouvelle une fois celle-ci finie. */
  #recheckUpdates = false;
  /** Une demande de création est en cours (fenêtre d'enregistrement ouverte, rendu pas encore parti). */
  #creating = false;

  // =========================================================================================
  // Démarrage

  async init(): Promise<void> {
    this.textLarge = readTextLarge();
    this.#applyTextSize();
    mockUi.notify = (m) => this.toast(m);
    const [info, preset, recents] = await Promise.all([
      api.appInfo().catch(() => null),
      api.presetStatus().catch(() => null),
      api.recentProjects().catch(() => []),
    ]);
    this.info = info;
    this.preset = preset;
    this.recents = recents;
    try {
      this.#unlisten.push(await api.onProgress((e) => this.#onProgress(e)));
      this.#unlisten.push(await api.onSoundProgress((p) => (this.soundCheckProgress = p)));
      this.#unlisten.push(await api.onFolderDropped((path) => void this.openFolder(path, true)));
      this.#unlisten.push(await api.onFolderDropRefused((message) => this.toast(message)));
      this.#unlisten.push(await api.onUpdateProgress((p) => this.#onUpdateProgress(p)));
    } catch (e) {
      this.#fail(e);
    }
    // Aucune requête réseau ici : l'état vient du backend, la vérification part 15 s plus tard
    // et seulement si l'usager a choisi « stable » ou « bêta ».
    this.updateStatus = await api.updateStatus().catch(() => null);
    this.#scheduleUpdateCheck();
  }

  destroy(): void {
    if (this.#updateTimer) clearTimeout(this.#updateTimer);
    this.#updateTimer = null;
    this.#unlisten.forEach((u) => u());
    this.#unlisten = [];
    this.#stopPlay();
  }

  // =========================================================================================
  // Mises à jour

  #scheduleUpdateCheck(delay = UPDATE_CHECK_DELAY_MS): void {
    if (this.#updateTimer) clearTimeout(this.#updateTimer);
    this.#updateTimer = null;
    if (!updatesEnabled(this.updateStatus)) return;
    this.#updateTimer = setTimeout(() => {
      this.#updateTimer = null;
      // Jamais pendant un rendu ni pendant une installation : on réessaie dans une minute
      // (sans réseau : le backend impose de toute façon ses 24 h).
      if (this.rendering || this.updateInstalling) {
        this.#scheduleUpdateCheck(60_000);
        return;
      }
      void this.checkUpdates(false);
      // Application ouverte plusieurs jours : une vérification par jour (le backend garde le dernier mot).
      this.#scheduleUpdateCheck(UPDATE_RECHECK_MS);
    }, delay);
  }

  /** Réponse à la question du premier lancement, ou sélecteur de « À propos ». */
  async setUpdateMode(mode: UpdateMode): Promise<void> {
    if (mode === "ask") return;
    try {
      this.updateStatus = await api.setUpdateMode(mode);
    } catch (e) {
      // Le mode n'a pas changé : on force le rafraîchissement pour que les radios redeviennent exactes.
      if (this.updateStatus) this.updateStatus = { ...this.updateStatus };
      this.#fail(e);
      return;
    }
    this.updateError = null;
    this.announce(
      mode === "off"
        ? "Mises à jour désactivées."
        : mode === "stable"
          ? "Mises à jour : versions stables."
          : "Mises à jour : versions stables et bêtas. Les bêtas sont des versions d'essai qui peuvent contenir des erreurs.",
    );
    // L'usager vient d'accepter : première vérification tout de suite (le backend limite à 24 h).
    if (!updatesEnabled(this.updateStatus)) this.#scheduleUpdateCheck();
    else if (this.updateChecking) this.#recheckUpdates = true;
    else void this.checkUpdates(false);
  }

  /** « Plus tard » sur la question : rien n'est enregistré, elle revient au prochain lancement. */
  dismissUpdateQuestion(): void {
    this.updateQuestionDismissed = true;
  }

  /**
   * Vérification. Automatique : silencieuse, respecte les 24 h du backend. Manuelle (bouton de
   * « À propos ») : réponse visible, dans tous les modes ; propose la mise à jour trouvée.
   */
  async checkUpdates(manual: boolean): Promise<void> {
    if (this.updateChecking || this.updateInstalling) return;
    if (!manual && (!updatesEnabled(this.updateStatus) || this.rendering)) return;
    this.updateChecking = true;
    this.updateError = null;
    try {
      const before = this.updateStatus?.available?.version ?? null;
      this.updateStatus = await api.checkUpdate(manual);
      const found = this.updateStatus.available;
      if (found && (manual || found.version !== before)) {
        this.announce(
          `Mise à jour disponible : version ${found.version}${found.prerelease ? " (bêta)" : ""}.`,
        );
        if (manual) this.updateConfirmOpen = true;
      } else if (manual) {
        this.toast(`Aucune mise à jour : vous avez la version la plus récente (${this.updateStatus.current_version}).`);
      }
    } catch (e) {
      // Échec : jamais de nouvelle tentative avant le créneau suivant (décidé par le backend).
      const message = errorMessage(e);
      if (manual) {
        this.updateError = message;
        this.toast(message);
      }
    } finally {
      this.updateChecking = false;
      if (this.#recheckUpdates) {
        this.#recheckUpdates = false;
        void this.checkUpdates(false);
      }
    }
  }

  openUpdateConfirm(): void {
    if (!this.updateAvailable) return;
    this.updateError = null;
    this.updateConfirmOpen = true;
  }

  /** « Plus tard » : la mise à jour reste proposée dans le bandeau. Sans effet pendant l'installation. */
  closeUpdateConfirm(): void {
    if (this.updateInstalling) return;
    this.updateConfirmOpen = false;
    this.updateProgress = null;
    this.updateError = null;
  }

  /** Système sans installation automatique (Linux) : page des versions, sur demande explicite. */
  openReleases(): void {
    api.openReleases().catch((e) => this.toast(errorMessage(e)));
  }

  async skipUpdate(): Promise<void> {
    const found = this.updateAvailable;
    if (!found || this.updateInstalling) return;
    try {
      this.updateStatus = await api.skipUpdate(found.version);
      this.updateConfirmOpen = false;
      this.announce(`Version ${found.version} ignorée.`);
    } catch (e) {
      this.#fail(e);
    }
  }

  async installUpdate(): Promise<void> {
    if (!this.updateAvailable || !this.updateStatus?.supported || this.updateInstalling || this.updateReady) return;
    if (this.rendering || this.#creating) {
      this.updateError = "Une vidéo est en cours de création : attendez la fin, puis réessayez.";
      this.announce(this.updateError);
      return;
    }
    this.updateInstalling = true;
    this.updateError = null;
    this.updateProgress = { phase: "download", downloaded: 0, total: null };
    this.announce("Téléchargement de la mise à jour.");
    try {
      await api.installUpdate();
      // Le backend garde « installée, redémarrage requis » : rien ne sera retéléchargé.
      this.updateStatus = await api.updateStatus();
      this.announce("Mise à jour installée. Redémarrez l'application pour l'utiliser.");
    } catch (e) {
      this.updateError = errorMessage(e);
      this.updateProgress = null;
      this.announce(this.updateError);
    } finally {
      this.updateInstalling = false;
    }
  }

  async restartApp(): Promise<void> {
    try {
      await api.restartApp();
    } catch (e) {
      this.#fail(e);
    }
  }

  #onUpdateProgress(p: UpdateProgress): void {
    if (!this.updateInstalling) return;
    this.updateProgress = p;
    if (p.phase === "install") this.announce("Installation de la mise à jour.");
  }

  // =========================================================================================
  // Annonces, notifications, focus

  announce(message: string): void {
    this.live = "";
    setTimeout(() => (this.live = message), 30);
  }

  toast(message: string, action?: Toast["action"]): void {
    const id = ++this.#toastId;
    this.toasts = [...this.toasts, { id, message, action }];
    this.announce(message);
    setTimeout(() => this.dismissToast(id), action ? 8000 : 5000);
  }

  dismissToast(id: number): void {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  async focusId(id: string): Promise<void> {
    await tick();
    document.getElementById(id)?.focus({ preventScroll: true });
  }

  #fail(e: unknown): void {
    this.toast(errorMessage(e));
  }

  // =========================================================================================
  // Accueil, application, réglages d'affichage

  goHome(): void {
    this.screen = "home";
    void this.refreshRecents();
  }

  /** Relit les projets récents ; en cas d'erreur, la liste reste inchangée (jamais d'exception). */
  async refreshRecents(): Promise<void> {
    try {
      this.recents = await api.recentProjects();
    } catch {
      /* liste inchangée */
    }
  }

  askForget(recent: RecentProject): void {
    this.forgetTarget = recent;
  }

  cancelForget(): void {
    this.forgetTarget = null;
  }

  /**
   * « Oublier » : retire le projet de la liste et supprime ses fichiers dans l'application (titres,
   * ordre, réglages, vignettes). Le dossier d'images n'est jamais touché. S'il est le projet
   * ouvert (on est à l'accueil mais la session le garde), on le ferme d'abord.
   */
  async confirmForget(): Promise<void> {
    const recent = this.forgetTarget;
    this.forgetTarget = null;
    if (!recent) return;
    const isOpen = this.folder?.path === recent.source_folder;
    if (isOpen && this.#blockedByRender()) return;
    try {
      if (isOpen) await this.#clearProject();
      await api.forgetProject(recent.source_folder);
      await this.refreshRecents();
      this.announce(`Projet retiré : ${recent.name}.`);
    } catch (e) {
      this.#fail(e);
      await this.refreshRecents();
    }
    void this.focusId(this.recents.length ? "recent-open-0" : "new-project-btn");
  }

  setTextLarge(large: boolean): void {
    this.textLarge = large;
    try {
      localStorage.setItem(TEXT_SIZE_KEY, large ? "large" : "normal");
    } catch {
      /* stockage indisponible : le choix vaut pour cette session */
    }
    this.#applyTextSize();
  }

  openAbout(): void {
    this.updateError = null; // l'échec d'une vérification précédente n'est plus d'actualité
    this.aboutOpen = true;
  }

  /** « Paramètres » : auteur par défaut, enregistré ; complète le diaporama ouvert s'il n'a pas d'auteur. */
  async setDefaultAuthor(value: string): Promise<void> {
    if (!this.info || value.trim() === this.defaultAuthor) return;
    try {
      const saved = await api.setDefaultAuthor(value);
      this.info = { ...this.info, default_author: saved };
      this.announce(saved ? `Auteur par défaut : ${saved}.` : "Auteur par défaut retiré.");
      this.#fillMissingAuthor();
    } catch (e) {
      this.#fail(e);
    }
  }

  /** Diaporama ouvert sans auteur : prend l'auteur par défaut. Un auteur déjà inscrit n'est jamais remplacé. */
  #fillMissingAuthor(): void {
    if (!this.folder || !this.defaultAuthor || this.slideshow.author.trim() || this.rendering) return;
    this.slideshow = { ...this.slideshow, author: this.defaultAuthor };
    this.authorConfirmed = true;
    this.#pushSlideshow();
  }

  #applyTextSize(): void {
    document.documentElement.dataset.textSize = this.textLarge ? "large" : "normal";
  }

  async installPreset(): Promise<void> {
    try {
      const before = this.preset?.state;
      this.preset = await api.installPreset();
      this.info = await api.appInfo().catch(() => this.info);
      this.announce(
        before === "update"
          ? "Paramètre mis à jour. Redémarrez Lightroom Classic pour le voir."
          : "Paramètre installé. Redémarrez Lightroom Classic pour le voir.",
      );
    } catch (e) {
      this.#fail(e);
    }
  }

  async savePresetFile(): Promise<boolean> {
    try {
      const path = await api.savePresetFile();
      if (path) this.toast(`Fichier enregistré : ${baseName(path)}.`);
      return path !== null;
    } catch (e) {
      this.#fail(e);
      return false;
    }
  }

  async clearCache(): Promise<void> {
    try {
      await api.clearCache();
      thumbCache.clear();
      this.toast("Cache vidé. Vos photos et vos projets n'ont pas été touchés.");
    } catch (e) {
      this.#fail(e);
    }
  }

  // =========================================================================================
  // Projet : nouveau, dossier d'images

  /**
   * Envoie tout de suite les saisies en attente (titres, diaporama) : à appeler AVANT de
   * changer de projet côté backend, pour qu'elles aillent au projet où elles ont été tapées.
   */
  #flushPending(): void {
    for (const [file, { timer, value }] of this.#titleTimers) {
      clearTimeout(timer);
      api.setPhotoTitle(file, value).catch((e) => this.#fail(e));
    }
    this.#titleTimers.clear();
    if (this.#slideshowTimer) {
      clearTimeout(this.#slideshowTimer);
      this.#slideshowTimer = null;
      api.setSlideshow({ ...this.slideshow }, this.authorConfirmed).catch((e) => this.#fail(e));
    }
  }

  /** Abandonne les saisies en attente (le projet courant vient de changer côté backend). */
  #dropPending(): void {
    for (const { timer } of this.#titleTimers.values()) clearTimeout(timer);
    this.#titleTimers.clear();
    if (this.#slideshowTimer) clearTimeout(this.#slideshowTimer);
    this.#slideshowTimer = null;
  }

  /** Le projet change : toasts (et leurs « Annuler ») et saisies en attente de l'ancien projet sont écartés. */
  #resetForNewProject(): void {
    this.#projectGen++;
    this.#dropPending();
    this.toasts = [];
  }

  /** L'aperçu « prêt » ne correspond plus au projet modifié. */
  #invalidatePreview(): void {
    if (this.preview.state === "ready") this.preview = idlePreview();
  }

  async newProject(): Promise<void> {
    if (this.#blockedByRender()) return;
    await this.#clearProject();
    this.openCard = 1;
    this.screen = "app";
    void this.focusId("cardh-1");
  }

  /** Oublie le projet courant (backend et interface) sans changer d'écran. */
  async #clearProject(): Promise<void> {
    this.#flushPending();
    this.#openSeq++;
    try {
      await api.newProject();
    } catch (e) {
      this.#fail(e);
    }
    this.#resetForNewProject();
    this.#stopPlay();
    this.folder = null;
    this.photos = [];
    this.credits = "lightroom";
    this.slideshow = { title: "", author: "", subtitle: "" };
    this.authorConfirmed = true;
    this.music = null;
    this.#soundSeq++;
    this.musicSound = null;
    this.presentation = defaultPresentation();
    this.filter = "all";
    this.snapshot = new Set();
    this.sort = "dossier";
    this.stageTab = "title";
    this.previewIdx = 0;
    this.render = idleRender();
    this.preview = idlePreview();
    thumbCache.clear();
  }

  #blockedByRender(): boolean {
    if (!this.rendering) return false;
    this.toast("Une création est en cours : annulez-la d'abord, ou attendez la fin.");
    return true;
  }

  async pickFolder(): Promise<void> {
    try {
      const path = await api.chooseSourceFolder();
      if (path) {
        await this.openFolder(path);
        void this.focusId("cardh-1");
      }
    } catch (e) {
      this.#fail(e);
    }
  }

  async openFolder(path: string, dropped = false): Promise<void> {
    if (this.#blockedByRender()) return;
    this.#flushPending();
    const seq = ++this.#openSeq;
    try {
      const view = await api.openProject(path);
      // Une demande plus récente (autre dossier, « Nouveau diaporama ») a pris le relais.
      if (seq !== this.#openSeq) return;
      this.#applyProject(view);
      if (dropped) this.toast(`Dossier « ${view.folder_name} » chargé.`);
      void this.focusId("cardh-1");
    } catch (e) {
      this.#fail(e);
    }
  }

  /** Ouvre un projet récent : même chose qu'un dossier choisi, la musique du projet revient. */
  async openRecent(recent: RecentProject): Promise<void> {
    await this.openFolder(recent.source_folder);
  }

  #applyProject(view: ProjectView): void {
    this.#resetForNewProject();
    this.#stopPlay();
    thumbCache.clear();
    this.folder = { name: view.folder_name, path: view.source_folder, ignored: view.ignored_files };
    this.photos = view.photos;
    this.credits = view.credits_source;
    this.music = view.music ?? this.music;
    if (view.music) this.#measureMusic();
    this.presentation = view.presentation;
    const fresh = !view.slideshow.title.trim() && !view.slideshow.author.trim();
    if (fresh) {
      const d = presentationDefaults(view.folder_name, view.photos, view.credits_source, view.slideshow.subtitle, this.defaultAuthor);
      this.slideshow = d.slideshow;
      this.authorConfirmed = d.authorConfirmed;
      this.#pushSlideshow();
    } else {
      this.slideshow = view.slideshow;
      this.authorConfirmed = view.author_confirmed;
      this.#fillMissingAuthor();
    }
    this.filter = "all";
    this.snapshot = new Set();
    this.sort = "dossier";
    this.stageTab = "title";
    this.render = idleRender();
    this.preview = idlePreview();
    this.previewIdx = Math.max(0, included(view.photos).findIndex(hasTitle));
    this.openCard = 1;
    this.screen = "app";
    const n = included(view.photos).length;
    this.announce(n ? `Dossier ${view.folder_name} : ${plural(n, "photo", "photos")}.` : "Dossier vide.");
  }

  async reread(): Promise<void> {
    try {
      const r = await api.rereadFolder();
      this.photos = r.project.photos;
      this.#invalidatePreview();
      this.snapshot = filterSnapshot(this.photos, this.filter);
      const parts: string[] = [];
      if (r.added > 0) {
        parts.push(
          r.added > 1
            ? `${r.added} nouvelles photos ajoutées à la fin et signalées`
            : "1 nouvelle photo ajoutée à la fin et signalée",
        );
      }
      if (r.removed > 0) parts.push(`${plural(r.removed, "photo disparue", "photos disparues")} du dossier`);
      this.toast(
        parts.length
          ? `Dossier relu : ${parts.join(", ")}. Vos titres modifiés sont conservés.`
          : "Dossier relu : aucun changement.",
      );
    } catch (e) {
      this.#fail(e);
    }
  }

  /** « Les ignorer » : retire du diaporama les photos hors séquence. */
  ignoreOutOfSequence(): void {
    const files = this.kept.filter((p) => p.out_of_sequence).map((p) => p.file);
    for (const file of files) this.#setExcluded(file, true);
    this.#refreshAuthorIfGone();
    this.toast(plural(files.length, "fichier ignoré", "fichiers ignorés") + ".");
  }

  /** Après avoir retiré des photos : l'auteur proposé n'existe peut-être plus (mode Lightroom). */
  #refreshAuthorIfGone(): void {
    if (this.credits !== "lightroom") return;
    if (this.authors.some((a) => a.name === this.slideshow.author)) return;
    const d = presentationDefaults(this.folder?.name ?? "", this.photos, "lightroom", this.slideshow.subtitle, this.defaultAuthor);
    this.slideshow = { ...this.slideshow, author: d.slideshow.author };
    this.authorConfirmed = d.authorConfirmed;
    this.#pushSlideshow();
  }

  // =========================================================================================
  // Cartes

  setOpen(n: number, focus = false): void {
    this.openCard = n;
    if (n !== 3) this.#stopPlay();
    if (n) {
      void tick().then(() => {
        const h = document.getElementById(`cardh-${n}`);
        if (!h) return;
        if (focus) h.focus({ preventScroll: true });
        h.scrollIntoView({ block: "nearest", behavior: reduceMotion() ? "auto" : "smooth" });
      });
    }
  }

  toggleCard(n: number): void {
    this.setOpen(this.openCard === n ? 0 : n);
    void this.focusId(`cardh-${n}`);
  }

  cardMeta(n: CardNumber): CardMeta {
    const s = this.stats;
    const f = this.folder;
    const ok = !!f && s.photos > 0;
    const m = this.music;
    const none = { warn: false, prefix: "", untitled: 0 };
    switch (n) {
      case 1:
        return {
          ...none,
          done: ok,
          warn: !!f && s.photos === 0,
          summary: !f
            ? "Aucun dossier choisi"
            : s.photos === 0
              ? `Dossier vide : ${f.name}`
              : `${f.name} · ${plural(s.photos, "photo", "photos")}${this.kept.some((p) => p.out_of_sequence) ? " · fichiers hors séquence" : ""}`,
        };
      case 2: {
        const k = ok ? this.untitledCount : 0;
        const sg = ok ? this.suggestedCount : 0;
        return {
          done: ok,
          warn: ok && (k > 0 || sg > 0),
          summary: !ok
            ? "Choisissez d'abord un dossier d'images"
            : `${plural(s.photos, "photo", "photos")}${k ? ` · ${plural(k, "sans titre", "sans titre")}` : " · toutes avec un titre"}${sg ? ` · ${plural(sg, "titre suggéré", "titres suggérés")} à vérifier` : ""}`,
          prefix: ok && k ? `${plural(s.photos, "photo", "photos")} · ` : "",
          untitled: k,
        };
      }
      case 3:
        return {
          ...none,
          done: !!m && !s.tooShort,
          warn: s.tooShort || (!!m && this.musicSoundWarnings.length > 0),
          summary: !m
            ? "Aucune musique choisie"
            : s.tooShort
              ? `Musique trop courte pour ${plural(s.photos, "photo", "photos")}`
              : `${m.title ? m.title + (m.artist ? " — " + m.artist : "") : m.file_name} · ${formatDuration(s.audible)}`,
        };
      case 4: {
        const pr = this.items[3];
        return {
          ...none,
          done: pr.state === "ok",
          warn: pr.state === "missing" && !!this.slideshow.title,
          summary:
            pr.state === "ok"
              ? `${this.slideshow.title} · ${this.slideshow.author}${this.end.shown ? " · page de fin" : ""}`
              : `${this.slideshow.title || "Titre à saisir"} · ${pr.detail.toLowerCase()}`,
        };
      }
      default: {
        const r = this.render;
        return {
          ...none,
          done: r.state === "done",
          summary:
            r.state === "running"
              ? `Création en cours : ${Math.round(r.pct)} %`
              : r.state === "cancelled"
                ? "Création annulée"
                : r.state === "error"
                  ? "La création a échoué"
                  : r.state === "done"
                    ? `Terminée : ${r.name}`
                    : "Pas encore créée",
        };
      }
    }
  }

  runShortcut(item: CheckItem): void {
    if (item.shortcut === "showUntitled") this.showUntitled();
    else if (item.shortcut === "showSuggested") this.showSuggested();
    else this.setOpen(item.card, true);
  }

  runPrimary(): void {
    const p = this.primary;
    if (p.kind === "goto") this.setOpen(p.card, true);
    else if (p.kind === "playVideo") void this.playVideo();
    else void this.create();
  }

  // =========================================================================================
  // Photos : filtre, titres, ordre, retrait

  showUntitled(): void {
    this.filter = "untitled";
    this.snapshot = untitledSnapshot(this.photos);
    this.openCard = 2;
    this.announce(`Filtre « Sans titre » : ${plural(this.snapshot.size, "photo", "photos")}.`);
    void this.#focusFirstTitle();
  }

  showAll(): void {
    this.filter = "all";
    this.announce(`Toutes les photos : ${this.photoCount}.`);
    void this.focusId("filter-all");
  }

  /** Filtre « Titres suggérés » (D-41) : les photos à titre suggéré au moment du clic. */
  showSuggested(): void {
    this.filter = "suggested";
    this.snapshot = suggestedSnapshot(this.photos);
    this.openCard = 2;
    this.announce(`Filtre « Titres suggérés » : ${plural(this.snapshot.size, "photo", "photos")}.`);
    void this.#focusFirstTitle();
  }

  refreshFilter(): void {
    if (this.filter === "suggested") {
      this.snapshot = suggestedSnapshot(this.photos);
      this.announce(
        this.snapshot.size
          ? `Liste actualisée : ${plural(this.snapshot.size, "titre suggéré", "titres suggérés")}.`
          : "Liste actualisée : aucun titre suggéré à valider.",
      );
      void (this.snapshot.size ? this.#focusFirstTitle() : this.focusId("filter-all"));
      return;
    }
    this.snapshot = untitledSnapshot(this.photos);
    this.announce(
      this.snapshot.size
        ? `Liste actualisée : ${plural(this.snapshot.size, "photo sans titre", "photos sans titre")}.`
        : "Liste actualisée : toutes les photos ont un titre.",
    );
    void this.#focusFirstTitle();
  }

  /**
   * « Suggérer les titres manquants » (D-41) : le moteur propose un titre aux photos sans titre
   * d'après la légende, les mots-clés et le lieu de Lightroom. Rien n'est écrit dans les fichiers.
   */
  async suggestTitles(): Promise<void> {
    if (this.suggesting || this.untitledCount === 0) return;
    this.suggesting = true;
    const gen = this.#projectGen;
    try {
      this.#flushPending();
      const r = await api.suggestMissingTitles();
      if (gen !== this.#projectGen) return;
      // Fusion : seules les photos encore sans titre ici reçoivent leur suggestion (une saisie
      // faite pendant l'appel n'est jamais écrasée).
      const byFile = new Map(r.project.photos.map((p) => [p.file, p]));
      for (const p of this.photos) {
        const s = byFile.get(p.file);
        if (s?.title_suggested && !hasTitle(p) && !this.#titleTimers.has(p.file)) {
          p.title = s.title;
          p.title_suggested = true;
          p.title_edited = false;
        }
      }
      if (r.suggested > 0) this.#invalidatePreview();
      this.toast(suggestionMessage(r.suggested));
    } catch (e) {
      this.#fail(e);
    } finally {
      this.suggesting = false;
    }
  }

  /** « Valider » : le titre suggéré devient le titre du membre. */
  acceptSuggested(file: string): void {
    const p = this.photos.find((x) => x.file === file);
    if (!p?.title_suggested) return;
    p.title_suggested = false;
    p.title_edited = true;
    api.acceptSuggestedTitles([file]).catch((e) => this.#fail(e));
    this.announce("Titre validé.");
  }

  /** « Valider tous les titres suggérés ». */
  acceptAllSuggested(): void {
    const files = this.kept.filter((p) => p.title_suggested).map((p) => p.file);
    if (files.length === 0) return;
    for (const p of this.photos) {
      if (files.includes(p.file)) {
        p.title_suggested = false;
        p.title_edited = true;
      }
    }
    api.acceptSuggestedTitles(files).catch((e) => this.#fail(e));
    this.announce(`${plural(files.length, "titre validé", "titres validés")}.`);
  }

  async #focusFirstTitle(): Promise<void> {
    await tick();
    const input = document.querySelector<HTMLElement>("#grid .tinput");
    if (input) input.focus({ preventScroll: true });
    else document.getElementById("show-all-btn")?.focus({ preventScroll: true });
  }

  setPhotoTitle(file: string, value: string): void {
    const p = this.photos.find((x) => x.file === file);
    if (!p) return;
    const before = hasTitle(p);
    p.title = value;
    p.title_edited = true;
    p.title_suggested = false;
    const after = hasTitle(p);
    if (before !== after) {
      const k = this.untitledCount;
      this.announce(
        after
          ? `Titre ajouté. ${k === 0 ? "Toutes les photos ont un titre." : plural(k, "photo sans titre", "photos sans titre") + "."}`
          : `Photo sans titre. ${k} sans titre.`,
      );
    }
    this.previewIdx = this.kept.findIndex((x) => x.file === file);
    this.stageTab = "photo";
    this.#invalidatePreview();
    clearTimeout(this.#titleTimers.get(file)?.timer);
    this.#titleTimers.set(file, {
      timer: setTimeout(() => {
        this.#titleTimers.delete(file);
        api.setPhotoTitle(file, value).catch((e) => this.#fail(e));
      }, TITLE_DEBOUNCE_MS),
      value,
    });
  }

  /** Nouvel ordre des photos retenues. `custom` : marque l'ordre comme « personnalisé ». */
  #setOrder(files: string[], custom: boolean): void {
    this.photos = applyOrder(this.photos, files);
    this.#invalidatePreview();
    if (custom) this.sort = "perso";
    api.reorder(files).catch((e) => this.#fail(e));
  }

  #keptFiles(): string[] {
    return this.kept.map((p) => p.file);
  }

  move(file: string, delta: -1 | 1): void {
    if (this.filter !== "all") return;
    const next = swapNeighbour(this.#keptFiles(), file, delta);
    this.#setOrder(next, true);
    this.announce(`Photo déplacée en position ${next.indexOf(file) + 1} sur ${next.length}.`);
  }

  dropMove(file: string, target: string, after: boolean): void {
    if (this.filter !== "all") return;
    const next = moveBefore(this.#keptFiles(), file, target, after);
    this.#setOrder(next, true);
    this.announce(`Photo déplacée en position ${next.indexOf(file) + 1} sur ${next.length}.`);
  }

  applySort(key: Exclude<SortKey, "perso">): void {
    this.#setOrder(sortedOrder(this.photos, key, Date.now() & 0xffff), false);
    this.sort = key;
    this.announce(`Photos triées : ${SORT_LABELS[key]}.`);
  }

  #setExcluded(file: string, excluded: boolean): void {
    const p = this.photos.find((x) => x.file === file);
    if (!p) return;
    p.excluded = excluded;
    this.#invalidatePreview();
    api.exclude(file, excluded).catch((e) => this.#fail(e));
  }

  /** Retire une photo du diaporama (le fichier n'est jamais supprimé) ; annulable 8 s. */
  remove(file: string): void {
    const at = this.kept.findIndex((p) => p.file === file);
    if (at < 0) return;
    const gen = this.#projectGen;
    this.#setExcluded(file, true);
    this.toast("Photo retirée du diaporama. Le fichier n'est pas supprimé.", {
      label: "Annuler",
      run: () => {
        // Le projet a changé depuis : l'annulation ne s'applique plus.
        if (gen !== this.#projectGen) return;
        this.#setExcluded(file, false);
        const files = this.#keptFiles().filter((f) => f !== file);
        files.splice(at, 0, file);
        this.photos = applyOrder(this.photos, files);
        api.reorder(files).catch((e) => this.#fail(e));
        this.announce("Photo remise.");
      },
    });
  }

  // =========================================================================================
  // Présentation

  async setCredits(mode: CreditsSource): Promise<void> {
    if (mode === this.credits) return;
    try {
      const view = await api.setCreditsSource(mode);
      this.credits = view.credits_source;
      this.photos = view.photos;
      this.#invalidatePreview();
      const d = presentationDefaults(this.folder?.name ?? "", this.photos, mode, this.slideshow.subtitle, this.defaultAuthor);
      this.slideshow = d.slideshow;
      this.authorConfirmed = d.authorConfirmed;
      this.#pushSlideshow();
      this.snapshot = filterSnapshot(this.photos, this.filter);
      this.stageTab = "title";
      this.announce(
        mode === "lightroom" ? "Titres et auteur de Lightroom." : "Saisie manuelle des titres et de l'auteur.",
      );
    } catch (e) {
      this.#fail(e);
    }
  }

  #pushSlideshow(): void {
    if (!this.folder) return;
    this.#invalidatePreview();
    if (this.#slideshowTimer) clearTimeout(this.#slideshowTimer);
    this.#slideshowTimer = setTimeout(() => {
      this.#slideshowTimer = null;
      api.setSlideshow({ ...this.slideshow }, this.authorConfirmed).catch((e) => this.#fail(e));
    }, TITLE_DEBOUNCE_MS);
  }

  setSlideshowField(field: keyof Slideshow, value: string): void {
    this.slideshow = { ...this.slideshow, [field]: value };
    if (field === "author") this.authorConfirmed = true;
    this.stageTab = "title";
    this.#pushSlideshow();
  }

  chooseAuthor(name: string): void {
    this.slideshow = { ...this.slideshow, author: name };
    this.authorConfirmed = true;
    this.stageTab = "title";
    this.#pushSlideshow();
  }

  confirmAuthor(): void {
    this.authorConfirmed = true;
    this.#pushSlideshow();
    this.announce("Auteur confirmé.");
  }

  #pushPresentation(): void {
    if (!this.folder) return;
    this.#invalidatePreview();
    api.setPresentation({ ...this.presentation }).catch((e) => this.#fail(e));
  }

  setShowTitles(show: boolean): void {
    this.presentation = { ...this.presentation, show_photo_titles: show };
    this.stageTab = "photo";
    this.#pushPresentation();
  }

  setCorner(corner: PhotoTitleCorner): void {
    this.presentation = { ...this.presentation, photo_title_corner: corner };
    this.stageTab = "photo";
    this.#pushPresentation();
  }

  // Fond de la vidéo (D-39) et page de fin (D-38)

  setBackground(background: Background): void {
    if (this.presentation.background === background) return;
    this.presentation = { ...this.presentation, background };
    this.#pushPresentation();
    this.announce(`Fond de la vidéo : ${backgroundName(background)}.`);
  }

  setEndEnabled(enabled: boolean): void {
    this.presentation = { ...this.presentation, end_page: { ...this.presentation.end_page, enabled } };
    this.stageTab = "end";
    this.#pushPresentation();
    this.announce(enabled ? "Page de fin ajoutée." : "Page de fin retirée.");
  }

  setEndText(text: string): void {
    const before = this.end.shown;
    this.presentation = {
      ...this.presentation,
      end_page: { ...this.presentation.end_page, text: limitEndText(text) },
    };
    this.stageTab = "end";
    this.#pushPresentation();
    if (before !== this.end.shown) {
      this.announce(
        this.end.shown ? "Page de fin affichée." : "Page de fin non affichée : ni texte ni crédit musical.",
      );
    }
  }

  /** Suggestion de texte (« Fin », « Club photo AL »…). */
  chooseEndText(text: string): void {
    this.presentation = { ...this.presentation, end_page: { ...this.presentation.end_page, text } };
    this.stageTab = "end";
    this.#pushPresentation();
    this.announce(`Texte de la page de fin : ${text}.`);
  }

  /** Classe CSS (`tl`…) du titre de photo. */
  get cornerClass(): string {
    return CORNER_CLASS[this.presentation.photo_title_corner];
  }

  // Aperçu (colonne « Votre diaporama »)
  setStageTab(tab: StageTab): void {
    this.stageTab = tab;
  }

  pager(delta: -1 | 1): void {
    this.previewIdx = clampIndex(this.index + delta, this.photoCount);
    this.stageTab = "photo";
  }

  // =========================================================================================
  // Musique

  async pickMusic(): Promise<void> {
    try {
      const m = await api.chooseMusic();
      if (!m) return;
      this.#stopPlay();
      this.playPos = 0;
      this.music = m;
      this.#invalidatePreview();
      this.#measureMusic();
      this.announce(`Musique choisie : ${m.file_name}.`);
      void this.focusId("cardh-3");
    } catch (e) {
      this.#fail(e);
    }
  }

  /**
   * Mesure de prévention du son (D-40) en arrière-plan : n'empêche rien, ne dit rien en cas
   * d'échec, et un résultat arrivé après un changement de musique est ignoré.
   */
  #measureMusic(): void {
    const seq = ++this.#soundSeq;
    const path = this.music?.path;
    this.musicSound = null;
    if (!path) return;
    api
      .measureMusic()
      .then((result) => {
        if (seq === this.#soundSeq && this.music?.path === path && result.path === path) this.musicSound = result;
      })
      .catch(() => {});
  }

  /** « Vérifier le son de vidéos… » : boîte native côté Rust, un verdict par vidéo. */
  async checkVideosSound(): Promise<void> {
    if (this.soundCheckRunning) return;
    this.soundCheckRunning = true;
    this.soundCheckProgress = null;
    this.soundCheckResults = null;
    this.soundCheckError = null;
    try {
      const results = await api.checkVideosSound();
      if (results) {
        this.soundCheckResults = results;
        this.announce(
          results.length === 1 ? "Vérification du son terminée : 1 vidéo." : `Vérification du son terminée : ${results.length} vidéos.`,
        );
      }
    } catch (e) {
      this.soundCheckError = errorMessage(e);
    } finally {
      this.soundCheckRunning = false;
      this.soundCheckProgress = null;
    }
  }

  async cancelSoundCheck(): Promise<void> {
    await api.cancelSoundCheck().catch(() => {});
  }

  setMusicTags(title: string, artist: string): void {
    if (!this.music) return;
    this.music = { ...this.music, title: title || null, artist: artist || null };
    this.#pushMusicTags();
  }

  setMusicConfirmed(confirmed: boolean): void {
    if (!this.music) return;
    this.music = { ...this.music, tags_confirmed: confirmed };
    this.#pushMusicTags();
    this.announce(
      confirmed
        ? "Informations de la musique confirmées."
        : "Informations de la musique non confirmées : pas de crédit musical.",
    );
  }

  #pushMusicTags(): void {
    const m = this.music;
    if (!m) return;
    this.#invalidatePreview();
    api.setMusicTags(m.title ?? "", m.artist ?? "", m.tags_confirmed).catch((e) => this.#fail(e));
  }

  // Écoute : dans Tauri, la copie de la musique (cache, protocole d'asset) est lue par un
  // élément audio, de la partie audible seulement ; dans le navigateur, simulation.
  togglePlay(): void {
    if (this.playing) {
      this.#stopPlay();
      return;
    }
    const m = this.music;
    if (!m) return;
    const url = m.playback_path ? api.mediaUrl(m.playback_path) : null;
    if (url) {
      this.#playAudio(url, m);
      return;
    }
    this.playing = true;
    this.#playTimer = setInterval(() => {
      this.playPos += 0.5;
      if (this.playPos >= m.audible_duration_s) {
        this.playPos = 0;
        this.#stopPlay();
      }
    }, 500);
  }

  #playAudio(url: string, m: MusicInfo): void {
    if (!this.#audio || this.#audioUrl !== url) {
      this.#audio?.pause();
      this.#audio = new Audio(url);
      this.#audioUrl = url;
      this.#audio.addEventListener("error", () => {
        this.#stopPlay();
        this.toast("La musique n'a pas pu être lue.");
      });
    }
    const audio = this.#audio;
    const start = m.audible_start_s ?? 0;
    const end = start + m.audible_duration_s;
    audio.ontimeupdate = () => {
      if (audio.currentTime >= end) {
        this.playPos = 0;
        this.#stopPlay();
      } else {
        this.playPos = Math.max(0, audio.currentTime - start);
      }
    };
    audio.onended = () => {
      this.playPos = 0;
      this.#stopPlay();
    };
    audio.currentTime = start + (this.playPos < m.audible_duration_s ? this.playPos : 0);
    this.playing = true;
    audio.play().catch(() => {
      this.#stopPlay();
      this.toast("La musique n'a pas pu être lue.");
    });
  }

  #stopPlay(): void {
    this.#audio?.pause();
    if (this.#playTimer) clearInterval(this.#playTimer);
    this.#playTimer = null;
    this.playing = false;
  }

  // =========================================================================================
  // Vidéo

  /** Ce qui bloque la création (et l'aperçu) : on va à la carte concernée et on le dit. */
  #redirectIfMissing(): boolean {
    const missing = this.missing.find((m) => m.action);
    if (!missing) return false;
    this.announce(missing.action as string);
    this.setOpen(missing.card, true);
    return true;
  }

  async startPreview(): Promise<void> {
    if (this.preview.state === "running" || this.rendering || this.#creating || this.#redirectIfMissing()) return;
    this.preview = { state: "running", pct: 0, path: null };
    try {
      await api.renderPreview();
    } catch (e) {
      // Si l'événement d'erreur est déjà passé, il a déjà tout dit : un seul message.
      const pending = this.preview.state === "running";
      this.preview = idlePreview();
      if (pending) this.#fail(e);
    }
  }

  async playPreview(): Promise<void> {
    if (this.preview.path) await api.openFile(this.preview.path).catch((e) => this.#fail(e));
  }

  /** « Créer la vidéo… » : tout ce qui manque est dit avant d'ouvrir l'enregistrement. */
  async create(): Promise<void> {
    // `#creating` couvre le temps de la fenêtre d'enregistrement : pas de second clic possible.
    if (this.rendering || this.#creating || this.#redirectIfMissing()) return;
    if (this.preview.state === "running") {
      this.toast("L'aperçu est en préparation : attendez qu'il soit prêt avant de créer la vidéo.");
      return;
    }
    this.#creating = true;
    try {
      const output = await api.chooseVideoOutput(suggestedVideoName(this.slideshow.title));
      if (!output) return;
      this.render = { ...idleRender(), state: "running", name: baseName(output), path: output };
      this.openCard = 5;
      this.announce("Création de la vidéo commencée.");
      void this.focusId("cardh-5");
      await api.createVideo(output);
    } catch (e) {
      // Une seule source d'erreur : si l'événement de progression a déjà conclu, on ne double pas.
      if (this.render.state === "running") {
        this.render = { ...idleRender(), state: "error", message: errorMessage(e) };
        this.#fail(e);
      }
    } finally {
      this.#creating = false;
    }
  }

  async cancelRender(): Promise<void> {
    try {
      await api.cancelRender();
    } catch (e) {
      this.#fail(e);
    }
  }

  async playVideo(): Promise<void> {
    if (this.render.path) await api.openFile(this.render.path).catch((e) => this.#fail(e));
  }

  async revealVideo(): Promise<void> {
    if (this.render.path) await api.revealFile(this.render.path).catch((e) => this.#fail(e));
  }

  #onProgress(e: RenderProgress): void {
    if (e.job === "preview") {
      if (e.state === "running") {
        // Un événement tardif ne ressuscite pas un aperçu terminé ; la progression ne recule pas.
        if (this.preview.state === "running") {
          this.preview = { state: "running", pct: monotonePercent(this.preview.pct, e.percent), path: null };
        }
      }
      else if (e.state === "done") {
        // M-9 : le projet a changé pendant la préparation, cet aperçu ne lui correspond plus.
        if (e.stale) {
          this.preview = idlePreview();
          return;
        }
        this.preview = { state: "ready", pct: 100, path: e.output };
        this.announce("Aperçu prêt.");
      } else {
        const wasRunning = this.preview.state === "running";
        this.preview = idlePreview();
        if (e.state === "error" && wasRunning) this.toast(e.message ?? "L'aperçu a échoué.");
      }
      return;
    }
    const keep = { name: this.render.name, path: this.render.path };
    if (e.state === "running") {
      if (this.render.state !== "running") return;
      const pct = monotonePercent(this.render.pct, e.percent);
      this.render = { ...idleRender(), ...keep, state: "running", pct, eta: e.eta_s };
    } else if (e.state === "done") {
      this.render = {
        ...idleRender(),
        name: e.output ? baseName(e.output) : keep.name,
        path: e.output ?? keep.path,
        state: "done",
        pct: 100,
        size: e.size_bytes,
        duration: e.duration_s,
        sound: e.sound ?? null,
      };
      this.announce("Votre vidéo est prête.");
      if (this.screen === "app") {
        this.openCard = 5;
        void this.focusId("cardh-5");
      }
    } else if (e.state === "cancelled") {
      this.render = { ...idleRender(), state: "cancelled" };
      this.announce("Création annulée. Aucun fichier n'a été laissé.");
    } else {
      const already = this.render.state === "error";
      this.render = { ...idleRender(), state: "error", message: e.message };
      if (!already) this.toast(e.message ?? "La création a échoué.");
    }
  }
}

export const app = new AppState();
