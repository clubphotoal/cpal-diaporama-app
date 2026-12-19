// Backend fictif du mode démonstration (`npm run dev` dans un navigateur) : mêmes données que le
// prototype validé (D-34). Rien n'est lu ni écrit : tout reste en mémoire. Il imite les règles
// du moteur utiles à l'interface (mode « Saisir moi-même » : titres de Lightroom mis de côté,
// titres modifiés conservés ; « Relire le dossier » : nouvelles photos à la fin).

import type { Api } from "./api";
import { endPageSvg, photoSvg, svgDataUrl, titlePageSvg } from "./fakeArt";
import { mockUi } from "./mockUi.svelte";
import { applyOrder, defaultPresentation, endPageOf, included, limitEndText, videoDuration } from "./logic";
import type {
  AppInfo,
  CreditsSource,
  MusicInfo,
  MusicSound,
  PhotoView,
  Presentation,
  PresetStatus,
  ProjectView,
  RecentProject,
  RenderJob,
  RenderProgress,
  Slideshow,
  SoundCheckProgress,
  SoundReport,
  SuggestResult,
  UpdateInfo,
  UpdateMode,
  UpdateProgress,
  UpdateStatus,
  VideoSoundCheck,
  Anomaly,
  SourceLoudness,
} from "./types";

const PRESET_VERSION = "1.0";
const PRESET_NEWER = "1.1";
const SEP = "/";
const IMAGES_DIR = "/Users/helene/Images/CPAL Diaporama";
const VIDEOS_DIR = "/Users/helene/Films";

const TITRES = [
  "Brume sur le lac", "Érable en feu", "Sentier du matin", "", "Pont couvert", "Reflets d'octobre",
  "La grange rouge", "Vol d'outardes", "Chemin de campagne", "Feuilles mortes", "Lever de soleil", "",
  "Champ de citrouilles", "Rivière au crépuscule", "Petite chute", "Cabane au bord de l'eau", "Forêt dorée",
  "Ciel d'orage", "Barque amarrée", "", "Colline en automne", "Clocher du village", "Marché public",
  "Sous-bois", "Pommes de l'automne", "Heure bleue", "Ruisseau", "", "Vieux moulin", "Les dernières feuilles",
  "Allée de bouleaux", "Étang gelé au matin", "Rang de vignes", "Lumière d'après-midi", "Écorce et mousse",
  "Chemin de halage", "", "Abri sous la pluie", "Verger", "Au bout du quai", "Le grand érable", "Retour à la maison",
];
const AUTEUR = "Hélène Tremblay";
const AUTRES_AUTEURS: Record<number, string> = { 4: "Marc Gagnon", 15: "Marc Gagnon", 26: "Marc Gagnon", 33: "Louise Roy" };

interface MockFolder {
  id: string;
  name: string;
  n: number;
  ignored: number;
  hors: number;
  note: string;
  /** Absent de la fenêtre de choix (ouvert par les projets récents). */
  hidden?: boolean;
  /** Plusieurs auteurs dans les photos. */
  manyAuthors?: boolean;
}
export const MOCK_FOLDERS: MockFolder[] = [
  { id: "automne", name: "Sortie d'automne", n: 42, ignored: 0, hors: 0, note: "42 photos JPEG" },
  { id: "auteurs", name: "Sortie du club (plusieurs auteurs)", n: 42, ignored: 0, hors: 0, note: "42 photos JPEG, 3 auteurs", manyAuthors: true },
  { id: "concours", name: "Concours hiver 2026", n: 36, ignored: 3, hors: 2, note: "36 photos JPEG, 3 autres fichiers, 2 hors séquence" },
  { id: "vide", name: "Dossier vide", n: 0, ignored: 0, hors: 0, note: "Aucun fichier" },
  { id: "grand", name: "Voyage en Gaspésie", n: 180, ignored: 0, hors: 0, note: "180 photos JPEG", hidden: true },
];

