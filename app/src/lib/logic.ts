// Fonctions pures de l'interface (sans DOM ni état) : testées par vitest (`logic.test.ts`).
// Elles reprennent les règles du prototype validé (D-34) et du moteur : filtre « Sans titre »,
// éléments bloquants et avertissements (D-33), minimum de 4 s par photo (D-35, message E4),
// durée de la vidéo (ouverture 10 s + musique audible + clôture), page de fin (D-38) et fond (D-39).

import type {
  Background,
  Anomaly,
  AnomalyCode,
  CreditsSource,
  MusicInfo,
  MusicSound,
  PhotoTitleCorner,
  PhotoView,
  Presentation,
  Slideshow,
  SoundReport,
  UpdateMode,
  UpdateProgress,
  UpdateStatus,
} from "./types";

// ---------------------------------------------------------------------------------------------
// Constantes (miroir de `timeline.rs`)

/** Durée minimale de musique audible par photo, en secondes (D-35, `MIN_SECONDS_PER_PHOTO`). */
export const MIN_SECONDS_PER_PHOTO = 4;
/** Ouverture : blanc 3 s + page titre 5 s + blanc 2 s (`IntroSpec`). */
export const INTRO_SECONDS = 10;
/** Clôture avec page de fin : fond 2 s + page de fin 5 s + fond 2 s (`OutroSpec`). */
export const OUTRO_SECONDS_WITH_PAGE = 9;
/** Clôture sans page de fin : fond de 2 s. */
export const OUTRO_SECONDS_BLANK = 2;

/** Texte proposé pour la page de fin, longueur et nombre de lignes au plus (`project::EndPage`). */
export const END_DEFAULT_TEXT = "Merci de votre attention";
export const END_MAX_CHARS = 120;
export const END_MAX_LINES = 3;
export const END_SUGGESTIONS = ["Merci de votre attention", "Fin", "Club photo AL"] as const;

/** Présentation d'un nouveau projet : fond blanc, page de fin activée (D-38, D-39). */
export const defaultPresentation = (): Presentation => ({
  photo_title_corner: "top_left",
  show_photo_titles: true,
  background: "white",
  end_page: { enabled: true, text: END_DEFAULT_TEXT },
});

/** « blanc » ou « noir », pour les phrases. */
export const backgroundName = (bg: Background): string => (bg === "black" ? "noir" : "blanc");

/** Texte de la page de fin borné comme le moteur : 3 lignes, 120 caractères. */
export function limitEndText(text: string): string {
  return text
    .replace(/\r/g, "")
    .split("\n")
    .slice(0, END_MAX_LINES)
    .join("\n")
    .slice(0, END_MAX_CHARS);
}

// ---------------------------------------------------------------------------------------------
// Texte

export function plural(n: number, one: string, many: string): string {
  return `${n} ${n > 1 ? many : one}`;
}

/** `m:ss` (arrondi à la seconde) ; `7:00`, `12:00`, `1:05:00` au-delà d'une heure. */
export function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.round(Number.isFinite(seconds) ? seconds : 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
}

/** Taille lisible en français (« 186 Mo »). */
export function formatSize(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1).replace(".", ",")} Go`;
  if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} Mo`;
  return `${Math.max(1, Math.round(bytes / 1e3))} ko`;
}

/** Nom de fichier d'un chemin (séparateurs `/` ou `\`). */
export function baseName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

// ---------------------------------------------------------------------------------------------
// Photos : titres, filtre « Sans titre », ordre

export type PhotoFilter = "all" | "untitled" | "suggested";
export type SortKey = "dossier" | "date" | "nom" | "alea" | "perso";

export type PhotoLike = Pick<PhotoView, "file" | "title" | "excluded"> & { title_suggested?: boolean };

export const titleOf = (p: Pick<PhotoView, "title">): string => p.title ?? "";
export const hasTitle = (p: Pick<PhotoView, "title">): boolean => titleOf(p).trim() !== "";

/** Photos du diaporama (non retirées), dans l'ordre. */
export function included<T extends { excluded: boolean }>(photos: readonly T[]): T[] {
  return photos.filter((p) => !p.excluded);
}

export function countUntitled(photos: readonly PhotoLike[]): number {
  return included(photos).filter((p) => !hasTitle(p)).length;
}