export interface MockMusic {
  id: string;
  file: string;
  title: string;
  artist: string;
  dur: number;
  note: string;
  hidden?: boolean;
}
export const MOCK_MUSICS: MockMusic[] = [
  { id: "debussy", file: "Clair de lune - Debussy.mp3", title: "Clair de lune", artist: "Claude Debussy", dur: 312, note: "5:12" },
  { id: "satie", file: "Gymnopédie n° 1.flac", title: "Gymnopédie n° 1", artist: "Erik Satie", dur: 188, note: "3:08" },
  { id: "notag", file: "enregistrement-salon.wav", title: "", artist: "", dur: 260, note: "4:20 (sans étiquettes)" },
  { id: "court", file: "Prélude court.mp3", title: "Prélude", artist: "Frédéric Chopin", dur: 90, note: "1:30" },
  { id: "long7", file: "Nocturne - Chopin.m4a", title: "Nocturne en mi bémol", artist: "Frédéric Chopin", dur: 420, note: "7:00", hidden: true },
];

let RECENTS: RecentProject[] = [
  { source_folder: `${IMAGES_DIR}/Sortie d'automne`, name: "Sortie d'automne", photo_count: 42, modified_at: "2026-11-12T15:20:00Z" },
  { source_folder: `${IMAGES_DIR}/Concours hiver 2026`, name: "Concours hiver 2026", photo_count: 36, modified_at: "2026-11-03T10:05:00Z" },
  { source_folder: `${IMAGES_DIR}/Voyage en Gaspésie`, name: "Voyage en Gaspésie", photo_count: 180, modified_at: "2026-09-21T18:40:00Z" },
];

/**
 * Titres que le moteur proposerait d'après les mots-clés et lieux de Lightroom (D-41) pour
 * quelques-unes des photos sans titre (rang dans `TITRES`), ou du nom de fichier ; les autres n'ont aucune métadonnée.
 */
const SUGGESTIONS: Record<number, string> = {
  3: "Érable, automne — Saguenay",
  19: "Barque, lac Saint-Jean",
  // Photo exportée hors du paramètre du club, nommée « Sentier-forestier.jpg » : titre tiré du
  // nom de fichier (dernier recours).
  27: "Sentier forestier",
};

interface MockPhoto extends PhotoView {
  lr_title: string;
  lr_creator: string;
  /** Titre que « Suggérer les titres manquants » proposerait, s'il y en a un. */
  lr_suggestion: string | null;
  seed: number;
  pal: number;
}

function makePhotos(count: number, manyAuthors: boolean): MockPhoto[] {
  const out: MockPhoto[] = [];
  for (let i = 0; i < count; i++) {
    const portrait = i % 7 === 2 || i % 11 === 5;
    const square = i % 13 === 7;
    const fourThree = i % 5 === 1;
    const [w, h] = portrait ? [200, 300] : square ? [250, 250] : fourThree ? [300, 225] : [300, 200];
    out.push({
      file: `${String(i + 1).padStart(4, "0")}.jpg`,
      order: i + 1,
      title: TITRES[i % TITRES.length],
      creator: manyAuthors ? (AUTRES_AUTEURS[i] ?? AUTEUR) : AUTEUR,
      title_edited: false,
      title_suggested: false,
      excluded: false,
      is_new: false,
      non_srgb: false,
      out_of_sequence: false,
      width: w,
      height: h,
      taken_at: 1760000000 + ((i * 7919) % count) * 3600,
      lr_title: TITRES[i % TITRES.length],
      lr_suggestion: SUGGESTIONS[i] ?? null,
      lr_creator: manyAuthors ? (AUTRES_AUTEURS[i] ?? AUTEUR) : AUTEUR,
      seed: 1000 + i * 17,
      pal: (i * 5 + (i >> 2)) % 6,
    });
  }
  return out;
}

function makeOutOfSequence(count: number): MockPhoto[] {
  return Array.from({ length: count }, (_, i) => ({
    file: ["IMG_2043.jpg", "ancien-export.jpg"][i % 2],
    order: 9000 + i,
    title: i ? "" : "Chalet en hiver",
    creator: AUTEUR,
    title_edited: false,
    title_suggested: false,
    excluded: false,
    is_new: false,
    non_srgb: i === 1,
    out_of_sequence: true,
    width: 300,
    height: 200,
    taken_at: 1750000000 + i * 5000,
    lr_title: i ? "" : "Chalet en hiver",
    lr_suggestion: i ? "Ancien export" : null,
    lr_creator: AUTEUR,
    seed: 77 + i * 31,
    pal: 5 - i,
  }));
}

function waveform(): number[] {
  return Array.from({ length: 120 }, (_, i) =>
    Math.min(1, 0.25 + 0.75 * Math.abs(Math.sin(i * 0.21) * 0.6 + Math.sin(i * 0.071 + 1) * 0.4) * (0.5 + 0.5 * Math.sin(i * 0.033))),
  );
}

// ---------------------------------------------------------------------------------------------
// État en mémoire

interface MockState {
  folder: MockFolder | null;
  path: string;
  photos: MockPhoto[];
  credits: CreditsSource;
  slideshow: Slideshow;
  authorConfirmed: boolean;
  music: MusicInfo | null;
  presentation: Presentation;
  rereads: number;
}

const st: MockState = {
  folder: null,
  path: "",
  photos: [],
  credits: "lightroom",
  slideshow: { title: "", author: "", subtitle: "" },
  authorConfirmed: true,
  music: null,
  presentation: defaultPresentation(),
  rereads: 0,
};

const requested = typeof location !== "undefined" ? new URLSearchParams(location.search).get("preset") : null;
let preset: PresetStatus = {
  state: requested === "installed" ? "installed" : requested === "update" ? "update" : "absent",
  installed_version: requested === "installed" ? PRESET_VERSION : requested === "update" ? PRESET_VERSION : null,
  available_version: requested === "update" ? PRESET_NEWER : PRESET_VERSION,
};

const delay = <T>(value: T, ms = 60): Promise<T> => new Promise((r) => setTimeout(() => r(value), ms));

/** Titre montré pour une photo : celui du membre ou suggéré, sinon celui de Lightroom. */
function shownTitle(p: MockPhoto): string | null {
  return p.title_edited || p.title_suggested ? p.title : st.credits === "manual" ? null : p.lr_title;
}

function view(): ProjectView {
  const manual = st.credits === "manual";
  const photos: PhotoView[] = st.photos.map((p) => ({
    file: p.file,
    order: p.order,
    title: shownTitle(p),
    creator: manual ? null : p.lr_creator,
    title_edited: p.title_edited,
    title_suggested: p.title_suggested,
    excluded: p.excluded,
    is_new: p.is_new,
    non_srgb: p.non_srgb,
    out_of_sequence: p.out_of_sequence,
    width: p.width,
    height: p.height,
    taken_at: p.taken_at,
  }));
  return {
    source_folder: st.path,
    folder_name: st.folder?.name ?? "",
    ignored_files: st.folder?.ignored ?? 0,
    read_at: new Date().toISOString(),
    credits_source: st.credits,
    slideshow: { ...st.slideshow },
    author_confirmed: st.authorConfirmed,
    photos,
    music: st.music ? { ...st.music } : null,
    presentation: { ...st.presentation, end_page: { ...st.presentation.end_page } },
  };
}

function findFolder(path: string): MockFolder {
  const name = path.split(/[\\/]/).filter(Boolean).pop() ?? "";
  return MOCK_FOLDERS.find((f) => f.name === name) ?? MOCK_FOLDERS[0];
}

function buildMusic(m: MockMusic): MusicInfo {
  return {
    path: `/Users/helene/Musique/${m.file}`,
    file_name: m.file,
    duration_s: m.dur + 1.5,
    audible_duration_s: m.dur,
    waveform: waveform(),
    title: m.title || null,
    artist: m.artist || null,
    tags_confirmed: false,
  };
}

// ---------------------------------------------------------------------------------------------
// Niveau sonore du club (D-40) : mesures fictives plausibles, selon la musique choisie