/** Instantané du filtre « Sans titre » : les photos sans titre au moment du clic. */
export function untitledSnapshot(photos: readonly PhotoLike[]): Set<string> {
  return new Set(included(photos).filter((p) => !hasTitle(p)).map((p) => p.file));
}

/** Photos retenues dont le titre est suggéré par l'application (D-41), à valider. */
export function countSuggested(photos: readonly PhotoLike[]): number {
  return included(photos).filter((p) => p.title_suggested === true).length;
}

/** Instantané du filtre « Titres suggérés » : les photos à titre suggéré au moment du clic. */
export function suggestedSnapshot(photos: readonly PhotoLike[]): Set<string> {
  return new Set(included(photos).filter((p) => p.title_suggested === true).map((p) => p.file));
}

/** Instantané du filtre actif (« Toutes » : vide). */
export function filterSnapshot(photos: readonly PhotoLike[], filter: PhotoFilter): Set<string> {
  return filter === "untitled" ? untitledSnapshot(photos) : filter === "suggested" ? suggestedSnapshot(photos) : new Set();
}

/** Annonce du résultat de « Suggérer les titres manquants » (accords singulier / pluriel). */
export function suggestionMessage(n: number): string {
  if (n <= 0) {
    return "Aucun titre n'a pu être suggéré : ces photos n'ont ni légende, ni mots-clés, ni lieu dans Lightroom, et leurs noms de fichiers ne disent rien (0001.jpg, IMG_1234…).";
  }
  return `${plural(n, "titre suggéré", "titres suggérés")} à partir des métadonnées de Lightroom ou des noms de fichiers. À vérifier.`;
}

/** Photos de l'instantané qui ont reçu un titre depuis (« titre ajouté »). */
export function countAdded(photos: readonly PhotoLike[], snapshot: ReadonlySet<string>): number {
  return included(photos).filter((p) => snapshot.has(p.file) && hasTitle(p)).length;
}

export interface Tile<T> {
  photo: T;
  /** Numéro réel (1…N) dans le diaporama, conservé dans la vue filtrée. */
  position: number;
}

/** Photos à afficher : « Toutes » ou la vue filtrée (numéros réels conservés). */
export function visibleTiles<T extends PhotoLike>(
  photos: readonly T[],
  filter: PhotoFilter,
  snapshot: ReadonlySet<string>,
): Tile<T>[] {
  return included(photos)
    .map((photo, i) => ({ photo, position: i + 1 }))
    .filter(({ photo }) => filter === "all" || snapshot.has(photo.file));
}

export interface FilterStatus {
  all: number;
  untitled: number;
  /** Photos dont le titre est suggéré, à valider. */
  suggested: number;
  /** « Titres suggérés » est désactivé s'il n'y en a plus (sauf si on y est déjà). */
  suggestedDisabled: boolean;
  /** « Sans titre » est désactivé s'il n'y en a plus (sauf si on y est déjà). */
  untitledDisabled: boolean;
  /** « Actualiser la liste » : visible dans la vue filtrée dès qu'un titre a été ajouté. */
  canRefresh: boolean;
  text: string;
}

export function filterStatus(
  photos: readonly PhotoLike[],
  filter: PhotoFilter,
  snapshot: ReadonlySet<string>,
): FilterStatus {
  const untitled = countUntitled(photos);
  const suggested = countSuggested(photos);
  const inView = filter === "untitled";
  const inSuggested = filter === "suggested";
  const resolvedSuggestions = included(photos).filter((p) => snapshot.has(p.file) && p.title_suggested !== true).length;
  return {
    all: included(photos).length,
    untitled,
    suggested,
    suggestedDisabled: suggested === 0 && !inSuggested,
    untitledDisabled: untitled === 0 && !inView,
    canRefresh: (inView && countAdded(photos, snapshot) > 0) || (inSuggested && resolvedSuggestions > 0),
    text: inView || inSuggested
      ? "Réordonnancement disponible dans « Toutes »."
      : untitled === 0
        ? "Toutes les photos ont un titre"
        : "",
  };
}

/** Déplace `file` avant ou après `target` ; renvoie le nouvel ordre (liste de noms). */
export function moveBefore(order: readonly string[], file: string, target: string, after: boolean): string[] {
  if (file === target || !order.includes(file) || !order.includes(target)) return [...order];
  const rest = order.filter((f) => f !== file);
  const at = rest.indexOf(target) + (after ? 1 : 0);
  rest.splice(at, 0, file);
  return rest;
}