const TARGET_LUFS = -18;
const CEILING_DBTP = -1.5;
const LABEL_CLIPPING =
  "La musique d'origine est saturée par endroits (son qui grésille). Choisissez une autre version du morceau si vous en avez une.";
const LABEL_VERY_LOW = "Enregistrement très faible : le volume a été fortement remonté.";
const labelQuieter = (db: number) =>
  `Morceau très dynamique : la vidéo sera un peu moins forte que les autres (environ ${Math.round(db)} dB).`;
const labelSilence = (s: number) => `La musique contient un long silence (environ ${Math.round(s)} s).`;

/** Mesure fictive de la source : le Nocturne est saturé, l'enregistrement du salon est faible et
 * troué d'un silence, la Gymnopédie est très dynamique ; les autres sont ordinaires. */
function fakeSource(file: string, duration: number): SourceLoudness {
  const base = { clip_runs: 0, longest_silence_s: 0, duration_s: duration };
  if (/Nocturne/.test(file)) return { ...base, integrated_lufs: -9.4, true_peak_dbtp: 0.2, clip_runs: 74 };
  if (/salon/.test(file)) return { ...base, integrated_lufs: -33.1, true_peak_dbtp: -18.2, longest_silence_s: 5.4 };
  if (/Gymnop/.test(file)) return { ...base, integrated_lufs: -25.4, true_peak_dbtp: -0.8 };
  return { ...base, integrated_lufs: -14.3, true_peak_dbtp: -2.1 };
}

function fakeGain(src: SourceLoudness) {
  const target = TARGET_LUFS - src.integrated_lufs;
  const peak = CEILING_DBTP - src.true_peak_dbtp;
  const gain = Math.round(Math.min(target, peak) * 100) / 100;
  return { gain_db: gain, target_gain_db: target, capped: peak < target - 0.05 };
}

function sourceAnomalies(src: SourceLoudness): Anomaly[] {
  const out: Anomaly[] = [];
  const g = fakeGain(src);
  if (src.clip_runs >= 50) out.push({ code: "clipping", message: LABEL_CLIPPING });
  if (g.capped && g.target_gain_db - g.gain_db > 1) {
    out.push({ code: "quieter", message: labelQuieter(g.target_gain_db - g.gain_db) });
  }
  if (g.gain_db > 12) out.push({ code: "very_low", message: LABEL_VERY_LOW });
  if (src.longest_silence_s > 3) out.push({ code: "long_silence", message: labelSilence(src.longest_silence_s) });
  return out;
}

function fakeSoundReport(music: MusicInfo): SoundReport {
  const source = fakeSource(music.file_name, music.audible_duration_s);
  const gain = fakeGain(source);
  const anomalies = sourceAnomalies(source);
  const output = { integrated_lufs: source.integrated_lufs + gain.gain_db, true_peak_dbtp: source.true_peak_dbtp + gain.gain_db };
  return {
    source,
    gain,
    output,
    anomalies,
    tag: `cpal-loudness=v1;target=-18.0;src_i=${source.integrated_lufs.toFixed(1)};src_tp=${source.true_peak_dbtp.toFixed(1)};gain=${gain.gain_db.toFixed(1)};capped=${gain.capped ? 1 : 0};clip=${source.clip_runs >= 50 ? 1 : 0}`,
    status: anomalies.length ? "Son : à vérifier" : "Son : niveau du club ✓",
  };
}

const MOCK_VIDEOS: VideoSoundCheck[] = [
  { name: "Sortie d'automne.mp4", verdict: "Conforme au niveau du club.", anomalies: [] },
  {
    name: "Concours hiver 2026.mp4",
    verdict: labelQuieter(7),
    anomalies: [{ code: "quieter", message: labelQuieter(7) }],
  },
  {
    name: "Voyage 2019.mp4",
    verdict: "Produite avant le contrôle du son ; niveau conforme à celui du club.",
    anomalies: [],
  },
];

const soundListeners = new Set<(e: SoundCheckProgress) => void>();
let soundCancelled = false;

// ---------------------------------------------------------------------------------------------
// Rendu fictif

const listeners = new Set<(e: RenderProgress) => void>();

// --- Mises à jour fictives : mode « ask » au départ, aucune requête ; en mode « beta », une
// pré-version 9.9.9-beta.1 est « trouvée » ; en mode « stable », rien de plus récent.
const MOCK_UPDATE: UpdateInfo = {
  version: "9.9.9-beta.1",
  prerelease: true,
  notes: "Version d'essai.\n- Nouvelle présentation des mises à jour.\n- Correctifs divers.\n\nCes notes sont du texte brut : <b>aucune balise</b> n'est interprétée.",
  date: "2027-01-15T12:00:00Z",
};
const upd: { mode: UpdateMode; lastCheck: number | null; skipped: string | null; found: UpdateInfo | null; installed: boolean; timer: ReturnType<typeof setInterval> | null } = {
  mode: "ask",
  lastCheck: null,
  skipped: null,
  found: null,
  installed: false,
  timer: null,
};
let defaultAuthor = "";
const updateListeners = new Set<(e: UpdateProgress) => void>();
const updateStatusNow = (): UpdateStatus => ({
  supported: true,
  mode: upd.mode,
  current_version: "1.0.0",
  last_check: upd.lastCheck,
  available: upd.found ? { ...upd.found } : null,
  restart_required: upd.installed,
});
const emitUpdate = (e: UpdateProgress): void => updateListeners.forEach((l) => l(e));
const emit = (e: RenderProgress) => listeners.forEach((l) => l(e));
let timer: ReturnType<typeof setInterval> | null = null;
let job: { kind: RenderJob; percent: number; output: string | null } | null = null;

function stopTimer(): void {
  if (timer) clearInterval(timer);
  timer = null;
  job = null;
}

function startJob(kind: RenderJob, output: string | null): void {
  if (job) throw new Error("Une création est déjà en cours.");
  job = { kind, percent: 0, output };
  const step = kind === "preview" ? 8 : 2;
  const duration = videoDuration(st.music?.audible_duration_s ?? 0, endPageOf(st.presentation, st.music).shown);
  timer = setInterval(() => {
    if (!job) return;
    job.percent = Math.min(100, job.percent + step);
    const base = { job: job.kind, size_bytes: null, duration_s: null, message: null } as const;
    if (job.percent >= 100) {
      const out = job.output ?? `${VIDEOS_DIR}/apercu-540p.mp4`;
      const done = job.kind;
      stopTimer();
      const sound = st.music ? fakeSoundReport(st.music) : null;
      emit({ ...base, job: done, state: "done", percent: 100, eta_s: 0, output: out, size_bytes: done === "video" ? 186_000_000 : 18_000_000, duration_s: duration, sound });
    } else {
      emit({ ...base, state: "running", percent: job.percent, eta_s: ((100 - job.percent) / step) * 0.3, output: null });
    }
  }, 300);
}

// ---------------------------------------------------------------------------------------------

function photoOf(file: string): MockPhoto {
  const p = st.photos.find((x) => x.file === file);
  if (!p) throw new Error(`Photo introuvable : ${file}`);
  return p;
}