/** Échange `file` avec son voisin (`delta` = -1 ou 1) ; ordre inchangé aux extrémités. */
export function swapNeighbour(order: readonly string[], file: string, delta: -1 | 1): string[] {
  const i = order.indexOf(file);
  const j = i + delta;
  if (i < 0 || j < 0 || j >= order.length) return [...order];
  const next = [...order];
  [next[i], next[j]] = [next[j], next[i]];
  return next;
}

/** Générateur pseudo-aléatoire reproductible (mulberry32). */
export function seededRandom(seed: number): () => number {
  let s = seed | 0;
  return () => {
    s = (s + 0x6d2b79f5) | 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/**
 * Ordre des noms de fichiers pour une clé de tri. `dossier` : photos de la séquence d'abord
 * (par numéro de position d'origine `order`), puis celles hors séquence ; `date` : prise de vue
 * (les sans-date à la fin) ; `nom` : ordre naturel ; `alea` : mélange reproductible.
 */
export function sortedOrder(photos: readonly PhotoView[], key: Exclude<SortKey, "perso">, seed = 1): string[] {
  const list = included(photos);
  const tie = (a: PhotoView, b: PhotoView) => a.file.localeCompare(b.file, "fr", { numeric: true });
  const copy = [...list];
  if (key === "dossier") {
    copy.sort((a, b) => Number(a.out_of_sequence) - Number(b.out_of_sequence) || tie(a, b));
  } else if (key === "date") {
    copy.sort(
      (a, b) =>
        (a.taken_at ?? Number.MAX_SAFE_INTEGER) - (b.taken_at ?? Number.MAX_SAFE_INTEGER) || tie(a, b),
    );
  } else if (key === "nom") {
    copy.sort(tie);
  } else {
    const rnd = seededRandom(seed);
    for (let i = copy.length - 1; i > 0; i--) {
      const j = Math.floor(rnd() * (i + 1));
      [copy[i], copy[j]] = [copy[j], copy[i]];
    }
  }
  return copy.map((p) => p.file);
}

/** Applique un ordre de noms aux photos : les photos retirées gardent leur place relative à la fin. */
export function applyOrder<T extends { file: string; order: number; excluded: boolean }>(
  photos: readonly T[],
  order: readonly string[],
): T[] {
  const byFile = new Map(photos.map((p) => [p.file, p]));
  const head = order.map((f) => byFile.get(f)).filter((p): p is T => p !== undefined);
  const seen = new Set(head.map((p) => p.file));
  const tail = photos.filter((p) => !seen.has(p.file));
  return [...head, ...tail].map((p, i) => ({ ...p, order: i + 1 }));
}

// ---------------------------------------------------------------------------------------------
// Auteurs, page titre

export interface AuthorCount {
  name: string;
  n: number;
}

/** Auteurs trouvés dans les photos retenues, du plus fréquent au moins fréquent (stable). */
export function authorsOf(photos: readonly Pick<PhotoView, "creator" | "excluded">[]): AuthorCount[] {
  const counts = new Map<string, number>();
  for (const p of included(photos)) {
    const name = p.creator?.trim();
    if (name) counts.set(name, (counts.get(name) ?? 0) + 1);
  }
  return [...counts].map(([name, n]) => ({ name, n })).sort((a, b) => b.n - a.n);
}

export interface PresentationDefaults {
  slideshow: Slideshow;
  authorConfirmed: boolean;
}

/**
 * Titre et auteur proposés (§4.6) : le nom du dossier ; l'auteur des photos en mode
 * « Lightroom » (à confirmer s'il y en a plusieurs), rien en mode « Saisir moi-même ».
 * L'auteur par défaut des « Paramètres », s'il est configuré, l'emporte dans les deux modes.
 */
export function presentationDefaults(
  folderName: string,
  photos: readonly Pick<PhotoView, "creator" | "excluded">[],
  mode: CreditsSource,
  subtitle = "",
  defaultAuthor = "",
): PresentationDefaults {
  if (defaultAuthor.trim()) {
    return { slideshow: { title: folderName, author: defaultAuthor.trim(), subtitle }, authorConfirmed: true };
  }
  if (mode === "manual") {
    return { slideshow: { title: folderName, author: "", subtitle }, authorConfirmed: true };
  }
  const authors = authorsOf(photos);
  return {
    slideshow: { title: folderName, author: authors[0]?.name ?? "", subtitle },
    authorConfirmed: authors.length <= 1,
  };
}

// ---------------------------------------------------------------------------------------------
// Musique : durée, message E4

export interface TimelineStats {
  photos: number;
  /** Durée audible de la musique (0 sans musique). */
  audible: number;
  tooShort: boolean;
  /** Nombre de photos qui tiennent à 4 s chacune. */
  fit: number;
  /** Musique minimale (secondes) pour toutes les photos. */
  need: number;
  /** Photos à retirer pour que la musique suffise. */
  remove: number;
  /** Secondes de musique par photo (moyenne). */
  perPhoto: number;
  /** Durée totale de la vidéo, ouverture et clôture comprises (0 sans musique). */
  total: number;
}

type CreditSource = Pick<MusicInfo, "title" | "artist" | "tags_confirmed">;

/**
 * Crédit musical : « Titre — Artiste », ou seulement l'un des deux s'il est seul connu ; chaîne
 * vide si la musique n'est pas confirmée (« Ces informations sont correctes ») ou sans étiquette.
 * Rien n'est inventé.
 */
export function musicCredit(music: CreditSource | null): string {
  if (!music || !music.tags_confirmed) return "";
  const title = music.title?.trim() ?? "";
  const artist = music.artist?.trim() ?? "";
  return title && artist ? `${title} — ${artist}` : title || artist;
}

export const hasMusicCredit = (music: CreditSource | null): boolean => musicCredit(music) !== "";

export interface EndPageInfo {
  /** Case « Ajouter une page de fin » cochée. */
  on: boolean;
  /** Texte du membre (vide si la page est désactivée ou le texte vide). */
  text: string;
  /** Crédit musical (vide si désactivée ou non confirmé). */
  credit: string;
  /** La clôture montre une page : activée et au moins un texte ou un crédit. */
  shown: boolean;
}

/** Ce que montre la page de fin : jamais bloquante, non affichée s'il n'y a rien à montrer. */
export function endPageOf(presentation: Pick<Presentation, "end_page">, music: CreditSource | null): EndPageInfo {
  const on = presentation.end_page.enabled;
  const text = on ? presentation.end_page.text.trim() : "";
  const credit = on ? musicCredit(music) : "";
  return { on, text, credit, shown: on && !!(text || credit) };
}

/** Récapitulatif de la carte Vidéo : « « Merci de votre attention » · crédit musical » ou « aucune ». */
export function endSummary(end: EndPageInfo): string {
  if (!end.shown) return "aucune";
  return [end.text ? `« ${end.text.replace(/\s*\n\s*/g, " / ")} »` : "", end.credit ? "crédit musical" : ""]
    .filter(Boolean)
    .join(" · ");
}

/** Précision de durée : « page titre et page de fin comprises ». */
export const includedPages = (end: Pick<EndPageInfo, "shown">): string =>
  end.shown ? "page titre et page de fin comprises" : "page titre comprise";

/** Durée de la clôture : 9 s avec la page de fin (fond 2 s, page 5 s, fond 2 s), sinon un fond de 2 s. */
export const outroSeconds = (endShown: boolean): number => (endShown ? OUTRO_SECONDS_WITH_PAGE : OUTRO_SECONDS_BLANK);

/** Durée de la vidéo : ouverture (10 s) + musique audible + clôture. */
export function videoDuration(audibleSeconds: number, withEndPage: boolean): number {
  return INTRO_SECONDS + audibleSeconds + outroSeconds(withEndPage);
}

export function timelineStats(
  photoCount: number,
  music: Pick<MusicInfo, "audible_duration_s" | "title" | "artist" | "tags_confirmed"> | null,
  presentation: Pick<Presentation, "end_page"> = defaultPresentation(),
): TimelineStats {
  const audible = music?.audible_duration_s ?? 0;
  const fit = music ? Math.floor(audible / MIN_SECONDS_PER_PHOTO + 1e-9) : 0;
  const need = Math.ceil(MIN_SECONDS_PER_PHOTO * photoCount);
  const tooShort = !!music && photoCount > 0 && audible + 1e-9 < need;
  return {
    photos: photoCount,
    audible,
    tooShort,
    fit,
    need,
    remove: tooShort ? photoCount - fit : 0,
    perPhoto: music && photoCount ? audible / photoCount : 0,
    total: music ? videoDuration(audible, endPageOf(presentation, music).shown) : 0,
  };
}

/** Message E4 : « Musique trop courte pour 180 photos : retirez 75 photos ou … 12:00 ». */
export function musicTooShortMessage(s: Pick<TimelineStats, "photos" | "remove" | "need">): string {
  return `Musique trop courte pour ${s.photos} photos : retirez ${s.remove} photos ou choisissez une musique d'au moins ${formatDuration(s.need)}`;
}

// ---------------------------------------------------------------------------------------------
// Liste de contrôle, éléments bloquants et avertissements (D-33)

export type CheckState = "ok" | "warn" | "missing";
export type CardNumber = 1 | 2 | 3 | 4 | 5;

export interface CheckItem {
  card: CardNumber;
  label: string;
  state: CheckState;
  detail: string;
  /** Avertissement seulement : ne bloque jamais la création de la vidéo. */
  soft?: boolean;
  /** Action principale quand l'élément est bloquant (libellé du bouton). */
  action?: string;
  /** Raccourci : afficher les photos sans titre. */
  shortcut?: "showUntitled" | "showSuggested";
}

export interface ChecksInput {
  folderName: string | null;
  photos: readonly PhotoLike[];
  music: MusicInfo | null;
  /** Anomalies sonores de la musique choisie (prévention, D-40) : avertissement non bloquant. */
  musicSoundWarnings?: readonly Pick<Anomaly, "code">[];
  slideshow: Slideshow;
  authorConfirmed: boolean;
}

export function checks(input: ChecksInput): CheckItem[] {
  const { folderName, music, slideshow } = input;
  const n = included(input.photos).length;
  const s = timelineStats(n, music);
  const hasFolder = folderName !== null;
  const ok = hasFolder && n > 0;
  const untitled = countUntitled(input.photos);
  const suggested = countSuggested(input.photos);
  const soundWarn = (input.musicSoundWarnings?.length ?? 0) > 0;

  let presentation: Pick<CheckItem, "state" | "detail" | "action"> = {
    state: "ok",
    detail: "Titre et auteur renseignés",
  };
  if (!slideshow.title.trim()) {
    presentation = { state: "missing", detail: "Titre à saisir", action: "Saisissez le titre du diaporama" };
  } else if (!slideshow.author.trim()) {
    presentation = { state: "missing", detail: "Auteur à saisir", action: "Saisissez l'auteur du diaporama" };
  } else if (!input.authorConfirmed) {
    presentation = { state: "missing", detail: "Auteur à confirmer", action: "Confirmez l'auteur du diaporama" };
  }

  return [
    {
      card: 1,
      label: "Dossier d'images",
      state: ok ? "ok" : "missing",
      detail: !hasFolder
        ? "À choisir"
        : n === 0
          ? "Dossier vide"
          : `${folderName} · ${plural(n, "photo", "photos")}`,
      action: !hasFolder
        ? "Choisissez un dossier d'images"
        : n === 0
          ? "Choisissez un autre dossier"
          : undefined,
    },
    {
      card: 2,
      label: "Photos",
      state: !ok ? "missing" : untitled || suggested ? "warn" : "ok",
      detail: !ok
        ? "Aucune photo"
        : untitled || suggested
          ? [
              untitled ? plural(untitled, "photo sans titre", "photos sans titre") : "",
              // Avertissement non bloquant (D-41) : un titre suggéré est déjà dans la vidéo.
              suggested ? `${plural(suggested, "titre suggéré", "titres suggérés")} à vérifier` : "",
            ]
              .filter(Boolean)
              .join(" · ")
          : "Toutes ont un titre",
      soft: true,
      shortcut: ok && untitled ? "showUntitled" : ok && suggested ? "showSuggested" : undefined,
    },
    {
      card: 3,
      label: "Musique",
      state: !music || s.tooShort ? "missing" : soundWarn ? "warn" : "ok",
      detail: !music
        ? "À choisir"
        : s.tooShort
          ? "Trop courte"
          : `${music.title || music.file_name} · ${formatDuration(s.audible)}${soundWarn ? " · son à vérifier" : ""}`,
      // Avertissement sonore : ne bloque jamais la création de la vidéo.
      soft: soundWarn && !!music && !s.tooShort ? true : undefined,
      action: !music
        ? "Choisissez une musique"
        : s.tooShort
          ? "Choisissez une musique plus longue"
          : undefined,
    },
    { card: 4, label: "Page titre et page de fin", ...presentation },
  ];
}

/** Éléments bloquants : tout ce qui n'est pas un simple avertissement et qui manque. */
export const blockingItems = (items: readonly CheckItem[]): CheckItem[] =>
  items.filter((c) => !c.soft && c.state === "missing");

/** Avertissements : n'empêchent jamais de créer la vidéo. */
export const warningItems = (items: readonly CheckItem[]): CheckItem[] =>
  items.filter((c) => c.state === "warn");

export type RenderStateName = "idle" | "running" | "done" | "cancelled" | "error";

export type PrimaryAction =
  | { kind: "goto"; label: string; card: CardNumber }
  | { kind: "playVideo"; label: string }
  | { kind: "create"; label: string };

/** Bouton principal : toujours actif ; s'il manque quelque chose, il dit quoi (§7.3). */
export function primaryAction(items: readonly CheckItem[], render: RenderStateName): PrimaryAction {
  if (render === "running") return { kind: "goto", label: "Création en cours…", card: 5 };
  const missing = blockingItems(items).find((c) => c.action);
  if (missing) return { kind: "goto", label: missing.action as string, card: missing.card };
  if (render === "done") return { kind: "playVideo", label: "Lire la vidéo" };
  return { kind: "create", label: "Créer la vidéo…" };
}

// ---------------------------------------------------------------------------------------------
// Aperçu et nom de la vidéo

/** Progression qui ne recule jamais (un événement tardif ou désordonné ne la fait pas reculer). */
export function monotonePercent(previous: number, next: number): number {
  const value = Number.isFinite(next) ? next : previous;
  return Math.min(100, Math.max(previous, value));
}

/** Coin → classe CSS du titre de photo (`tl`, `tr`, `bl`, `br`). */
export const CORNER_CLASS: Record<PhotoTitleCorner, string> = {
  top_left: "tl",
  top_right: "tr",
  bottom_left: "bl",
  bottom_right: "br",
};

export const CORNER_LABEL: Record<PhotoTitleCorner, string> = {
  top_left: "Haut gauche",
  top_right: "Haut droite",
  bottom_left: "Bas gauche",
  bottom_right: "Bas droite",
};

const FORBIDDEN_NAME_CHARS = /[\\/:*?"<>|]/;

/** Nom de vidéo proposé à partir du titre du diaporama (sans caractères interdits). */
export function suggestedVideoName(title: string): string {
  const base = title.replace(/[\\/:*?"<>|]/g, "").trim();
  return base || "Diaporama";
}

/** Message d'erreur sur le nom choisi, ou chaîne vide s'il est valable. */
export function videoNameError(name: string): string {
  const v = name.trim();
  if (!v) return "Donnez un nom à la vidéo.";
  if (FORBIDDEN_NAME_CHARS.test(v)) return 'Le nom ne peut pas contenir ces caractères : \\ / : * ? " < > |';
  return "";
}

/** Position de l'aperçu ramenée dans la liste (0 si aucune photo). */
export function clampIndex(i: number, count: number): number {
  return Math.min(Math.max(i, 0), Math.max(count - 1, 0));
}

/** Temps restant affiché pendant la création (« environ 1:12 »). */
export function formatEta(seconds: number | null): string {
  return seconds === null ? "" : ` · temps restant : environ ${formatDuration(seconds)}`;
}

// ---------------------------------------------------------------------------------------------
// Niveau sonore du club (D-40, contrat commun avec CPAL Video : mêmes libellés et mêmes textes)

/** Ligne neutre de la carte Musique. */
export const MUSIC_SOUND_LINE = "Volume ajusté automatiquement au niveau du club.";

/** Nombre à une décimale, virgule décimale (affichage), sans « −0,0 ». */
export function formatOneDecimal(value: number): string {
  const rounded = Math.round(value * 10) / 10;
  const text = (rounded === 0 ? 0 : rounded).toFixed(1).replace(".", ",");
  return text.replace("-", "−");
}

/**
 * Détails techniques repliés : « Niveau mesuré : −18,1 LUFS · crête : −2,0 dBTP · correction :
 * −6,8 dB ». Niveau et crête : ceux du fichier produit (sinon de la source) ; « non contrôlé »
 * si rien n'a pu être mesuré.
 */
export function soundDetails(report: Pick<SoundReport, "source" | "gain" | "output">): string {
  const parts: string[] = [];
  const measured = report.output ?? report.source;
  if (measured) {
    parts.push(`Niveau mesuré : ${formatOneDecimal(measured.integrated_lufs)} LUFS`);
    parts.push(`crête : ${formatOneDecimal(measured.true_peak_dbtp)} dBTP`);
  } else {
    parts.push("Niveau mesuré : non contrôlé");
  }
  parts.push(report.gain ? `correction : ${formatOneDecimal(report.gain.gain_db)} dB` : "correction : aucune");
  return parts.join(" · ");
}

/** Anomalies de la source montrées en prévention (carte Musique, liste de contrôle). */
const PREVENTION_CODES: readonly AnomalyCode[] = ["clipping", "quieter", "very_low", "long_silence"];

export function preventionAnomalies(sound: Pick<MusicSound, "anomalies"> | null): Anomaly[] {
  return sound ? sound.anomalies.filter((a) => PREVENTION_CODES.includes(a.code)) : [];
}

/** Statut de la ligne « Son » de l'écran de fin : vrai si aucune anomalie. */
export const soundIsOk = (report: Pick<SoundReport, "anomalies">): boolean => report.anomalies.length === 0;

// ---------------------------------------------------------------------------------------------
// Mises à jour

export const UPDATE_MODE_LABELS: Record<Exclude<UpdateMode, "ask">, string> = {
  off: "Désactivées",
  stable: "Stables",
  beta: "Bêtas",
};

/** Vérification automatique ~15 s après le démarrage, seulement si l'usager a choisi stable/bêta. */
export const UPDATE_CHECK_DELAY_MS = 15_000;

/** Application restée ouverte : nouvelle vérification automatique toutes les 24 h (+ 1 min). */
export const UPDATE_RECHECK_MS = 24 * 3600 * 1000 + 60_000;

/** Vrai si l'usager a accepté les vérifications et que le système les permet (jamais en « ask »/« off »). */
export function updatesEnabled(status: Pick<UpdateStatus, "supported" | "mode"> | null): boolean {
  return !!status && status.supported && (status.mode === "stable" || status.mode === "beta");
}

/** La question du premier lancement : mode « ask » sur un système pris en charge. */
export function shouldAskUpdateMode(status: Pick<UpdateStatus, "supported" | "mode"> | null): boolean {
  return !!status && status.supported && status.mode === "ask";
}

/** Notes de version en texte brut : retours à la ligne normalisés, bornées (jamais de HTML interprété). */
export function plainNotes(notes: string, max = 3000): string {
  const text = notes.replace(/\r\n?/g, "\n").replace(/\n{3,}/g, "\n\n").trim();
  return text.length > max ? `${text.slice(0, max).trimEnd()}…` : text;
}

/** Pourcentage de téléchargement 0–100, ou `null` si la taille est inconnue. */
export function updatePercent(p: Pick<UpdateProgress, "downloaded" | "total"> | null): number | null {
  if (!p || p.total === null || p.total <= 0) return null;
  return Math.min(100, Math.max(0, Math.round((p.downloaded / p.total) * 100)));
}

/** « Dernière vérification : aujourd'hui à 14 h 05 » ; « jamais » sans horodatage. */
export function lastCheckLabel(seconds: number | null, now: Date = new Date()): string {
  if (seconds === null) return "jamais";
  const d = new Date(seconds * 1000);
  const hm = `${d.getHours()} h ${String(d.getMinutes()).padStart(2, "0")}`;
  const sameDay = d.toDateString() === now.toDateString();
  return sameDay ? `aujourd'hui à ${hm}` : `le ${d.toLocaleDateString("fr-CA", { day: "numeric", month: "long", year: "numeric" })} à ${hm}`;
}