export const mockApi: Api = {
  async appInfo(): Promise<AppInfo> {
    const p = typeof navigator !== "undefined" ? navigator.platform : "";
    return delay({
      version: "1.2.0-beta.1 (démonstration)",
      preset_version: preset.installed_version ?? "non installé",
      os: /mac/i.test(p) ? "macos" : /win/i.test(p) ? "windows" : "linux",
      translocated: typeof location !== "undefined" && new URLSearchParams(location.search).has("translocated"),
      videos_dir: VIDEOS_DIR,
      default_author: defaultAuthor,
    });
  },
  async setDefaultAuthor(author) {
    defaultAuthor = author.trim();
    return delay(defaultAuthor);
  },
  async clearCache() {
    await delay(undefined);
  },
  async openLogs() {
    mockUi.notify("Les journaux s'ouvriraient dans le gestionnaire de fichiers.");
  },
  async openReleases() {
    mockUi.notify("Dans l'application, la page des versions s'ouvrirait dans votre navigateur.");
  },
  async openLink(link) {
    mockUi.notify(
      link === "contact"
        ? "Dans l'application, un courriel à information@clubphotoal.com s'ouvrirait dans votre messagerie."
        : link === "club"
          ? "Dans l'application, le site du club s'ouvrirait dans votre navigateur."
          : "Dans l'application, la page du code source s'ouvrirait dans votre navigateur.",
    );
  },

  presetStatus: () => delay({ ...preset }),
  async installPreset() {
    preset = { state: "installed", installed_version: preset.available_version, available_version: preset.available_version };
    return delay({ ...preset }, 300);
  },
  async savePresetFile() {
    mockUi.notify("Fichier enregistré dans Documents.");
    return "/Users/helene/Documents/CPAL Diaporama.lrtemplate";
  },

  async newProject() {
    st.folder = null;
    st.path = "";
    st.photos = [];
    st.credits = "lightroom";
    st.slideshow = { title: "", author: "", subtitle: "" };
    st.authorConfirmed = true;
    st.music = null;
    st.presentation = defaultPresentation();
  },
  recentProjects: () => delay(RECENTS.map((r) => ({ ...r }))),
  async forgetProject(sourceFolder) {
    if (st.path === sourceFolder) {
      throw new Error("Ce projet est ouvert : revenez à l'accueil avant de le retirer de la liste.");
    }
    RECENTS = RECENTS.filter((r) => r.source_folder !== sourceFolder);
  },
  async chooseSourceFolder() {
    const id = await mockUi.ask<string>((resolve) => ({ kind: "folder", resolve }));
    const folder = MOCK_FOLDERS.find((f) => f.id === id);
    return folder ? `${IMAGES_DIR}${SEP}${folder.name}` : null;
  },
  async onFolderDropRefused() {
    return () => {};
  },
  async onFolderDropped(callback) {
    // Mode démonstration : n'importe quel dépôt charge « Sortie d'automne ».
    if (typeof window === "undefined") return () => {};
    const over = (e: DragEvent) => e.preventDefault();
    const drop = (e: DragEvent) => {
      e.preventDefault();
      if (e.dataTransfer?.types.includes("Files")) callback(`${IMAGES_DIR}${SEP}${MOCK_FOLDERS[0].name}`);
    };
    window.addEventListener("dragover", over);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("dragover", over);
      window.removeEventListener("drop", drop);
    };
  },
  async openProject(folder) {
    const f = findFolder(folder);
    st.folder = f;
    st.path = `${IMAGES_DIR}${SEP}${f.name}`;
    st.photos = makePhotos(f.n, !!f.manyAuthors).concat(makeOutOfSequence(f.hors));
    st.photos.forEach((p, i) => (p.order = i + 1));
    st.credits = "lightroom";
    // Nouveau projet : fond blanc, page de fin activée (D-38, D-39).
    const { background, end_page } = defaultPresentation();
    st.presentation = { ...st.presentation, background, end_page };
    st.slideshow = { title: "", author: "", subtitle: "" };
    st.authorConfirmed = true;
    if (f.id === "grand") st.music = buildMusic(MOCK_MUSICS.find((m) => m.id === "long7") as MockMusic);
    st.rereads = 0;
    // Comme le moteur : le projet est inscrit aux récents dès son ouverture, en tête de liste.
    RECENTS = [
      { source_folder: st.path, name: f.name, photo_count: f.n, modified_at: new Date().toISOString() },
      ...RECENTS.filter((r) => r.source_folder !== st.path),
    ].slice(0, 8);
    return delay(view(), 150);
  },
  async rereadFolder() {
    let added = 0;
    if (st.rereads === 0) {
      st.rereads = 1;
      added = 1;
      st.photos.push({
        file: "0043.jpg", order: st.photos.length + 1, title: "Nouvelle photo d'automne", creator: AUTEUR,
        title_edited: false, title_suggested: false, excluded: false, is_new: true, non_srgb: false, out_of_sequence: false,
        width: 300, height: 200, taken_at: 1760100000, lr_title: "Nouvelle photo d'automne", lr_suggestion: null, lr_creator: AUTEUR, seed: 4242, pal: 2,
      });
    }
    return delay({ project: view(), added, removed: 0 });
  },

  async thumbnail(file, size) {
    const p = photoOf(file);
    const k = size / Math.max(p.width, p.height);
    return svgDataUrl(photoSvg(p.seed, p.pal, Math.round(p.width * Math.max(k, 0.5)), Math.round(p.height * Math.max(k, 0.5))));
  },
  async setPhotoTitle(file, title) {
    const p = photoOf(file);
    p.title = title;
    p.title_edited = true;
    p.title_suggested = false;
  },
  async suggestMissingTitles(): Promise<SuggestResult> {
    const untitled = (p: MockPhoto) => !(shownTitle(p) ?? "").trim();
    let suggested = 0;
    for (const p of included(st.photos).filter(untitled)) {
      if (p.lr_suggestion) {
        p.title = p.lr_suggestion;
        p.title_suggested = true;
        p.title_edited = false;
        suggested++;
      }
    }
    const still = included(st.photos).filter(untitled).length;
    return delay({ suggested, still_untitled: still, project: view() }, 250);
  },
  async acceptSuggestedTitles(files) {
    for (const file of files) {
      const p = photoOf(file);
      if (p.title_suggested) {
        p.title_suggested = false;
        p.title_edited = true;
      }
    }
  },
  async reorder(files) {
    st.photos = applyOrder(st.photos, files);
  },
  async exclude(file, excluded) {
    photoOf(file).excluded = excluded;
  },
  async setCreditsSource(mode) {
    st.credits = mode;
    return delay(view());
  },

  async setSlideshow(slideshow, authorConfirmed) {
    st.slideshow = { ...slideshow };
    st.authorConfirmed = authorConfirmed;
  },
  async setPresentation(presentation) {
    st.presentation = {
      ...presentation,
      end_page: { ...presentation.end_page, text: limitEndText(presentation.end_page.text) },
    };
  },
  async previewTitlePage() {
    const black = st.presentation.background === "black";
    return svgDataUrl(titlePageSvg(st.slideshow.title, st.slideshow.author, st.slideshow.subtitle, black));
  },
  async previewEndPage() {
    const end = endPageOf(st.presentation, st.music);
    if (!end.shown) return null;
    return svgDataUrl(endPageSvg(end.text, end.credit, st.presentation.background === "black"));
  },
  async previewPhoto(index) {
    const p = included(st.photos)[index];
    if (!p) throw new Error("Aucune photo à afficher.");
    return svgDataUrl(photoSvg(p.seed, p.pal, 1920, 1080));
  },

  async chooseMusic() {
    const id = await mockUi.ask<string>((resolve) => ({ kind: "music", resolve }));
    const m = MOCK_MUSICS.find((x) => x.id === id);
    if (!m) return null;
    st.music = buildMusic(m);
    return delay({ ...st.music }, 200);
  },
  musicInfo: () => delay(st.music ? { ...st.music } : null),
  async setMusicTags(title, artist, confirmed) {
    if (!st.music) return;
    st.music = { ...st.music, title: title || null, artist: artist || null, tags_confirmed: confirmed };
  },

  async measureMusic(): Promise<MusicSound> {
    const m = st.music;
    if (!m) throw new Error("Choisissez d'abord une musique.");
    const source = fakeSource(m.file_name, m.audible_duration_s);
    return delay({ path: m.path, source, gain: fakeGain(source), anomalies: sourceAnomalies(source) }, 400);
  },

  async renderPreview() {
    startJob("preview", null);
  },
  async chooseVideoOutput(suggestedName) {
    const name = await mockUi.ask<string>((resolve) => ({ kind: "save", suggestedName, resolve }));
    return name ? `${VIDEOS_DIR}${SEP}${name}.mp4` : null;
  },
  async createVideo(output) {
    startJob("video", output);
  },
  async cancelRender() {
    if (!job) return;
    const kind = job.kind;
    stopTimer();
    emit({ job: kind, state: "cancelled", percent: 0, eta_s: null, output: null, size_bytes: null, duration_s: null, message: null });
  },
  async checkVideosSound() {
    // Pas de boîte native dans le navigateur : trois vidéos fictives.
    soundCancelled = false;
    const total = MOCK_VIDEOS.length;
    const out: VideoSoundCheck[] = [];
    for (let done = 0; done < total; done++) {
      soundListeners.forEach((l) => l({ done, total }));
      await delay(null, 500);
      if (soundCancelled) return null;
      out.push(MOCK_VIDEOS[done]);
    }
    soundListeners.forEach((l) => l({ done: total, total }));
    return out;
  },
  async cancelSoundCheck() {
    soundCancelled = true;
  },
  async onSoundProgress(callback) {
    soundListeners.add(callback);
    return () => soundListeners.delete(callback);
  },
  async updateStatus() {
    return delay(updateStatusNow());
  },
  async setUpdateMode(mode) {
    upd.mode = mode;
    if (mode === "off" || mode === "ask") upd.found = null;
    return delay(updateStatusNow());
  },
  async checkUpdate(manual) {
    // Même règle que le backend : en mode « ask » ou « off », seulement à la demande (`manual`),
    // sur le canal de la version installée (1.0.0 : stable).
    const active = upd.mode === "stable" || upd.mode === "beta";
    if (upd.installed || (!active && !manual)) return delay(updateStatusNow());
    upd.lastCheck = Math.floor(Date.now() / 1000);
    await delay(undefined, 600);
    const hit = upd.mode === "beta" ? MOCK_UPDATE : null;
    upd.found = hit && (manual || hit.version !== upd.skipped) ? { ...hit } : null;
    return updateStatusNow();
  },
  async skipUpdate(version) {
    upd.skipped = version;
    if (upd.found?.version === version) upd.found = null;
    return delay(updateStatusNow());
  },
  async installUpdate() {
    if (upd.installed || !upd.found) throw new Error("Aucune mise à jour à installer.");
    if (job) throw new Error("Une vidéo est en cours de création : attendez la fin avant de mettre à jour.");
    const total = 24_000_000;
    let downloaded = 0;
    emitUpdate({ phase: "download", downloaded, total });
    await new Promise<void>((resolve) => {
      upd.timer = setInterval(() => {
        downloaded = Math.min(total, downloaded + 4_000_000);
        emitUpdate({ phase: "download", downloaded, total });
        if (downloaded >= total) {
          if (upd.timer) clearInterval(upd.timer);
          upd.timer = null;
          resolve();
        }
      }, 300);
    });
    emitUpdate({ phase: "install", downloaded: total, total });
    await delay(undefined, 400);
    upd.installed = true;
    emitUpdate({ phase: "done", downloaded: total, total });
  },
  async restartApp() {
    mockUi.notify("Dans l'application, CPAL Diaporama redémarrerait maintenant.");
  },
  async onUpdateProgress(callback) {
    updateListeners.add(callback);
    return () => updateListeners.delete(callback);
  },
  mediaUrl: () => null,
  async onProgress(callback) {
    listeners.add(callback);
    return () => listeners.delete(callback);
  },
  async openFile(path) {
    const isPreview = /apercu/.test(path);
    mockUi.showPlayer(
      isPreview ? "Aperçu 540p" : (path.split(/[\\/]/).pop() ?? "Votre vidéo"),
      isPreview
        ? "Aperçu simulé : la vraie vidéo aura le son, les fondus et la même mise en page."
        : "Lecture simulée de la vidéo terminée.",
    );
  },
  async revealFile() {
    mockUi.notify("Le dossier de la vidéo s'ouvrirait dans le gestionnaire de fichiers.");
  },
};
