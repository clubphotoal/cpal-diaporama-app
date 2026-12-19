/* CPAL Diaporama : prototype de l'interface (maquette statique, aucune lecture de fichier réelle).
   Tout est simulé : dossiers, photos, musique, création de la vidéo.
   Organisation : 1. données fictives  2. état  3. utilitaires  4. fenêtres et notifications
   5. rendu (accueil, cartes, colonne latérale)  6. actions  7. scénarios  8. démarrage. */
"use strict";
(() => {

/* ═══ 1. DONNÉES FICTIVES ════════════════════════════════════════════════════ */

const PRESET_VER = "1.0", PRESET_NEW = "1.1", APP_VER = "1.0.0 (prototype)";
const END_DEFAULT = "Merci de votre attention", END_MAX = 120, END_LINES = 3;
const END_SUGGESTIONS = ["Merci de votre attention", "Fin", "Club photo AL"];
// Durées du moteur, en secondes : ouverture (voir IntroSpec, timeline.rs) ; clôture : blanc, page de fin, blanc
const INTRO = 10, OUTRO_BLANC = 2, OUTRO_PAGE = 5;
const MIN_PAR_PHOTO = 4; // secondes minimum par photo (message E4, décision D-35)

// 42 titres plausibles ; les chaînes vides sont des photos sans titre.
const TITRES = [
  "Brume sur le lac", "Érable en feu", "Sentier du matin", "", "Pont couvert", "Reflets d'octobre",
  "La grange rouge", "Vol d'outardes", "Chemin de campagne", "Feuilles mortes", "Lever de soleil", "",
  "Champ de citrouilles", "Rivière au crépuscule", "Petite chute", "Cabane au bord de l'eau", "Forêt dorée",
  "Ciel d'orage", "Barque amarrée", "", "Colline en automne", "Clocher du village", "Marché public",
  "Sous-bois", "Pommes de l'automne", "Heure bleue", "Ruisseau", "", "Vieux moulin", "Les dernières feuilles",
  "Allée de bouleaux", "Étang gelé au matin", "Rang de vignes", "Lumière d'après-midi", "Écorce et mousse",
  "Chemin de halage", "", "Abri sous la pluie", "Verger", "Au bout du quai", "Le grand érable", "Retour à la maison"
];
const AUTEUR = "Hélène Tremblay";
const AUTRES_AUTEURS = { 4: "Marc Gagnon", 15: "Marc Gagnon", 26: "Marc Gagnon", 33: "Louise Roy" }; // pour « plusieurs auteurs »

// Dossiers du faux dialogue. « grand » sert au scénario « musique trop courte ».
const DOSSIERS = [
  { id: "automne", name: "Sortie d'automne", n: 42, ignored: 0, hors: 0, note: "42 photos JPEG" },
  { id: "concours", name: "Concours hiver 2026", n: 36, ignored: 3, hors: 2, note: "36 photos JPEG, 3 autres fichiers, 2 hors séquence" },
  { id: "vide", name: "Dossier vide", n: 0, ignored: 0, hors: 0, note: "Aucun fichier" },
  { id: "grand", name: "Voyage en Gaspésie", n: 180, ignored: 0, hors: 0, note: "180 photos JPEG", cache: true },
];
const MUSIQUES = [
  { id: "debussy", file: "Clair de lune - Debussy.mp3", title: "Clair de lune", artist: "Claude Debussy", dur: 312, note: "5:12" },
  { id: "satie", file: "Gymnopédie n° 1.flac", title: "Gymnopédie n° 1", artist: "Erik Satie", dur: 188, note: "3:08" },
  { id: "notag", file: "enregistrement-salon.wav", title: "", artist: "", dur: 260, note: "4:20 (sans étiquettes)" },
  { id: "court", file: "Prélude court.mp3", title: "Prélude", artist: "Frédéric Chopin", dur: 90, note: "1:30" },
  { id: "long7", file: "Nocturne - Chopin.m4a", title: "Nocturne en mi bémol", artist: "Frédéric Chopin", dur: 420, note: "7:00", cache: true },
];
/* Titres que l'application proposerait d'après les mots-clés et lieux de Lightroom (D-41), pour quelques photos sans titre */
const SUGGESTIONS = { 3: "Érable, automne — Saguenay", 19: "Barque, lac Saint-Jean", 27: "Sentier forestier" };
const RECENTS = [
  { id: "automne", name: "Sortie d'automne", info: "42 photos · modifié le 12 novembre 2026" },
  { id: "concours", name: "Concours hiver 2026", info: "36 photos · modifié le 3 novembre 2026" },
  { id: "grand", name: "Voyage en Gaspésie", info: "180 photos · modifié le 21 septembre 2026" },
];
const PALETTES = [
  { sky: ["#f6c177", "#eb6f92"], sun: "#fff3c4", far: "#9d5c63", mid: "#6e3b4a", near: "#3a2230" },
  { sky: ["#9ccfd8", "#e8f1f5"], sun: "#ffffff", far: "#7aa2b8", mid: "#4f7a8f", near: "#2b4a5a" },
  { sky: ["#d9b45b", "#f6e3a1"], sun: "#fff7d6", far: "#b5651d", mid: "#8c3b13", near: "#4a1f0b" },
  { sky: ["#2c3e63", "#e29a6f"], sun: "#ffd8a8", far: "#51405f", mid: "#34294a", near: "#1a1530" },
  { sky: ["#a8d5a2", "#e9f5d8"], sun: "#fffbe0", far: "#5c9a5a", mid: "#357a43", near: "#1d4d2a" },
  { sky: ["#6b7a8f", "#c9ced6"], sun: "#f1f1f1", far: "#59606e", mid: "#3d4350", near: "#23262e" },
];

/* ═══ 2. ÉTAT ════════════════════════════════════════════════════════════════ */

const S = {
  screen: "home", os: "mac", large: false, macBanner: false, scenario: "home",
  preset: "absent", presetNote: "",
  projectName: "", folder: null, photos: [], sort: "dossier", reread: false, removed: null,
  openCard: 1, mode: "lr",
  title: "", subtitle: "", author: "", authorConfirmed: true,
  showTitles: true, corner: "tl", stageTab: "title", previewIdx: 0,
  endOn: true, endText: END_DEFAULT, bg: "white",
  music: null, musicOk: false, playing: false, playPos: 0,
  render: { state: "idle", pct: 0, name: "" },
  preview: { state: "idle", pct: 0 },
  dragId: null, filter: "all", filterIds: new Set(),
  upd: { mode: "off", offer: null }, // mises à jour : mode off | stable | beta ; offer = { v, beta, notes }
};

/* ═══ 3. UTILITAIRES ═════════════════════════════════════════════════════════ */

const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const plural = (n, un, plusieurs) => `${n} ${n > 1 ? plusieurs : un}`;
const fmt = (sec) => { sec = Math.max(0, Math.round(sec)); return `${Math.floor(sec / 60)}:${String(sec % 60).padStart(2, "0")}`; };
const reduceMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const announce = (msg) => { const l = $("#live"); l.textContent = ""; setTimeout(() => (l.textContent = msg), 30); };

/* Libellés qui changent selon Mac / Windows */
const W = () => S.os === "mac"
  ? { fm: "le Finder", fmShort: "Finder", cmd: "Cmd", videos: "Films", sep: "/" }
  : { fm: "l'Explorateur", fmShort: "Explorateur", cmd: "Ctrl", videos: "Vidéos", sep: "\\" };
const folderPath = (name) => S.os === "mac"
  ? `/Users/helene/Images/CPAL Diaporama/${name}`
  : `C:\\Users\\helene\\Images\\CPAL Diaporama\\${name}`;
const videosPath = () => S.os === "mac" ? "/Users/helene/Films" : "C:\\Users\\helene\\Vidéos";

/* Icônes (tracés simples, héritent de la couleur du texte) */
const PATHS = {
  chevron: '<path d="m6 9 6 6 6-6"/>', left: '<path d="m15 6-6 6 6 6"/>', right: '<path d="m9 6 6 6-6 6"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  music: '<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>',
  play: '<path d="M7 4v16l13-8z"/>', pause: '<path d="M7 4h4v16H7zM13 4h4v16h-4z"/>',
  bulb: '<path d="M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5"/><path d="M9 18h6M10 22h4"/>',
  check: '<path d="m5 12 5 5 9-10"/>', x: '<path d="M18 6 6 18M6 6l12 12"/>', dot: '<circle cx="12" cy="12" r="2"/>',
  alert: '<path d="M12 9v4m0 4h.01M10.3 3.9 2.4 18a2 2 0 0 0 1.7 3h15.8a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M12 2v4m0 12v4M2 12h4m12 0h4M4.9 4.9l2.9 2.9m8.4 8.4 2.9 2.9m0-14.2-2.9 2.9m-8.4 8.4-2.9 2.9"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5m0-8h.01"/>',
  download: '<path d="M12 4v11m0 0 4-4m-4 4-4-4M5 20h14"/>', drop: '<path d="M12 16V5m0 0-4 4m4-4 4 4M5 20h14"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M12 2v3m0 14v3M2 12h3m14 0h3M5 5l2 2m10 10 2 2M19 5l-2 2M7 17l-2 2"/>',
  film: '<rect x="3" y="5" width="18" height="14" rx="3"/><path d="m10 9 5 3-5 3z" fill="currentColor"/>',
};
const ic = (n, size) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true" focusable="false"${size ? ` style="width:${size}px;height:${size}px"` : ""}>${PATHS[n]}</svg>`;

/* Générateur pseudo-aléatoire reproductible : les mêmes photos à chaque ouverture */
const rng = (seed) => () => { seed |= 0; seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };

/* Photo fictive : dégradé de ciel (CSS) + trois lignes de collines (SVG), formats variés */
function artHTML(p) {
  const r = rng(p.seed), w = p.w, h = p.h, pal = PALETTES[p.pal];
  const ridge = (base, amp, n, fill) => {
    let d = `M0 ${h} L0 ${(base * h).toFixed(1)}`;
    for (let i = 1; i <= n; i++) d += ` L${(w * i / n).toFixed(1)} ${(h * (base - amp * r())).toFixed(1)}`;
    return `<path d="${d} L${w} ${h} Z" fill="${fill}"/>`;
  };
  const sun = `<circle cx="${(w * (0.2 + 0.6 * r())).toFixed(1)}" cy="${(h * 0.3).toFixed(1)}" r="${(h * 0.08).toFixed(1)}" fill="${pal.sun}"/>`;
  return `<div class="ph" style="--ar:${w}/${h};background:linear-gradient(${pal.sky[0]},${pal.sky[1]})"><svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" aria-hidden="true" focusable="false">${sun}${ridge(0.7, 0.22, 7, pal.far)}${ridge(0.82, 0.18, 6, pal.mid)}${ridge(0.94, 0.1, 5, pal.near)}</svg></div>`;
}

function makePhotos(n) {
  const out = [];
  for (let i = 0; i < n; i++) {
    const portrait = i % 7 === 2 || i % 11 === 5, carre = i % 13 === 7, quatreTrois = i % 5 === 1;
    const [w, h] = portrait ? [200, 300] : carre ? [250, 250] : quatreTrois ? [300, 225] : [300, 200];
    out.push({
      id: "p" + (i + 1), seq: i + 1, fileName: String(i + 1).padStart(4, "0") + ".jpg", w, h,
      seed: 1000 + i * 17, pal: (i * 5 + (i >> 2)) % PALETTES.length,
      lrTitle: TITRES[i % TITRES.length], manual: "", authorLr: AUTEUR,
      sug: SUGGESTIONS[i] || "", suggested: false,
      date: 1760000000 + ((i * 7919) % n) * 3600, hors: false, nonSrgb: false, isNew: false,
    });
  }
  return out;
}
function makeHors(count) {
  const out = [];
  for (let i = 0; i < count; i++) out.push({
    id: "h" + (i + 1), seq: 9000 + i, fileName: ["IMG_2043.jpg", "ancien-export.jpg"][i % 2], w: 300, h: 200,
    seed: 77 + i * 31, pal: 5 - i, lrTitle: i ? "" : "Chalet en hiver", manual: "", authorLr: AUTEUR, sug: "", suggested: false,
    date: 1750000000 + i * 5000, hors: true, nonSrgb: i === 1, isNew: false,
  });
  return out;
}
const ordreDossier = (a, b) => (a.hors - b.hors) || (a.seq - b.seq);
const titreDe = (p) => (p.suggested ? p.sug : S.mode === "lr" ? p.lrTitle : p.manual);
const nbSansTitre = () => S.photos.filter((p) => !titreDe(p).trim()).length;
const nbSuggeres = () => S.photos.filter((p) => p.suggested).length;
const snapUntitled = () => { S.filterIds = new Set(S.photos.filter((p) => !titreDe(p).trim()).map((p) => p.id)); };
const snapSuggested = () => { S.filterIds = new Set(S.photos.filter((p) => p.suggested).map((p) => p.id)); };
const snapFilter = () => (S.filter === "suggested" ? snapSuggested() : S.filter === "untitled" ? snapUntitled() : (S.filterIds = new Set()));
const nbAjoutes = () => S.photos.filter((p) => S.filterIds.has(p.id) && (S.filter === "suggested" ? !p.suggested : titreDe(p).trim())).length;

/* Auteurs trouvés dans les photos, du plus fréquent au moins fréquent */
function auteurs() {
  const m = new Map();
  S.photos.forEach((p) => p.authorLr && m.set(p.authorLr, (m.get(p.authorLr) || 0) + 1));
  return [...m].map(([name, n]) => ({ name, n })).sort((a, b) => b.n - a.n);
}

/* Titre et auteur du diaporama proposés selon le choix « Lightroom » / « Saisir moi-même » */
function presentationParDefaut() {
  S.title = S.folder ? S.folder.name : "";
  if (S.mode === "lr") {
    const a = auteurs();
    S.author = a.length ? a[0].name : "";
    S.authorConfirmed = a.length <= 1; // plusieurs auteurs : le membre confirme
  } else {
    S.author = ""; S.authorConfirmed = true;
  }
  if (auteurDefaut) { S.author = auteurDefaut; S.authorConfirmed = true; } // « Paramètres »
}

/* Crédit musical : seulement si titre et/ou artiste sont renseignés et confirmés (« Ces informations sont correctes ») */
/* Fond de la vidéo : blanc (texte noir) par défaut, ou noir (texte blanc). Ne concerne que ce que montre la vidéo, pas l'interface. */
const fond = () => S.bg === "black" ? "noir" : "blanc";
const stageCls = () => `stage${S.bg === "black" ? " is-black" : ""}`;
function musicCredit() {
  const m = S.music; if (!m || !S.musicOk) return "";
  const t = m.title.trim(), a = m.artist.trim();
  return t && a ? `${t} — ${a}` : t || a;
}
/* Page de fin : texte du membre et/ou crédit musical ; jamais bloquante, non affichée s'il n'y a rien à montrer */
function endPage() {
  const text = S.endOn ? S.endText.trim() : "", credit = S.endOn ? musicCredit() : "";
  return { on: S.endOn, text, credit, shown: S.endOn && !!(text || credit) };
}
const compris = () => endPage().shown ? "page titre et page de fin comprises" : "page titre comprise";

/* Calculs de durée : ouverture 10 s + musique + clôture (blanc 2 s, page de fin 5 s, blanc 2 s ; sinon blanc 2 s).
   La clôture n'entame pas le temps des photos : minimum 4 s par photo et message E4 se calculent sur la musique seule. */
function stats() {
  const n = S.photos.length, m = S.music;
  const fit = m ? Math.floor(m.dur / MIN_PAR_PHOTO) : 0;
  const outro = endPage().shown ? OUTRO_BLANC + OUTRO_PAGE + OUTRO_BLANC : OUTRO_BLANC;
  return { n, tooShort: !!m && n > 0 && m.dur < MIN_PAR_PHOTO * n, fit, need: MIN_PAR_PHOTO * n, outro, total: m ? INTRO + m.dur + outro : 0, perPhoto: m && n ? m.dur / n : 0 };
}
const msgE4 = () => { const s = stats(); return `Musique trop courte pour ${s.n} photos : retirez ${s.n - s.fit} photos ou choisissez une musique d'au moins ${fmt(s.need)}`; };

/* Ce qui manque, dans l'ordre : sert à la liste de contrôle, au badge et au bouton principal */
function checks() {
  const s = stats(), f = S.folder, ok = f && s.n > 0;
  const aList = auteurs(), sans = nbSansTitre();
  let pres = { state: "ok", detail: "Titre et auteur renseignés" };
  if (!S.title.trim()) pres = { state: "missing", detail: "Titre à saisir" };
  else if (!S.author.trim()) pres = { state: "missing", detail: "Auteur à saisir" };
  else if (!S.authorConfirmed) pres = { state: "missing", detail: "Auteur à confirmer" };
  return [
    { card: 1, label: "Dossier d'images", state: ok ? "ok" : "missing", detail: !f ? "À choisir" : s.n === 0 ? "Dossier vide" : `${f.name} · ${plural(s.n, "photo", "photos")}`, action: !f ? "Choisissez un dossier d'images" : s.n === 0 ? "Choisissez un autre dossier" : "" },
    { card: 2, label: "Photos", state: !ok ? "missing" : sans || nbSuggeres() ? "warn" : "ok", detail: !ok ? "Aucune photo" : sans || nbSuggeres() ? [sans ? plural(sans, "photo sans titre", "photos sans titre") : "", nbSuggeres() ? `${plural(nbSuggeres(), "titre suggéré", "titres suggérés")} à vérifier` : ""].filter(Boolean).join(" · ") : "Toutes ont un titre", soft: true, act: ok && sans ? "showUntitled" : ok && nbSuggeres() ? "showSuggested" : "" },
    { card: 3, label: "Musique", state: !S.music ? "missing" : s.tooShort ? "missing" : "ok", detail: !S.music ? "À choisir" : s.tooShort ? "Trop courte" : `${S.music.title || S.music.file} · ${fmt(S.music.dur)}`, action: !S.music ? "Choisissez une musique" : s.tooShort ? "Choisissez une musique plus longue" : "" },
    { card: 4, label: "Page titre et page de fin", state: pres.state, detail: pres.detail, action: pres.state === "missing" ? (S.title.trim() ? (S.author.trim() ? "Confirmez l'auteur du diaporama" : "Saisissez l'auteur du diaporama") : "Saisissez le titre du diaporama") : "" },
  ];
}

/* ═══ 4. FENÊTRES ET NOTIFICATIONS ═══════════════════════════════════════════ */

let modal = null;
const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea, [tabindex]:not([tabindex="-1"])';

function closeModal(silencieux) {
  if (!modal) return;
  const m = modal; modal = null;
  m.el.remove();
  $("#app").inert = false; $("#proto").inert = false;
  if (m.onClose) m.onClose();
  if (!silencieux && m.opener && document.contains(m.opener)) m.opener.focus();
}

/* Fenêtre modale : rôle dialog, piège de focus, Échap pour fermer, focus rendu à l'ouverture */
function openModal({ title, body, foot = "", wide = false, cls = "", onMount, onClose }) {
  closeModal(true);
  const opener = document.activeElement;
  const ov = document.createElement("div");
  ov.className = "overlay";
  ov.innerHTML = `<div class="popup ${wide ? "wide" : ""} ${cls}" role="dialog" aria-modal="true" aria-labelledby="dlg-title">
    <div class="popup-head"><h2 id="dlg-title">${esc(title)}</h2><button class="icon-btn" data-close aria-label="Fermer">${ic("x")}</button></div>
    <div class="popup-body">${body}</div>${foot ? `<div class="popup-foot">${foot}</div>` : ""}</div>`;
  $("#modal-root").append(ov);
  $("#app").inert = true; $("#proto").inert = true;
  modal = { el: ov, opener, onClose };
  const close = () => closeModal();
  ov.addEventListener("keydown", (e) => {
    if (e.key === "Escape") { e.stopPropagation(); close(); }
    else if (e.key === "Tab") {
      const f = $$(FOCUSABLE, ov).filter((x) => x.offsetParent !== null);
      if (!f.length) return;
      const first = f[0], last = f[f.length - 1];
      if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    }
  });
  ov.addEventListener("mousedown", (e) => { if (e.target === ov) close(); });
  $$("[data-close]", ov).forEach((b) => b.addEventListener("click", close));
  if (onMount) onMount(ov, close);
  const cible = $("[data-autofocus]", ov) || $$(FOCUSABLE, $(".popup-body", ov))[0] || $(".popup-foot button:last-child", ov) || $("[data-close]", ov);
  cible.focus();
  return close;
}

function toast(msg, action) {
  const t = document.createElement("div");
  t.className = "toast"; t.setAttribute("role", "status");
  t.innerHTML = `<span>${esc(msg)}</span>${action ? `<button class="cpal-btn-secondary">${esc(action.label)}</button>` : ""}`;
  $("#toasts").append(t);
  const off = () => t.remove();
  if (action) $("button", t).addEventListener("click", () => { action.run(); off(); });
  setTimeout(off, action ? 8000 : 5000);
  announce(msg);
}

/* ═══ 5. RENDU ═══════════════════════════════════════════════════════════════ */

/* Rendu qui garde le focus (l'élément est retrouvé par action/identifiant) et le défilement */
const fidOf = (el) => (el && el.dataset && (el.dataset.act || el.dataset.bind)) ? [el.dataset.act || el.dataset.bind, el.dataset.id || "", el.dataset.v || ""].join("|") : "";
function keepFocus(fn) {
  const a = document.activeElement, fid = fidOf(a), col = $("#cards-col"), top = col.scrollTop;
  fn();
  col.scrollTop = top;
  if (fid && !document.contains(a)) {
    let el = $$("[data-act],[data-bind]").find((e) => fidOf(e) === fid);
    if (el && el.disabled) el = el.parentElement && $$("button:not([disabled])", el.parentElement)[0];
    if (el) el.focus({ preventScroll: true });
  }
}

function render() {
  renderBanner(); renderTopbar();
  $("#home").hidden = S.screen !== "home";
  $("#workspace").hidden = S.screen !== "app";
  document.documentElement.dataset.textSize = S.large ? "large" : "normal";
  if (S.screen === "home") renderHome(); else keepFocus(() => { renderCards(); renderSide(); });
  renderProto();
}

function renderBanner() {
  const mac = S.os === "mac" && S.macBanner
    ? `<div class="banner" role="alert">${ic("alert", 20)}<span>Glissez CPAL Diaporama dans le dossier Applications, puis relancez-la.</span></div>` : "";
  const o = S.upd.offer;
  const maj = o
    ? `<div class="banner is-info" role="status">${ic("download", 20)}<span>Mise à jour disponible : version ${esc(o.v)} ${o.beta ? '<span class="mini-pill is-warn">Bêta</span>' : ""}</span><button class="cpal-btn-secondary banner-action" data-act="updOpen">Voir la mise à jour</button></div>` : "";
  $("#banner-slot").innerHTML = mac + maj;
}

function renderTopbar() {
  $("#topbar").innerHTML = `<button class="brand" data-act="home" aria-label="CPAL Diaporama, retour à l'accueil">${ic("film", 22)} CPAL Diaporama</button>
    ${S.screen === "app" ? `<span class="project-name">${esc(S.projectName || "Nouveau diaporama")}</span>` : ""}
    <span class="topbar-spacer"></span>
    <button class="cpal-btn-secondary" data-act="new">Nouveau diaporama</button>
    <button class="icon-btn" data-act="settings" aria-label="Paramètres" title="Paramètres">${ic("gear", 20)}</button>
    <button class="icon-btn" data-act="about" aria-label="À propos" title="À propos">${ic("info", 20)}</button>`;
}

/* ── Accueil ── */
function renderHome() {
  const w = W(), p = S.preset;
  const bloc = {
    absent: { cls: "is-absent", icon: "download", titre: "Le paramètre d'export Lightroom n'est pas encore installé",
      txt: "À faire une seule fois. Il règle tout pour vous : taille, qualité, numérotation des photos.",
      btns: `<button class="cpal-btn" data-act="presetInstall">Installer le paramètre d'export Lightroom</button><button class="cpal-btn-secondary" data-act="presetSave">Enregistrer le fichier du paramètre…</button>` },
    installed: { cls: "is-ok", icon: "check", titre: `Le paramètre d'export est installé (version ${p === "installed" && S.presetNote === "maj" ? PRESET_NEW : PRESET_VER})`,
      txt: "Redémarrez Lightroom Classic pour le voir dans Fichier › Exporter avec les paramètres prédéfinis › CPAL Diaporama.",
      btns: `<button class="link-btn" data-act="presetSave">Enregistrer le fichier du paramètre…</button>` },
    update: { cls: "is-update", icon: "download", titre: `Une nouvelle version du paramètre est disponible (${PRESET_NEW})`,
      txt: `Vous avez la version ${PRESET_VER}. Mettez-la à jour, puis redémarrez Lightroom Classic.`,
      btns: `<button class="cpal-btn" data-act="presetInstall">Mettre à jour le paramètre d'export</button><button class="cpal-btn-secondary" data-act="presetSave">Enregistrer le fichier du paramètre…</button>` },
  }[p];
  $("#home").innerHTML = `<div class="home-inner">
    <div><h1>Bienvenue dans CPAL Diaporama</h1><p class="lead">Transformez vos photos retouchées dans Lightroom en vidéo, en trois étapes.</p></div>
    <section class="panel preset ${bloc.cls}" aria-labelledby="preset-h">
      <div class="badge" aria-hidden="true">${ic(bloc.icon, 22)}</div>
      <div class="body"><h2 id="preset-h">${bloc.titre}</h2><p class="hint" style="font-size:.9375rem">${bloc.txt}</p>
      <div class="row">${bloc.btns}</div></div>
    </section>
    <ol class="steps" aria-label="Mode d'emploi en trois étapes">
      <li class="step"><div class="step-head"><span class="q-num" aria-hidden="true">1</span> Installer le paramètre</div>
        <div class="step-art" aria-hidden="true"><svg viewBox="0 0 200 110" fill="none" stroke="currentColor" style="color:var(--text-2)" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"><path d="M52 14h46l20 20v62H52z" fill="var(--bg-panel)"/><path d="M98 14v20h20"/><text x="85" y="66" font-size="11" text-anchor="middle" fill="var(--text)" stroke="none" font-family="sans-serif">.lrtemplate</text><path d="M150 40v34m0 0-11-11m11 11 11-11" stroke="var(--success)" stroke-width="3"/></svg></div>
        <p>Une seule fois : cliquez sur <b>Installer le paramètre d'export Lightroom</b> ci-dessus, puis redémarrez Lightroom Classic.</p></li>
      <li class="step"><div class="step-head"><span class="q-num" aria-hidden="true">2</span> Exporter depuis Lightroom</div>
        <div class="step-art" aria-hidden="true"><div class="mock-menu"><div>Fichier</div><div class="sub">Exporter avec les paramètres prédéfinis</div><div class="sub2 on">CPAL Diaporama</div></div></div>
        <p>Dans Lightroom : sélectionnez la collection (<b>${w.cmd} + A</b> pour tout sélectionner), puis <b>Fichier › Exporter avec les paramètres prédéfinis › CPAL Diaporama</b>. Créez un <b>nouveau dossier</b> pour ce diaporama.</p></li>
      <li class="step"><div class="step-head"><span class="q-num" aria-hidden="true">3</span> Choisir le dossier ici</div>
        <div class="step-art" aria-hidden="true"><div class="mock-app"><div class="f">${ic("folder", 16)} Images › CPAL Diaporama › Sortie d'automne</div><div class="b">Choisir le dossier d'images…</div></div></div>
        <p>Dans CPAL Diaporama, cliquez sur <b>Nouveau diaporama</b>, puis sur <b>Choisir le dossier d'images…</b> et sélectionnez le dossier créé à l'étape 2.</p></li>
    </ol>
    <div class="row"><button class="cpal-btn lg" data-act="new">Nouveau diaporama</button></div>
    <section class="panel" aria-labelledby="rec-h"><h2 class="section-title" id="rec-h">Projets récents</h2>
      <ul class="recent">${RECENTS.map((r) => `<li>${ic("folder", 22)}<div class="info"><strong style="font-weight:600">${esc(r.name)}</strong><small>${esc(r.info)}</small></div><div class="acts"><button class="cpal-btn-secondary" data-act="openRecent" data-id="${r.id}" aria-label="Ouvrir ${esc(r.name)}">Ouvrir</button><button class="cpal-btn-secondary" data-act="forgetRecent" data-id="${r.id}" aria-label="Retirer ${esc(r.name)} de la liste">Retirer</button></div></li>`).join("")}</ul>
    </section></div>`;
}

/* ── Cartes ── */
function cardMeta(n) {
  const s = stats(), f = S.folder, ok = f && s.n > 0, c = checks();
  switch (n) {
    case 1: return { done: ok, warn: f && s.n === 0, sum: !f ? "Aucun dossier choisi" : s.n === 0 ? `Dossier vide : ${f.name}` : `${f.name} · ${plural(s.n, "photo", "photos")}${S.photos.some((p) => p.hors) ? " · fichiers hors séquence" : ""}` };
    case 2: { const k = nbSansTitre(), g = nbSuggeres(); return { done: ok, warn: ok && (k > 0 || g > 0), sum: !ok ? "Choisissez d'abord un dossier d'images" : `${plural(s.n, "photo", "photos")}${k ? ` · ${plural(k, "sans titre", "sans titre")}` : " · toutes avec un titre"}${g ? ` · ${plural(g, "titre suggéré", "titres suggérés")} à vérifier` : ""}`, pre: ok && k ? `${plural(s.n, "photo", "photos")} · ` : "", k: ok ? k : 0 }; }
    case 3: return { done: !!S.music && !s.tooShort, warn: s.tooShort, sum: !S.music ? "Aucune musique choisie" : s.tooShort ? `Musique trop courte pour ${plural(s.n, "photo", "photos")}` : `${S.music.title ? S.music.title + (S.music.artist ? " — " + S.music.artist : "") : S.music.file} · ${fmt(S.music.dur)}` };
    case 4: { const pr = c[3]; return { done: pr.state === "ok", warn: pr.state === "missing" && !!S.title, sum: pr.state === "ok" ? `${S.title} · ${S.author}${endPage().shown ? " · page de fin" : ""}` : `${S.title || "Titre à saisir"} · ${pr.detail.toLowerCase()}` }; }
    default: { const r = S.render; return { done: r.state === "done", warn: false, sum: r.state === "running" ? `Création en cours : ${Math.round(r.pct)} %` : r.state === "cancelled" ? "Création annulée" : r.state === "done" ? `Terminée : ${r.name}` : "Pas encore créée" }; }
  }
}
/* Résumé de la carte Photos : « N sans titre » est un vrai bouton, superposé au texte du bouton de la carte (un bouton ne peut pas en contenir un autre) */
const sumHTML = (m) => m.k ? `${esc(m.pre)}<span class="q-ghost">${esc(plural(m.k, "sans titre", "sans titre"))}</span>` : esc(m.sum);
const sumOverlay = (m) => m.k ? `<span class="q-ov-num"></span><span class="q-ov-text"><span class="q-question">&nbsp;</span><span class="q-summary is-warn"><span class="q-ghost">${esc(m.pre)}</span><button type="button" class="q-sumlink" data-act="showUntitled">${esc(plural(m.k, "sans titre", "sans titre"))}</button></span></span>` : "";
const CARD_NAMES = ["Dossier d'images", "Photos", "Musique", "Page titre et page de fin", "Vidéo"];

function renderCards() {
  $("#cards").innerHTML = CARD_NAMES.map((name, i) => {
    const n = i + 1, m = cardMeta(n), open = S.openCard === n;
    return `<li class="q-card${open ? " is-open" : ""}${m.done ? " is-done" : ""}" data-n="${n}">
      <h2 class="q-card-head"><button class="q-card-toggle" id="cardh-${n}" data-act="toggle" data-id="${n}" aria-expanded="${open}" aria-controls="cardb-${n}">
        <span class="q-num" aria-hidden="true">${m.done ? ic("check", 16) : n}</span>
        <span class="q-text"><span class="q-question">${name}<span class="visually-hidden">${m.done ? " (terminé)" : ""}</span></span><span class="q-summary${m.warn ? " is-warn" : ""}" data-sum="${n}">${sumHTML(m)}</span></span>
        ${ic("chevron", 20).replace('class="i"', 'class="i q-toggle-chevron"')}</button>${n === 2 ? `<div class="q-overlay" data-ov="2">${sumOverlay(m)}</div>` : ""}</h2>
      <div class="q-card-body-wrap" id="cardb-${n}" role="region" aria-labelledby="cardh-${n}" ${open ? "" : "hidden"}>${open ? `<div class="q-card-body">${cardBody(n)}${n < 5 ? `<div class="q-card-foot"><button class="cpal-btn" data-act="next" data-id="${n}">Continuer</button></div>` : ""}</div>` : ""}</div></li>`;
  }).join("");
  if (S.openCard !== 3) stopPlay();
  if (S.openCard === 3) updatePlay();
}

/* Met à jour les résumés sans reconstruire les cartes (pendant la saisie) */
function patchSummaries() {
  CARD_NAMES.forEach((_, i) => {
    const n = i + 1, m = cardMeta(n), li = $(`.q-card[data-n="${n}"]`);
    if (!li) return;
    li.classList.toggle("is-done", !!m.done);
    const s = $(`[data-sum="${n}"]`, li); s.innerHTML = sumHTML(m); s.classList.toggle("is-warn", !!m.warn);
    const ov = $("[data-ov]", li); if (ov) ov.innerHTML = sumOverlay(m);
    $(".q-num", li).innerHTML = m.done ? ic("check", 16) : String(n);
  });
}

function cardBody(n) {
  return [null, bodyDossier, bodyPhotos, bodyMusique, bodyPresentation, bodyVideo][n]();
}

function bodyDossier() {
  const f = S.folder, s = stats(), horsN = S.photos.filter((p) => p.hors).length;
  const zone = `<button class="dropzone" data-act="dropFolder" aria-label="Glissez un dossier ici, ou cliquez pour choisir un dossier d'exemple">${ic("drop")}<strong>Glissez un dossier ici</strong><span>(dans ce prototype, un clic ou un glissé choisit « Sortie d'automne »)</span></button>`;
  if (!f) return `<p>Choisissez le dossier que Lightroom a créé lors de l'export de votre collection.</p>
    <div class="row"><button class="cpal-btn" data-act="pickFolder" data-autofocus>${ic("folder")} Choisir le dossier d'images…</button></div>${zone}
    <p class="hint">Vous n'avez pas encore exporté vos photos ? <button class="link-btn" data-act="home">Voir le mode d'emploi</button></p>`;
  let html = `<div class="selection-box">${ic("folder")}<div class="selection-info"><span class="selection-name">${esc(f.name)}</span><span class="selection-path" title="${esc(folderPath(f.name))}">${esc(folderPath(f.name))}</span></div></div>
    <div class="row"><button class="cpal-btn-secondary" data-act="pickFolder">Changer de dossier…</button><button class="cpal-btn-secondary" data-act="reread">Relire le dossier</button></div>`;
  if (s.n === 0) html += `<div class="notice is-warning" role="alert">${ic("alert")}<div>Ce dossier ne contient aucune photo JPEG. Exportez votre collection depuis Lightroom avec le paramètre « CPAL Diaporama ».</div></div>`;
  else html += `<div class="ok-line">${ic("check")} <span>${plural(s.n, "photo", "photos")}</span></div>`;
  if (f.ignored > 0) html += `<div class="notice">${ic("info")}<div>${plural(f.ignored, "fichier ignoré", "fichiers ignorés")} (non JPEG)</div></div>`;
  if (horsN > 0) html += `<div class="notice is-warning">${ic("alert")}<div><span>${plural(horsN, "fichier ne suit", "fichiers ne suivent")} pas la numérotation de Lightroom (ancien export, autre image). ${horsN > 1 ? "Ils sont placés" : "Il est placé"} à la fin et signalé${horsN > 1 ? "s" : ""}.</span><button class="cpal-btn-secondary" data-act="ignoreHors">Les ignorer</button></div></div>`;
  return html;
}

function tuileHTML(p, i, total) {
  const t = titreDe(p), pos = i + 1, filt = S.filter !== "all", sg = S.filter === "suggested";
  return `<li class="tile" data-id="${p.id}">
    <div class="thumb" ${filt ? "" : 'draggable="true"'} data-id="${p.id}">${artHTML(p)}<span class="num" aria-hidden="true">${pos}</span>
      <button class="rm" data-act="remove" data-id="${p.id}" aria-label="Retirer la photo ${pos} du diaporama" title="Retirer du diaporama (le fichier n'est pas supprimé)">${ic("x")}</button></div>
    <label class="visually-hidden" for="t-${p.id}">Titre de la photo ${pos}</label>
    <input class="cpal-input tinput" id="t-${p.id}" data-bind="ptitle" data-id="${p.id}" value="${esc(t)}" placeholder="Ajouter un titre" autocomplete="off">
    ${p.suggested ? `<button class="cpal-btn-secondary tile-accept" data-act="acceptSuggested" data-id="${p.id}" aria-label="Valider le titre suggéré de la photo ${pos}">${ic("check", 14)} Valider</button>` : ""}
    <div class="tile-foot"><div class="tile-tags">
      <span class="mini-pill is-warn" data-notitle ${t.trim() ? "hidden" : ""}>sans titre</span>
      ${p.suggested ? `<span class="mini-pill is-info">${ic("bulb", 12)} Titre suggéré</span>` : sg ? `<span class="mini-pill is-ok">${ic("check", 12)} titre validé</span>` : ""}
      ${S.filter === "untitled" ? `<span class="mini-pill is-ok" data-added ${t.trim() ? "" : "hidden"}>${ic("check", 12)} titre ajouté</span>` : ""}
      ${p.hors ? `<span class="mini-pill is-warn">hors séquence</span>` : ""}${p.nonSrgb ? `<span class="mini-pill is-warn">profil non sRGB</span>` : ""}${p.isNew ? `<span class="mini-pill is-info">nouvelle</span>` : ""}</div>
      ${filt ? "" : `<div class="mv"><button data-act="mv" data-id="${p.id}" data-v="-1" aria-label="Déplacer la photo ${pos} avant" ${i === 0 ? "disabled" : ""}>${ic("left")}</button><button data-act="mv" data-id="${p.id}" data-v="1" aria-label="Déplacer la photo ${pos} après" ${i === total - 1 ? "disabled" : ""}>${ic("right")}</button></div>`}</div></li>`;
}

function filterStatus() {
  if (S.filter !== "all") return "Réordonnancement disponible dans « Toutes ».";
  return nbSansTitre() === 0 ? "Toutes les photos ont un titre" : "";
}
/* Met à jour les compteurs, l'état du segment et la ligne d'état sans reconstruire la carte */
function updateFilterUI() {
  const ca = $('[data-cnt="all"]'); if (!ca) return;
  const k = nbSansTitre(), g = nbSuggeres(), un = S.filter === "untitled", sgv = S.filter === "suggested";
  ca.textContent = S.photos.length; $('[data-cnt="un"]').textContent = k; $('[data-cnt="sg"]').textContent = g;
  $('input[data-bind="pfilter"][data-v="untitled"]').disabled = k === 0 && !un;
  $('input[data-bind="pfilter"][data-v="suggested"]').disabled = g === 0 && !sgv;
  $('[data-act="suggest"]').disabled = k === 0;
  const st = $("[data-fstatus]"); st.textContent = filterStatus(); st.hidden = !st.textContent;
  $("[data-act=\"refreshFilter\"]").hidden = !((un || sgv) && nbAjoutes() > 0);
}
function bodyPhotos() {
  if (!S.photos.length) return `<p class="hint">Aucune photo pour l'instant. Choisissez d'abord un dossier d'images.</p><div class="row"><button class="cpal-btn-secondary" data-act="gotoCard" data-id="1">Aller au dossier d'images</button></div>`;
  const perso = S.sort === "perso", sorted = S.sort === "dossier", un = S.filter !== "all", sgv = S.filter === "suggested", k = nbSansTitre(), g = nbSuggeres();
  const list = S.photos.map((p, i) => [p, i]).filter(([p]) => !un || S.filterIds.has(p.id));
  const seg = (v, label, cnt, on, dis) => `<label class="cpal-radio-row"><input type="radio" name="pfilter" data-bind="pfilter" data-v="${v}" ${on ? "checked" : ""} ${dis ? "disabled" : ""}> <span>${label} (<span data-cnt="${cnt}">${cnt === "all" ? S.photos.length : cnt === "sg" ? g : k}</span>)</span></label>`;
  const grid = un && !list.length
    ? `<div class="empty-state"><p><strong>${sgv ? "Aucun titre suggéré à valider." : "Toutes les photos ont un titre."}</strong></p><div class="row"><button class="cpal-btn" data-act="showAll">Voir toutes les photos</button></div></div>`
    : `<ul class="grid" id="grid" aria-label="${sgv ? "Photos à titre suggéré" : un ? "Photos sans titre" : "Photos du diaporama"}">${list.map(([p, i]) => tuileHTML(p, i, S.photos.length)).join("")}</ul>`;
  return `<div class="toolbar"><div class="segmented" role="radiogroup" aria-label="Photos à afficher">${seg("all", "Toutes", "all", !un, false)}${seg("untitled", "Sans titre", "un", un && !sgv, k === 0 && !(un && !sgv))}${seg("suggested", "Titres suggérés", "sg", sgv, g === 0 && !sgv)}</div>
    <label class="field-label" for="sort">Trier :</label>
    <select class="cpal-select" id="sort" data-bind="sort" ${un ? "disabled" : ""}>
      ${[["dossier", "Ordre du dossier"], ["date", "Date de prise de vue"], ["nom", "Nom du fichier"], ["alea", "Aléatoire"]].map(([v, l]) => `<option value="${v}" ${S.sort === v ? "selected" : ""}>${l}</option>`).join("")}
      ${perso ? `<option value="perso" selected disabled>Ordre personnalisé</option>` : ""}</select>
    <button class="cpal-btn-secondary" data-act="resetOrder" ${sorted || un ? "disabled" : ""}>Revenir à l'ordre du dossier</button></div>
    <div class="row filter-row"><button class="cpal-btn-secondary" data-act="suggest" ${k === 0 ? "disabled" : ""}>${ic("bulb", 16)} Suggérer les titres manquants</button>${sgv ? `<button class="cpal-btn-secondary" data-act="acceptAll" ${g === 0 ? "disabled" : ""}>${ic("check", 16)} Valider tous les titres suggérés</button>` : ""}<span class="hint" data-fstatus ${filterStatus() ? "" : "hidden"}>${filterStatus()}</span><button class="link-btn" data-act="refreshFilter" ${un && nbAjoutes() > 0 ? "" : "hidden"}>Actualiser la liste</button></div>
    <p class="hint" ${un && !list.length ? "hidden" : ""}>${sgv ? "Ces titres ont été proposés d'après les mots-clés, les légendes et les lieux de Lightroom. Vérifiez-les : « Valider » les garde, ou modifiez le titre directement. Rien n'est écrit dans vos fichiers." : un ? "Saisissez un titre sous chaque photo. Une photo reste affichée après sa saisie ; « Actualiser la liste » la retire de cette vue." : "Glissez une photo pour la déplacer, ou utilisez les flèches sous chaque photo. Le titre se modifie directement. « Retirer » (la croix) enlève la photo du diaporama sans toucher au fichier."}</p>
    ${grid}`;
}

function waveHTML() {
  const bars = [], N = 120;
  for (let i = 0; i < N; i++) {
    const v = 0.25 + 0.75 * Math.abs(Math.sin(i * 0.21) * 0.6 + Math.sin(i * 0.071 + 1) * 0.4) * (0.5 + 0.5 * Math.sin(i * 0.033));
    const h = Math.max(4, v * 44);
    bars.push(`<rect class="bar" x="${i * 2}" y="${(24 - h / 2).toFixed(1)}" width="1.4" height="${h.toFixed(1)}" rx="0.7"/>`);
  }
  return `<svg viewBox="0 0 240 48" preserveAspectRatio="none" role="img" aria-label="Forme d'onde de la musique">${bars.join("")}</svg>`;
}

function bodyMusique() {
  const m = S.music, s = stats();
  if (!m) return `<p>Choisissez le morceau qui accompagnera vos photos. Les photos défilent pendant toute la musique.</p>
    <div class="row"><button class="cpal-btn" data-act="pickMusic" data-autofocus>${ic("music")} Choisir une musique…</button></div>
    <p class="hint">Formats acceptés : MP3, FLAC, WAV, OGG, M4A, AAC.</p>`;
  const tags = m.title || m.artist;
  return `<div class="selection-box">${ic("music")}<div class="selection-info"><span class="selection-name">${esc(m.file)}</span><span class="selection-path">Durée audible : ${fmt(m.dur)}</span></div><button class="cpal-btn-secondary" data-act="pickMusic">Changer de musique…</button></div>
    ${s.tooShort ? `<div class="notice is-error" role="alert">${ic("alert")}<div><span>${esc(msgE4())}</span><div class="row"><button class="cpal-btn-secondary" data-act="pickMusic">Choisir une autre musique…</button><button class="cpal-btn-secondary" data-act="gotoCard" data-id="2">Retirer des photos</button></div></div></div>` : ""}
    <div class="wave-row"><button class="play-btn" data-act="play" aria-label="${S.playing ? "Mettre en pause" : "Écouter la musique"}">${ic(S.playing ? "pause" : "play", 18)}</button><div class="wave" id="wave">${waveHTML()}</div><span class="time" id="ptime">${fmt(S.playPos)} / ${fmt(m.dur)}</span></div>
    <div class="two-cols"><div class="field-row"><label class="field-label" for="mt">Titre du morceau</label><input class="cpal-input" id="mt" data-bind="musicTitle" value="${esc(m.title)}" placeholder="Non indiqué"></div>
    <div class="field-row"><label class="field-label" for="ma">Artiste</label><input class="cpal-input" id="ma" data-bind="musicArtist" value="${esc(m.artist)}" placeholder="Non indiqué"></div></div>
    <p class="hint">${tags ? "Lus dans le fichier de musique. Vérifiez-les ou corrigez-les." : "Le fichier ne contient aucune information : saisissez-les si vous le souhaitez, rien n'est inventé."}</p>
    <label class="cpal-checkbox-row"><input type="checkbox" data-bind="musicOk" ${S.musicOk ? "checked" : ""}> Ces informations sont correctes</label>
    ${s.tooShort ? "" : `<div class="facts"><span>Durée de la vidéo : <b data-total>${fmt(s.total)}</b> (${compris()})</span><span>Environ <b>${Math.round(s.perPhoto)} s</b> par photo</span></div>`}`;
}

function bodyPresentation() {
  const a = auteurs(), multi = S.mode === "lr" && a.length > 1, aucun = S.mode === "lr" && a.length === 0;
  let note = "";
  if (S.mode === "lr") {
    if (multi) note = `<div class="notice is-warning">${ic("alert")}<div><span>${a.length} auteurs trouvés : ${a.map((x) => `${esc(x.name)} (${plural(x.n, "photo", "photos")})`).join(", ")}. ${esc(a[0].name)} est proposé : confirmez ou choisissez-en un autre.</span>
      <div class="author-chips" role="group" aria-label="Choisir l'auteur du diaporama">${a.map((x) => `<button class="chip" data-act="chip" data-v="${esc(x.name)}" aria-pressed="${S.author === x.name && S.authorConfirmed}">${esc(x.name)}</button>`).join("")}</div>
      ${S.authorConfirmed ? `<span class="ok-line">${ic("check")} Auteur confirmé</span>` : `<button class="cpal-btn-secondary" data-act="confirmAuthor">Confirmer ${esc(S.author)}</button>`}</div></div>`;
    else if (aucun) note = `<div class="notice">${ic("info")}<div>Aucun auteur trouvé dans les photos : saisissez l'auteur du diaporama ci-dessous.</div></div>`;
    else note = `<p class="hint">Auteur trouvé dans toutes les photos : ${esc(a[0].name)}.</p>`;
  }
  return `<h3 style="font-size:1rem;font-weight:600" id="bg-h">Fond</h3>
    <div class="segmented" role="radiogroup" aria-labelledby="bg-h">
      <label class="cpal-radio-row"><input type="radio" name="bg" data-bind="bg" data-v="white" ${S.bg === "white" ? "checked" : ""}> Blanc (texte noir)</label>
      <label class="cpal-radio-row"><input type="radio" name="bg" data-bind="bg" data-v="black" ${S.bg === "black" ? "checked" : ""}> Noir (texte blanc)</label></div>
    <p class="hint">S'applique à toute la vidéo : pages, photos, fondus ${S.bg === "black" ? "depuis et vers le noir" : "depuis et vers le blanc"}. Les fenêtres de l'application ne changent pas.</p>
    <div class="segmented" role="radiogroup" aria-label="D'où viennent les titres et l'auteur ?">
      <label class="cpal-radio-row"><input type="radio" name="mode" data-bind="mode" data-v="lr" ${S.mode === "lr" ? "checked" : ""}> Titres et auteur de Lightroom</label>
      <label class="cpal-radio-row"><input type="radio" name="mode" data-bind="mode" data-v="manual" ${S.mode === "manual" ? "checked" : ""}> Saisir moi-même</label></div>
    ${S.mode === "manual" ? `<p class="hint">Les titres de Lightroom sont mis de côté. Saisissez le titre de chaque photo dans la carte Photos.</p>` : ""}
    <h3 style="font-size:1rem;font-weight:600">Page titre</h3>
    <div class="field-row"><label class="field-label" for="dt">Titre du diaporama</label><input class="cpal-input" id="dt" data-bind="title" value="${esc(S.title)}" placeholder="Titre du diaporama"></div>
    <div class="field-row"><label class="field-label" for="da">Auteur du diaporama</label><input class="cpal-input" id="da" data-bind="author" value="${esc(S.author)}" placeholder="Nom de l'auteur">
      <span class="hint">Il apparaît seulement sur la page titre, pas sur les photos.</span></div>
    ${note}
    <div class="field-row"><label class="field-label" for="ds">Sous-titre (facultatif)</label><input class="cpal-input" id="ds" data-bind="subtitle" value="${esc(S.subtitle)}" placeholder="Par exemple : Automne 2026"></div>
    <h3 style="font-size:1rem;font-weight:600">Titre des photos</h3>
    <div class="segmented" role="radiogroup" aria-label="Afficher le titre sur chaque photo ?">
      <label class="cpal-radio-row"><input type="radio" name="showT" data-bind="showTitles" data-v="1" ${S.showTitles ? "checked" : ""}> Afficher</label>
      <label class="cpal-radio-row"><input type="radio" name="showT" data-bind="showTitles" data-v="0" ${S.showTitles ? "" : "checked"}> Ne pas afficher</label></div>
    ${S.showTitles ? `<fieldset style="border:0;padding:0;margin:0"><legend class="field-label" style="margin-bottom:6px">Dans quel coin ?</legend><div class="corner-pick">
      ${[["tl", "Haut gauche"], ["tr", "Haut droite"], ["bl", "Bas gauche"], ["br", "Bas droite"]].map(([v, l]) => `<label class="corner-opt"><input type="radio" name="corner" data-bind="corner" data-v="${v}" ${S.corner === v ? "checked" : ""}><span class="frame" aria-hidden="true"><i class="${v}"></i></span>${l}</label>`).join("")}</div></fieldset>
      <p class="hint">Sur chaque photo, seul son titre s'affiche, en petit dans la marge, sans jamais toucher la photo. Une photo sans titre n'affiche rien.</p>` : ""}
    ${endSection()}
    <p class="hint">L'aperçu est dans la colonne de droite (onglets « Page titre », « Photo » et « Page de fin »).</p>`;
}

/* Section « Page de fin » de la carte 4 */
function endCreditHTML() {
  const cr = musicCredit();
  return cr
    ? `<p class="ok-line">${ic("check")} <span>Crédit musical : ${esc(cr)}</span></p>`
    : `<div class="notice">${ic("info")}<div><span>Pas de crédit musical : renseignez et confirmez la musique dans la carte Musique</span><button class="cpal-btn-secondary" data-act="gotoCard" data-id="3">Aller à la musique</button></div></div>`;
}
const endNoteHTML = () => endPage().on && !endPage().shown ? "La page de fin n'est pas affichée : ni texte ni crédit musical." : "";
function endSection() {
  const e = S.endOn;
  return `<h3 style="font-size:1rem;font-weight:600">Page de fin</h3>
    <label class="cpal-checkbox-row"><input type="checkbox" data-bind="endOn" ${e ? "checked" : ""}> Ajouter une page de fin</label>
    ${e ? `<div class="field-row"><label class="field-label" for="et">Texte de la page de fin</label>
      <textarea class="cpal-input cpal-textarea" id="et" rows="3" maxlength="${END_MAX}" data-bind="endText" aria-describedby="et-hint et-count" placeholder="Par exemple : Merci de votre attention">${esc(S.endText)}</textarea>
      <div class="end-meta"><span class="hint" id="et-hint">${END_LINES} lignes au plus. Facultatif.</span><span class="hint" id="et-count" data-end-count aria-hidden="true">${S.endText.length} / ${END_MAX}</span></div>
      <div class="author-chips" role="group" aria-label="Suggestions de texte pour la page de fin">${END_SUGGESTIONS.map((t) => `<button class="chip" type="button" data-act="endSuggest" data-v="${esc(t)}" aria-pressed="${S.endText.trim() === t}">${esc(t)}</button>`).join("")}</div></div>
      <div data-end-credit>${endCreditHTML()}</div>
      <p class="hint" data-end-note>${endNoteHTML()}</p>`
    : `<p class="hint">Sans page de fin, la vidéo se termine sur un écran ${S.bg === "black" ? "noir" : "blanc"} de ${OUTRO_BLANC} s.</p>`}`;
}

/* Récapitulatif : « « Merci de votre attention » · crédit musical » ou « aucune » */
function endSummary() {
  const e = endPage();
  if (!e.shown) return "aucune";
  return [e.text ? `« ${e.text.replace(/\s*\n\s*/g, " / ")} »` : "", e.credit ? "crédit musical" : ""].filter(Boolean).join(" · ");
}

function bodyVideo() {
  const r = S.render, pv = S.preview, c = checks().filter((x) => !x.soft && x.state === "missing");
  const w = W(), e = (r.state === "running");
  let html = "";
  if (r.state === "running") {
    html = `<p>Création de la vidéo en cours. Vous pouvez continuer à consulter vos choix, sans les modifier.</p>
      <div class="progress-bar" role="progressbar" aria-label="Création de la vidéo" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(r.pct)}" id="rbar"><div class="progress-fill" id="rfill" style="width:${r.pct}%"></div></div>
      <div class="row" style="justify-content:space-between"><span id="rtxt">${Math.round(r.pct)} % · temps restant : environ ${fmt((100 - r.pct) * 1.8)}</span><button class="cpal-btn-secondary is-danger" data-act="cancel">Annuler</button></div>`;
  } else if (r.state === "done") {
    const s = stats();
    html = `<div class="done-box" role="status"><strong>${ic("check")} Votre vidéo est prête</strong><span>${esc(r.name)}</span><span class="hint">${esc(videosPath())} · ${fmt(s.total)} · 186 Mo</span></div>
      <div class="row"><button class="cpal-btn" data-act="playVideo" data-autofocus>${ic("play", 16)} Lire</button><button class="cpal-btn-secondary" data-act="reveal">Afficher dans ${w.fm}</button><button class="link-btn" data-act="create">Créer une autre version…</button></div>`;
  } else {
    if (r.state === "cancelled") html += `<div class="notice" role="status">${ic("info")}<div>Création annulée. Aucun fichier n'a été laissé.</div></div>`;
    html += `<p>Vous pouvez d'abord vérifier le résultat avec un aperçu rapide (facultatif), puis créer la vidéo.</p>`;
    html += `<div class="facts"><span>Fond : <b>${fond()}</b></span><span>Page de fin : <b>${esc(endSummary())}</b></span></div>`;
    if (c.length) html += `<div class="notice is-warning">${ic("alert")}<div>Avant de créer la vidéo : ${c.map((x) => x.action ? x.action.toLowerCase() : x.label).join(" ; ")}.</div></div>`;
    if (pv.state === "running") html += `<div class="progress-bar" role="progressbar" aria-label="Aperçu en préparation" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(pv.pct)}"><div class="progress-fill" id="pfill" style="width:${pv.pct}%"></div></div><span class="hint" id="ptxt">Préparation de l'aperçu… ${Math.round(pv.pct)} %</span>`;
    if (pv.state === "ready") html += `<div class="ok-line">${ic("check")} Aperçu prêt <button class="cpal-btn-secondary" data-act="playPreview">${ic("play", 16)} Lire l'aperçu</button></div>`;
    html += `<div class="row"><button class="cpal-btn-secondary" data-act="preview" ${pv.state === "running" ? "disabled" : ""}>Aperçu 540p</button><button class="cpal-btn" data-act="create" ${e ? "disabled" : ""}>Créer la vidéo…</button></div>`;
  }
  return html;
}

/* ── Colonne « Votre diaporama » ── */
function stageHTML(tab, p) {
  if (tab === "title") {
    const t = S.title.trim(), a = S.author.trim(), st = S.subtitle.trim();
    return `<div class="stage-title"><div class="t${t ? "" : " empty"}">${esc(t || "Titre du diaporama")}</div><div class="rule"></div><div class="a${a ? "" : " empty"}">${esc(a || "Auteur à saisir")}</div>${st ? `<div class="s">${esc(st)}</div>` : ""}</div>`;
  }
  if (tab === "end") {
    const e = endPage();
    if (!e.shown) return `<div class="stage-title"><div class="s empty">Pas de page de fin</div></div>`;
    return `<div class="stage-title">${e.text ? `<div class="e">${esc(e.text)}</div>` : ""}${e.text && e.credit ? `<div class="rule"></div>` : ""}${e.credit ? `<div class="c">Musique : ${esc(e.credit)}</div>` : ""}</div>`;
  }
  if (!p) return `<div class="stage-title"><div class="s empty">Aucune photo à afficher</div></div>`;
  const t = titreDe(p).trim();
  return `<div class="stage-photo"><div class="pic" style="--ar:${p.w}/${p.h}">${artHTML(p)}</div>${S.showTitles && t ? `<span class="ptitle ${S.corner}">${esc(t)}</span>` : ""}</div>`;
}

function primaryState() {
  const r = S.render;
  if (r.state === "running") return { label: "Création en cours…", act: "gotoCard", id: 5 };
  const missing = checks().find((x) => !x.soft && x.action);
  if (missing) return { label: missing.action, act: "gotoCard", id: missing.card };
  if (r.state === "done") return { label: "Lire la vidéo", act: "playVideo" };
  return { label: "Créer la vidéo…", act: "create" };
}

const STAGE_TABS = [["title", "Page titre"], ["photo", "Photo"], ["end", "Page de fin"]];
function renderSide() {
  const c = checks(), miss = c.filter((x) => !x.soft && x.state === "missing").length, s = stats();
  const pr = primaryState(), n = S.photos.length;
  S.previewIdx = Math.min(Math.max(S.previewIdx, 0), Math.max(n - 1, 0));
  const p = S.photos[S.previewIdx], tab = S.stageTab;
  $("#side").innerHTML = `<div class="side-head"><h2>Votre diaporama</h2>${miss ? `<span class="pill is-warn">${miss === 1 ? "1 élément manquant" : miss + " éléments manquants"}</span>` : `<span class="pill is-ok">${ic("check", 14)} Prêt à générer</span>`}</div>
    <div class="stage-tabs" role="tablist" aria-label="Aperçu">${STAGE_TABS.map(([v, l]) => `<button role="tab" id="stab-${v}" aria-selected="${tab === v}" aria-controls="stage-panel" tabindex="${tab === v ? 0 : -1}" data-act="stageTab" data-v="${v}">${l}</button>`).join("")}</div>
    <div class="${stageCls()}" id="stage-panel" role="tabpanel" aria-labelledby="stab-${tab}" aria-label="Aperçu de ${{ title: "la page titre", photo: "la photo", end: "la page de fin" }[tab]}">${stageHTML(tab, p)}</div>
    <div class="stage-caption">${tab === "photo"
      ? `<span>${p && !titreDe(p).trim() ? "Cette photo n'a pas de titre : rien n'est affiché." : S.showTitles ? "Titre dans la marge, sans fond, jamais sur la photo." : "Titres masqués."}</span><span class="pager"><button data-act="pager" data-v="-1" aria-label="Photo précédente" ${S.previewIdx <= 0 ? "disabled" : ""}>${ic("left", 16)}</button><span aria-live="off">${n ? S.previewIdx + 1 : 0} / ${n}</span><button data-act="pager" data-v="1" aria-label="Photo suivante" ${S.previewIdx >= n - 1 ? "disabled" : ""}>${ic("right", 16)}</button></span>`
      : tab === "end" ? `<span>${endPage().shown ? "Texte choisi, puis crédit de la musique s'il est confirmé." : !S.endOn ? `Page de fin désactivée : la vidéo se termine sur un ${fond()}.` : "Rien à afficher : ajoutez un texte ou confirmez la musique."}</span>`
      : `<span>La page titre porte le titre et l'auteur du diaporama.</span>`}</div>
    <p class="duration-line">${S.music && !s.tooShort ? `Durée de la vidéo : <b>${fmt(s.total)}</b> · ${plural(n, "photo", "photos")}` : "Durée de la vidéo : à calculer avec la musique"}</p>
    <ul class="checklist" aria-label="Ce qu'il reste à faire">${c.map((x) => `<li class="${x.state}"><button data-act="${x.act || "gotoCard"}" data-id="${x.card}"${x.act ? ` aria-label="${esc(x.label + " : " + x.detail + (x.act === "showSuggested" ? ". Afficher les titres suggérés" : ". Afficher les photos sans titre"))}"` : ""}><span class="ic" aria-hidden="true">${ic(x.state === "ok" ? "check" : x.state === "warn" ? "alert" : "dot")}</span><span class="lbl"><span>${x.label}</span><small>${esc(x.detail)}</small></span></button></li>`).join("")}</ul>
    <div class="side-foot"><button class="cpal-btn lg block" data-act="primary">${esc(pr.label)}</button></div>`;
}

/* ── Panneau de scénarios (prototype seulement) ── */
const SCENARIOS = [
  ["Accueil", [["home", "Accueil"], ["preset-absent", "Paramètre absent"], ["preset-installed", "Paramètre installé"], ["preset-update", "Paramètre à mettre à jour"]]],
  ["Dossier d'images", [["nouveau", "Aucun dossier"], ["base", "Dossier chargé"], ["vide", "Dossier vide"], ["ignores", "Fichiers ignorés"], ["hors", "Hors séquence"]]],
  ["Photos, page titre et page de fin", [["auteurs", "Plusieurs auteurs"], ["aucun-auteur", "Aucun auteur"], ["sans-titre", "Photos sans titre"], ["fin-credit", "Page de fin avec crédit"], ["fin-sans-credit", "Page de fin sans crédit (musique sans étiquettes)"], ["sans-fin", "Sans page de fin"], ["fond-noir", "Fond noir"]]],
  ["Musique", [["sans-musique", "Aucune musique"], ["trop-courte", "Musique trop courte"]]],
  ["Mises à jour", [["maj-question", "Question du premier lancement"], ["maj-stable", "Mise à jour disponible"], ["maj-beta", "Bêta disponible"], ["maj-install", "Installation en cours"], ["maj-pret", "Prêt à redémarrer"]]],
  ["Vidéo", [["rendu", "Rendu en cours"], ["annule", "Annulé"], ["termine", "Terminé"]]],
];
let protoOpen = false;
function renderProto() {
  const el = $("#proto");
  el.innerHTML = `<button class="proto-toggle" data-proto="toggle" aria-expanded="${protoOpen}" aria-controls="proto-body">${ic("gear", 16)} Scénarios (prototype) <span style="margin-left:auto">${protoOpen ? "Réduire" : "Ouvrir"}</span></button>
    <div class="proto-body" id="proto-body" ${protoOpen ? "" : "hidden"}>
      <small>Hors application : sert seulement à passer d'un état à l'autre.</small>
      ${SCENARIOS.map(([g, items]) => `<div><h3>${g}</h3><div class="btns">${items.map(([id, l]) => `<button class="sc" data-proto="sc" data-id="${id}" aria-pressed="${S.scenario === id}">${l}</button>`).join("")}</div></div>`).join("")}
      <div><h3>Système</h3><div class="btns"><button class="sc" data-proto="os" data-v="mac" aria-pressed="${S.os === "mac"}">Mac</button><button class="sc" data-proto="os" data-v="win" aria-pressed="${S.os === "win"}">Windows</button></div></div>
      <div><h3>Autres</h3><label><input type="checkbox" data-proto="banner" ${S.macBanner ? "checked" : ""}> Bandeau macOS (Mac seulement)</label>
        <label><input type="checkbox" data-proto="large" ${S.large ? "checked" : ""}> Taille de texte agrandie</label></div></div>`;
}

/* ═══ 6. ACTIONS ═════════════════════════════════════════════════════════════ */

function resetProject() {
  S.projectName = ""; S.folder = null; S.photos = []; S.sort = "dossier"; S.reread = false; S.filter = "all"; S.filterIds = new Set();
  S.music = null; S.musicOk = false; stopPlay(); S.mode = "lr";
  S.title = ""; S.subtitle = ""; S.author = ""; S.authorConfirmed = true; S.endOn = true; S.endText = END_DEFAULT; S.bg = "white";
  S.render = { state: "idle", pct: 0, name: "" }; S.preview = { state: "idle", pct: 0 };
  S.stageTab = "title"; S.previewIdx = 0; S.openCard = 1;
}

function loadFolder(id) {
  const d = DOSSIERS.find((x) => x.id === id);
  S.folder = { id, name: d.name, ignored: d.ignored };
  S.projectName = d.name; S.photos = makePhotos(d.n).concat(makeHors(d.hors));
  S.sort = "dossier"; S.reread = false; S.filter = "all"; S.filterIds = new Set(); S.mode = "lr"; S.stageTab = "title";
  S.render = { state: "idle", pct: 0, name: "" }; S.preview = { state: "idle", pct: 0 };
  presentationParDefaut();
  S.previewIdx = Math.max(0, S.photos.findIndex((p) => p.lrTitle.trim()));
  S.screen = "app";
  if (d.n) { const i = RECENTS.findIndex((r) => r.id === id); if (i >= 0) RECENTS.splice(i, 1); RECENTS.unshift({ id, name: d.name, info: `${plural(d.n, "photo", "photos")} · modifié aujourd'hui` }); }
  announce(d.n ? `Dossier ${d.name} : ${plural(d.n, "photo", "photos")}.` : "Dossier vide.");
}

function setOpen(n, focus) {
  S.openCard = n; renderCards(); renderSide();
  if (focus && n) $(`#cardh-${n}`).focus();
  if (n) { const h = $(`#cardh-${n}`); if (h) h.scrollIntoView({ block: "nearest", behavior: reduceMotion() ? "auto" : "smooth" }); }
}

function movePhoto(id, targetId, after) {
  if (S.filter !== "all") return;
  const from = S.photos.findIndex((p) => p.id === id);
  if (from < 0 || id === targetId) return;
  const [p] = S.photos.splice(from, 1);
  let to = S.photos.findIndex((x) => x.id === targetId);
  if (after) to++;
  S.photos.splice(to, 0, p);
  S.sort = "perso";
  keepFocus(() => { renderCards(); renderSide(); });
  announce(`Photo déplacée en position ${S.photos.indexOf(p) + 1} sur ${S.photos.length}.`);
}

function applySort(v) {
  const ph = S.photos;
  if (v === "dossier") ph.sort(ordreDossier);
  else if (v === "date") ph.sort((a, b) => a.date - b.date);
  else if (v === "nom") ph.sort((a, b) => a.fileName.localeCompare(b.fileName, "fr", { numeric: true }));
  else if (v === "alea") { const r = rng(Date.now() & 0xffff); for (let i = ph.length - 1; i > 0; i--) { const j = Math.floor(r() * (i + 1)); [ph[i], ph[j]] = [ph[j], ph[i]]; } }
  S.sort = v;
  keepFocus(() => { renderCards(); renderSide(); });
  announce("Photos triées : " + { dossier: "ordre du dossier", date: "date de prise de vue", nom: "nom du fichier", alea: "ordre aléatoire" }[v] + ".");
}

/* Lecture fictive de la musique */
let playTimer = null;
function stopPlay() { clearInterval(playTimer); playTimer = null; S.playing = false; }
function togglePlay() {
  if (S.playing) { stopPlay(); } else {
    S.playing = true;
    playTimer = setInterval(() => { S.playPos += 0.5; if (S.playPos >= S.music.dur) { S.playPos = 0; stopPlay(); renderCards(); return; } updatePlay(); }, 500);
  }
  keepFocus(renderCards);
}
function updatePlay() {
  const t = $("#ptime"); if (!t || !S.music) return;
  t.textContent = `${fmt(S.playPos)} / ${fmt(S.music.dur)}`;
  const bars = $$("#wave .bar"), k = Math.floor(bars.length * S.playPos / S.music.dur);
  bars.forEach((b, i) => b.classList.toggle("on", i < k));
}

/* Progression fictive (aperçu et création) */
let ticker = null;
function startTicker() { if (!ticker) ticker = setInterval(tick, 300); }
function tick() {
  const r = S.render, pv = S.preview;
  if (pv.state === "running") {
    pv.pct = Math.min(100, pv.pct + 8);
    if (pv.pct >= 100) { pv.state = "ready"; announce("Aperçu prêt."); if (S.openCard === 5) keepFocus(renderCards); }
    else { const f = $("#pfill"), t = $("#ptxt"); if (f) { f.style.width = pv.pct + "%"; t.textContent = `Préparation de l'aperçu… ${Math.round(pv.pct)} %`; } }
  }
  if (r.state === "running") {
    r.pct = Math.min(100, r.pct + 2);
    if (r.pct >= 100) { r.state = "done"; announce("Votre vidéo est prête."); if (S.screen === "app") { S.openCard = 5; keepFocus(() => { renderCards(); renderSide(); }); } }
    else {
      const f = $("#rfill"), t = $("#rtxt"), b = $("#rbar");
      if (f) { f.style.width = r.pct + "%"; b.setAttribute("aria-valuenow", Math.round(r.pct)); t.textContent = `${Math.round(r.pct)} % · temps restant : environ ${fmt((100 - r.pct) * 1.8)}`; }
      const sum = $('[data-sum="5"]'); if (sum) sum.textContent = `Création en cours : ${Math.round(r.pct)} %`;
    }
  }
  if (pv.state !== "running" && r.state !== "running") { clearInterval(ticker); ticker = null; }
}

/* Fenêtres simulées */
function openFolderDialog() {
  const liste = DOSSIERS.filter((d) => !d.cache);
  openModal({
    title: "Choisir le dossier d'images",
    body: `<p class="crumbs">Images › CPAL Diaporama</p>
      <ul class="pick-list" role="radiogroup" aria-label="Dossiers disponibles">${liste.map((d, i) => `<li><label class="pick-row">${ic("folder")}<input type="radio" name="fd" value="${d.id}" ${i === 0 ? "checked data-autofocus" : ""}><span class="info"><strong style="font-weight:600">${esc(d.name)}</strong><small>${esc(d.note)}</small></span></label></li>`).join("")}</ul>
      <p class="hint">Fenêtre simulée : dans l'application, c'est la fenêtre de choix de dossier de votre ordinateur.</p>`,
    foot: `<button class="cpal-btn-secondary" data-close>Annuler</button><button class="cpal-btn" id="ok">Choisir ce dossier</button>`,
    onMount: (el, close) => $("#ok", el).addEventListener("click", () => {
      const id = $('input[name="fd"]:checked', el).value; closeModal(true); loadFolder(id); S.openCard = 1; render(); $("#cardh-1").focus();
    }),
  });
}
function openMusicDialog() {
  const liste = MUSIQUES.filter((m) => !m.cache);
  openModal({
    title: "Choisir une musique",
    body: `<p class="crumbs">Musique › Mes morceaux</p>
      <ul class="pick-list" role="radiogroup" aria-label="Fichiers de musique">${liste.map((m, i) => `<li><label class="pick-row">${ic("music")}<input type="radio" name="mu" value="${m.id}" ${i === 0 ? "checked data-autofocus" : ""}><span class="info"><strong style="font-weight:600">${esc(m.file)}</strong><small>${esc(m.note)}</small></span></label></li>`).join("")}</ul>`,
    foot: `<button class="cpal-btn-secondary" data-close>Annuler</button><button class="cpal-btn" id="ok">Choisir ce fichier</button>`,
    onMount: (el) => $("#ok", el).addEventListener("click", () => { setMusic($('input[name="mu"]:checked', el).value); closeModal(true); render(); $("#cardh-3").focus(); }),
  });
}
function setMusic(id) { S.music = { ...MUSIQUES.find((m) => m.id === id) }; S.musicOk = false; S.playPos = 0; stopPlay(); announce(`Musique choisie : ${S.music.file}.`); }

function openSaveDialog() {
  const w = W(), base = (S.title.trim() || "Diaporama").replace(/[\\/:*?"<>|]/g, "");
  openModal({
    title: "Créer la vidéo",
    body: `<div class="field-row"><label class="field-label" for="sv-name">Nom de la vidéo</label><div class="row" style="flex-wrap:nowrap"><input class="cpal-input" id="sv-name" value="${esc(base)}" style="max-width:none" data-autofocus><span class="hint">.mp4</span></div>
      <span class="status-text" id="sv-err" role="alert" style="color:var(--danger);font-size:.875rem" hidden></span></div>
      <div class="field-row"><span class="field-label">Enregistrer dans</span><div class="selection-box">${ic("folder")}<div class="selection-info"><span class="selection-name">${w.videos}</span><span class="selection-path">${esc(videosPath())}</span></div><button class="cpal-btn-secondary" data-act="fakeChange">Changer…</button></div></div>
      <p class="hint">Fenêtre simulée : dans l'application, c'est la fenêtre d'enregistrement de votre ordinateur, ouverte à chaque fois.</p>`,
    foot: `<button class="cpal-btn-secondary" data-close>Annuler</button><button class="cpal-btn" id="ok">Enregistrer</button>`,
    onMount: (el) => {
      const inp = $("#sv-name", el), err = $("#sv-err", el);
      $('[data-act="fakeChange"]', el).addEventListener("click", () => toast("Ici s'ouvrirait la fenêtre de choix du dossier."));
      const verif = () => { const v = inp.value.trim(); let m = ""; if (!v) m = "Donnez un nom à la vidéo."; else if (/[\\/:*?"<>|]/.test(v)) m = 'Le nom ne peut pas contenir ces caractères : \\ / : * ? " < > |'; err.hidden = !m; err.textContent = m; return !m; };
      inp.addEventListener("input", verif);
      inp.addEventListener("keydown", (e) => { if (e.key === "Enter") $("#ok", el).click(); });
      $("#ok", el).addEventListener("click", () => { if (!verif()) { inp.focus(); return; } closeModal(true); startRender(inp.value.trim() + ".mp4"); });
    },
  });
}
function startRender(name) {
  S.render = { state: "running", pct: 0, name }; S.openCard = 5; startTicker(); render(); $("#cardh-5").focus(); announce("Création de la vidéo commencée.");
}

function openPlayer(titre, legende) {
  const items = [{ t: "title" }, ...S.photos.slice(0, 6).map((p) => ({ t: "photo", p })), ...(endPage().shown ? [{ t: "end" }] : [])];
  let k = 0, timer;
  openModal({
    title: titre, wide: true, cls: "player",
    body: `<div class="${stageCls()}" id="pl-stage">${stageHTML("title")}</div><p class="hint">${esc(legende)}</p>`,
    foot: `<button class="cpal-btn" data-close data-autofocus>Fermer</button>`,
    onMount: (el) => { timer = setInterval(() => { k = (k + 1) % items.length; $("#pl-stage", el).innerHTML = stageHTML(items[k].t, items[k].p); }, 1800); },
    onClose: () => clearInterval(timer),
  });
}

/* Paramètres : auteur par défaut (l'emporte sur l'auteur des photos), vérification du son */
let auteurDefaut = "";
function openSettings() {
  openModal({
    title: "Paramètres",
    body: `<div class="field-row"><label class="field-label" for="default-author">Auteur par défaut</label><input class="cpal-input" id="default-author" value="${esc(auteurDefaut)}" placeholder="Nom de l'auteur" data-autofocus>
      <span class="hint">Proposé pour chaque nouveau diaporama, à la place de l'auteur trouvé dans les photos. Vous pouvez le changer dans chaque diaporama. Laissez vide pour utiliser l'auteur des photos.</span></div>
      <h3 class="field-label">Niveau sonore</h3>
      <p class="hint">Le volume de chaque vidéo est ajusté automatiquement au niveau du club. Pour contrôler des vidéos déjà produites :</p>
      <div class="row"><button class="cpal-btn-secondary" data-sound>Vérifier le son de vidéos…</button></div>`,
    foot: `<button class="cpal-btn" data-close>Fermer</button>`,
    onMount: (el) => {
      $("#default-author", el).addEventListener("input", (e) => { auteurDefaut = e.target.value.trim(); });
      $("[data-sound]", el).addEventListener("click", () => toast("Dans l'application, une fenêtre de choix de vidéos s'ouvrirait."));
    },
  });
}

function openAbout() {
  const pv = { absent: "non installé", installed: S.presetNote === "maj" ? PRESET_NEW : PRESET_VER, update: `${PRESET_VER} (${PRESET_NEW} disponible)` }[S.preset];
  openModal({
    title: "À propos de CPAL Diaporama",
    body: `<dl class="about-grid"><dt>Application</dt><dd>${APP_VER}</dd><dt>Paramètre d'export</dt><dd>${pv}</dd></dl>
      <div class="row"><button class="cpal-btn-secondary" data-check-upd>Vérifier les mises à jour</button><button class="cpal-btn-secondary" data-act="fakeLogs">Ouvrir les journaux</button><button class="cpal-btn-secondary" data-act="fakeCache">Vider le cache</button></div>
      <h3 class="field-label" id="maj-h">Mises à jour</h3>
      <div class="segmented" role="radiogroup" aria-labelledby="maj-h">${[["off", "Désactivées"], ["stable", "Stables"], ["beta", "Bêtas"]].map(([m, l]) => `<label class="cpal-radio-row ${S.upd.mode === m ? "is-on" : ""}"><input type="radio" name="maj" data-maj="${m}" ${S.upd.mode === m ? "checked" : ""}> ${l}</label>`).join("")}</div>
      <p class="notice is-warning" role="note" data-maj-warn ${S.upd.mode === "beta" ? "" : "hidden"}>Les bêtas sont des versions d'essai : elles peuvent contenir des erreurs. Une bêta n'est jamais remplacée par une version plus ancienne.</p>
      <p class="hint">Avec « Stables » ou « Bêtas », l'application vérifie au plus une fois par jour et demande toujours votre accord avant d'installer. « Vérifier les mises à jour » interroge GitHub tout de suite, quel que soit ce choix.</p>`,
    foot: `<button class="cpal-btn" data-close>Fermer</button>`,
    onMount: (el) => {
      $$("[data-maj]", el).forEach((r) => r.addEventListener("change", () => {
        S.upd.mode = r.dataset.maj; S.upd.offer = r.dataset.maj === "beta" ? { ...UPD_BETA } : null;
        $$(".segmented .cpal-radio-row", el).forEach((l) => l.classList.toggle("is-on", $("input", l) === r));
        $("[data-maj-warn]", el).hidden = S.upd.mode !== "beta";
        renderBanner(); announce(S.upd.mode === "beta" ? "Mises à jour : bêtas. Ce sont des versions d'essai qui peuvent contenir des erreurs." : S.upd.mode === "stable" ? "Mises à jour : versions stables." : "Mises à jour désactivées.");
      }));
      $("[data-check-upd]", el).addEventListener("click", () => {
        if (S.upd.offer) openUpdateConfirm(); else toast(`Aucune mise à jour : vous avez la version la plus récente (${APP_VER}).`); });
      $('[data-act="fakeLogs"]', el).addEventListener("click", () => toast(`Les journaux s'ouvriraient dans ${W().fm}.`));
      $('[data-act="fakeCache"]', el).addEventListener("click", () => toast("Cache vidé. Vos photos et vos projets n'ont pas été touchés."));
    },
  });
}

/* Mises à jour : question du premier lancement (aucun choix présélectionné), confirmation, installation */
const UPD_STABLE = { v: "1.3.0", beta: false, notes: "Nouveautés :\n- Les titres suggérés sont plus précis.\n- Correction du son sur certains fichiers FLAC." };
const UPD_BETA = { v: "1.4.0-beta.1", beta: true, notes: "Version d'essai.\n- Nouvelle présentation des mises à jour.\n\nLes notes sont du texte brut : <b>aucune balise</b> n'est interprétée." };
function setUpdMode(mode) {
  S.upd.mode = mode;
  S.upd.offer = mode === "beta" ? { ...UPD_BETA } : mode === "stable" ? null : null;
  render();
  announce(mode === "off" ? "Mises à jour désactivées." : mode === "stable" ? "Mises à jour : versions stables." : "Mises à jour : versions stables et bêtas. Les bêtas sont des versions d'essai qui peuvent contenir des erreurs.");
}
function openUpdateQuestion() {
  openModal({
    title: "Vérifier les mises à jour une fois par jour ?",
    body: `<p>L'application peut regarder, au plus une fois par jour, si une nouvelle version existe : elle lit un petit fichier publié sur GitHub. Rien n'est téléchargé ni installé sans votre accord.</p>
      <p class="hint">Les versions bêtas sont des versions d'essai : elles peuvent contenir des erreurs. Vous pourrez changer ce choix dans « À propos ».</p>`,
    foot: `<button class="cpal-btn-secondary" data-autofocus data-mode="off">Non</button><button class="cpal-btn-secondary" data-mode="stable">Oui, versions stables</button><button class="cpal-btn-secondary" data-mode="beta">Oui, y compris les bêtas</button>`,
    onMount: (el) => $$("[data-mode]", el).forEach((b) => b.addEventListener("click", () => { closeModal(true); setUpdMode(b.dataset.mode); })),
  });
}
function openUpdateConfirm(etat) {
  const o = S.upd.offer; if (!o) return;
  const renderModal = () => openModal({
    title: etat === "pret" ? "Mise à jour installée" : "Mise à jour disponible",
    body: `<p><strong style="font-weight:600">Version ${esc(o.v)}</strong> ${o.beta ? '<span class="mini-pill is-warn">Bêta</span>' : ""} <span class="hint">(vous avez la version ${APP_VER})</span></p>` + (
      etat === "pret" ? `<p role="status">La mise à jour est installée. Redémarrez CPAL Diaporama pour l'utiliser.</p>`
      : etat === "install" ? `<div class="progress-bar" role="progressbar" aria-label="Téléchargement de la mise à jour" aria-valuemin="0" aria-valuemax="100" aria-valuenow="45"><div class="progress-fill" style="width:45%"></div></div><p class="hint">Téléchargement… 11 Mo sur 24 Mo</p>`
      : (o.beta ? `<p class="notice is-warning" role="note">Version d'essai : elle peut contenir des erreurs.</p>` : "") + `<h3 class="field-label">Nouveautés</h3><pre class="update-notes" tabindex="0" aria-label="Notes de la version">${esc(o.notes)}</pre>`),
    foot: etat === "pret" ? `<button class="cpal-btn-secondary" data-close>Plus tard</button><button class="cpal-btn" data-autofocus data-act="fakeRestart">Redémarrer maintenant</button>`
      : etat === "install" ? "" : `<button class="cpal-btn-secondary" data-skip>Ignorer cette version</button><button class="cpal-btn-secondary" data-close>Plus tard</button><button class="cpal-btn" data-autofocus data-install>Installer maintenant</button>`,
    onMount: (el, close) => {
      const sk = $("[data-skip]", el), ins = $("[data-install]", el), rs = $('[data-act="fakeRestart"]', el);
      if (sk) sk.addEventListener("click", () => { close(); S.upd.offer = null; render(); announce(`Version ${o.v} ignorée.`); });
      if (ins) ins.addEventListener("click", () => { closeModal(true); openUpdateConfirm("install"); setTimeout(() => { if (modal && $(".progress-bar", modal.el)) { closeModal(true); openUpdateConfirm("pret"); } }, 2500); });
      if (rs) rs.addEventListener("click", () => { closeModal(); toast("Dans l'application, CPAL Diaporama redémarrerait maintenant."); });
    },
  });
  renderModal();
  if (etat === "install") { const x = $(".popup-head .icon-btn", modal.el); if (x) x.hidden = true; }
}

function openPresetFileDialog() {
  const w = W();
  openModal({
    title: "Enregistrer le fichier du paramètre",
    body: `<p>Le fichier <strong style="font-weight:600">CPAL Diaporama.lrtemplate</strong> serait enregistré dans le dossier de votre choix (fenêtre d'enregistrement simulée).</p>
      <p>Ensuite, dans Lightroom Classic :</p>
      <ol class="steps-list"><li>Fichier › Exporter…</li><li>Clic droit sur « Paramètres prédéfinis de l'utilisateur » › Importer…</li><li>Choisissez le fichier enregistré.</li></ol>
      <p class="hint">Cette méthode sert si le bouton « Installer » ne fonctionne pas chez vous. Dossier proposé : ${esc(videosPath().replace(w.videos, "Documents"))}.</p>`,
    foot: `<button class="cpal-btn-secondary" data-close>Annuler</button><button class="cpal-btn" id="ok" data-autofocus>Enregistrer le fichier</button>`,
    onMount: (el) => $("#ok", el).addEventListener("click", () => { closeModal(); toast("Fichier enregistré dans Documents."); }),
  });
}

/* Clics : un seul écouteur, les boutons portent data-act */
const ACTIONS = {
  home() { S.screen = "home"; S.scenario = "home"; render(); },
  new() { resetProject(); S.screen = "app"; S.scenario = "nouveau"; render(); $("#cardh-1").focus(); },
  settings() { openSettings(); },
  about() { openAbout(); },
  updOpen() { openUpdateConfirm(); },
  toggle(el) { const n = +el.dataset.id; setOpen(S.openCard === n ? 0 : n); $(`#cardh-${n}`).focus(); },
  next(el) { setOpen(+el.dataset.id + 1, true); },
  gotoCard(el) { setOpen(+el.dataset.id, true); },
  pickFolder() { openFolderDialog(); },
  dropFolder() { loadFolder("automne"); S.openCard = 1; render(); toast("Dossier « Sortie d'automne » chargé."); },
  reread() {
    if (!S.reread) {
      S.reread = true;
      const n = makePhotos(1)[0]; n.id = "new1"; n.seq = 9500; n.fileName = "0043.jpg"; n.lrTitle = "Nouvelle photo d'automne"; n.isNew = true; n.hors = false; n.seed = 4242; n.pal = 2;
      S.photos.push(n); keepFocus(() => { renderCards(); renderSide(); });
      toast("Dossier relu : 1 nouvelle photo ajoutée à la fin et signalée. Vos titres modifiés sont conservés.");
    } else toast("Dossier relu : aucun changement.");
  },
  ignoreHors() { const k = S.photos.filter((p) => p.hors).length; S.photos = S.photos.filter((p) => !p.hors); presentationParDefautSiLr(); keepFocus(() => { renderCards(); renderSide(); }); toast(`${plural(k, "fichier ignoré", "fichiers ignorés")}.`); },
  remove(el) {
    const i = S.photos.findIndex((p) => p.id === el.dataset.id); if (i < 0) return;
    const [p] = S.photos.splice(i, 1);
    keepFocus(() => { renderCards(); renderSide(); });
    toast("Photo retirée du diaporama. Le fichier n'est pas supprimé.", { label: "Annuler", run: () => { S.photos.splice(i, 0, p); keepFocus(() => { renderCards(); renderSide(); }); announce("Photo remise."); } });
  },
  mv(el) {
    if (S.filter !== "all") return;
    const i = S.photos.findIndex((p) => p.id === el.dataset.id), d = +el.dataset.v, j = i + d;
    if (i < 0 || j < 0 || j >= S.photos.length) return;
    [S.photos[i], S.photos[j]] = [S.photos[j], S.photos[i]]; S.sort = "perso";
    keepFocus(() => { renderCards(); renderSide(); }); announce(`Photo déplacée en position ${j + 1} sur ${S.photos.length}.`);
  },
  resetOrder() { applySort("dossier"); },
  showUntitled() {
    S.filter = "untitled"; snapUntitled(); S.openCard = 2; renderCards(); renderSide(); focusFirstTitle();
    announce(`Filtre « Sans titre » : ${plural(S.filterIds.size, "photo", "photos")}.`);
  },
  showSuggested() {
    S.filter = "suggested"; snapSuggested(); S.openCard = 2; renderCards(); renderSide(); focusFirstTitle();
    announce(`Filtre « Titres suggérés » : ${plural(S.filterIds.size, "photo", "photos")}.`);
  },
  suggest() {
    let n = 0;
    S.photos.forEach((p) => { if (!titreDe(p).trim() && p.sug) { p.suggested = true; n++; } });
    keepFocus(() => { renderCards(); renderSide(); });
    const msg = n ? `${plural(n, "titre suggéré", "titres suggérés")} à partir des métadonnées de Lightroom ou des noms de fichiers. À vérifier.` : "Aucun titre n'a pu être suggéré : ces photos n'ont ni légende, ni mots-clés, ni lieu dans Lightroom, et leurs noms de fichiers ne disent rien (0001.jpg, IMG_1234…).";
    toast(msg); announce(msg);
  },
  acceptSuggested(el) {
    const p = S.photos.find((x) => x.id === el.dataset.id); if (!p || !p.suggested) return;
    p.suggested = false; p.lrTitle = p.sug; p.manual = p.sug;
    keepFocus(() => { renderCards(); renderSide(); }); announce("Titre validé.");
  },
  acceptAll() {
    const n = nbSuggeres();
    S.photos.forEach((p) => { if (p.suggested) { p.suggested = false; p.lrTitle = p.sug; p.manual = p.sug; } });
    keepFocus(() => { renderCards(); renderSide(); }); announce(`${plural(n, "titre validé", "titres validés")}.`);
  },
  forgetRecent(el) {
    const r = RECENTS.find((x) => x.id === el.dataset.id); if (!r) return;
    openModal({
      title: "Oublier ce projet ?",
      body: `<p>Vos titres, l'ordre et les réglages faits dans l'application pour « ${esc(r.name)} » seront perdus. Le dossier de photos n'est pas touché.</p>`,
      foot: `<button class="cpal-btn-secondary" data-close data-autofocus>Annuler</button><button class="cpal-btn" id="forget-ok">Oublier</button>`,
      onMount: (ov) => $("#forget-ok", ov).addEventListener("click", () => {
        closeModal(true);
        RECENTS.splice(RECENTS.indexOf(r), 1);
        render(); announce(`Projet retiré : ${r.name}.`);
        ($('[data-act="openRecent"]') || $('[data-act="new"]')).focus();
      }),
    });
  },
  showAll() {
    S.filter = "all"; renderCards(); renderSide();
    const r = $('input[data-bind="pfilter"][data-v="all"]'); if (r) r.focus();
    announce(`Toutes les photos : ${S.photos.length}.`);
  },
  refreshFilter() {
    snapUntitled(); renderCards(); renderSide(); focusFirstTitle();
    announce(S.filterIds.size ? `Liste actualisée : ${plural(S.filterIds.size, "photo sans titre", "photos sans titre")}.` : "Liste actualisée : toutes les photos ont un titre.");
  },
  pickMusic() { openMusicDialog(); },
  play() { togglePlay(); },
  chip(el) { S.author = el.dataset.v; S.authorConfirmed = true; S.stageTab = "title"; keepFocus(() => { renderCards(); renderSide(); }); },
  endSuggest(el) {
    S.endText = el.dataset.v; S.stageTab = "end";
    keepFocus(() => { renderCards(); renderSide(); }); announce(`Texte de la page de fin : ${S.endText}.`);
  },
  confirmAuthor() { S.authorConfirmed = true; keepFocus(() => { renderCards(); renderSide(); }); announce("Auteur confirmé."); },
  stageTab(el) { S.stageTab = el.dataset.v; keepFocus(renderSide); },
  pager(el) { S.previewIdx += +el.dataset.v; S.stageTab = "photo"; keepFocus(renderSide); },
  preview() { S.preview = { state: "running", pct: 0 }; startTicker(); keepFocus(renderCards); },
  playPreview() { openPlayer("Aperçu 540p", "Aperçu simulé : la vraie vidéo aura le son, les fondus et la même mise en page."); },
  create() { openSaveDialog(); },
  cancel() { S.render = { state: "cancelled", pct: 0, name: "" }; keepFocus(() => { renderCards(); renderSide(); }); announce("Création annulée. Aucun fichier n'a été laissé."); },
  playVideo() { openPlayer(S.render.name || "Votre vidéo", "Lecture simulée de la vidéo terminée."); },
  reveal() { toast(`Le dossier « ${W().videos} » s'ouvrirait dans ${W().fm}.`); },
  primary() {
    const p = primaryState();
    if (p.act === "gotoCard") setOpen(p.id, true); else ACTIONS[p.act]({ dataset: {} });
  },
  openRecent(el) { const id = el.dataset.id; loadFolder(id); S.scenario = "base"; S.music = S.music || { ...MUSIQUES[0] }; S.openCard = 1; render(); $("#cardh-1").focus(); },
  presetInstall() { S.presetNote = S.preset === "update" ? "maj" : ""; S.preset = "installed"; S.scenario = "preset-installed"; render(); announce("Paramètre installé. Redémarrez Lightroom Classic pour le voir."); },
  presetSave() { openPresetFileDialog(); },
};
function focusFirstTitle() {
  const i = $("#grid .tinput"); if (i) { i.focus(); return; }
  const b = $('[data-act="showAll"]'); if (b) b.focus();
}
function presentationParDefautSiLr() { if (S.mode === "lr") { const a = auteurs(); if (!a.some((x) => x.name === S.author)) presentationParDefaut(); } }

document.addEventListener("click", (e) => {
  const el = e.target.closest("[data-act]");
  if (el && !el.closest("#modal-root") && ACTIONS[el.dataset.act]) { ACTIONS[el.dataset.act](el); return; }
  const pr = e.target.closest("[data-proto]");
  if (pr) protoClick(pr);
});

/* Mises à jour en place pendant la saisie (le curseur reste dans le champ) */
function patchEnd() {
  const c = $("[data-end-count]"); if (c) c.textContent = `${S.endText.length} / ${END_MAX}`;
  const n = $("[data-end-note]"); if (n) n.textContent = endNoteHTML();
  $$('[data-act="endSuggest"]').forEach((b) => b.setAttribute("aria-pressed", String(S.endText.trim() === b.dataset.v)));
}
function patchTotals() { $$("[data-total]").forEach((x) => (x.textContent = fmt(stats().total))); }

/* Saisie : on met à jour l'état sans reconstruire la carte (le curseur reste en place) */
function onBind(el, type) {
  const b = el.dataset.bind;
  if (type === "input") {
    if (b === "ptitle") {
      const p = S.photos.find((x) => x.id === el.dataset.id); if (!p) return;
      const avant = !titreDe(p).trim();
      const etaitSuggere = p.suggested;
      if (p.suggested) { p.suggested = false; const tile0 = el.closest(".tile"); $(".tile-accept", tile0)?.remove(); $(".mini-pill.is-info", tile0)?.remove(); }
      if (S.mode === "lr") p.lrTitle = el.value; else p.manual = el.value;
      const apres = !titreDe(p).trim(), tile = el.closest(".tile");
      $("[data-notitle]", tile).hidden = !apres;
      const ad = $("[data-added]", tile); if (ad) ad.hidden = apres;
      if (etaitSuggere && avant === apres) updateFilterUI();
      if (avant !== apres) {
        updateFilterUI();
        announce(apres ? `Photo sans titre. ${nbSansTitre()} sans titre.` : `Titre ajouté. ${nbSansTitre() === 0 ? "Toutes les photos ont un titre." : plural(nbSansTitre(), "photo", "photos") + " sans titre."}`);
      }
      S.previewIdx = S.photos.indexOf(p); S.stageTab = "photo";
    } else if (b === "title") { S.title = el.value; S.stageTab = "title"; }
    else if (b === "subtitle") { S.subtitle = el.value; S.stageTab = "title"; }
    else if (b === "author") { S.author = el.value; S.authorConfirmed = true; S.stageTab = "title"; }
    else if (b === "musicTitle") S.music.title = el.value;
    else if (b === "musicArtist") S.music.artist = el.value;
    else if (b === "endText") {
      const avant = endPage().shown;
      const lignes = el.value.replace(/\r/g, "").split("\n");
      if (lignes.length > END_LINES) el.value = lignes.slice(0, END_LINES).join("\n");
      S.endText = el.value; S.stageTab = "end"; patchEnd();
      if (avant !== endPage().shown) announce(endPage().shown ? "Page de fin affichée." : "Page de fin non affichée : ni texte ni crédit musical.");
    }
    else return;
    patchSummaries(); patchTotals(); keepFocus(renderSide);
    return;
  }
  // type === "change"
  if (b === "sort") applySort(el.value);
  else if (b === "pfilter") ACTIONS[el.dataset.v === "untitled" ? "showUntitled" : el.dataset.v === "suggested" ? "showSuggested" : "showAll"]();
  else if (b === "musicOk") { S.musicOk = el.checked; patchTotals(); keepFocus(renderSide); announce(el.checked ? "Informations de la musique confirmées." : "Informations de la musique non confirmées : pas de crédit musical."); }
  else if (b === "bg") { S.bg = el.dataset.v; keepFocus(() => { renderCards(); renderSide(); }); announce(`Fond de la vidéo : ${fond()}.`); }
  else if (b === "endOn") { S.endOn = el.checked; S.stageTab = "end"; keepFocus(() => { renderCards(); renderSide(); }); announce(S.endOn ? "Page de fin ajoutée." : "Page de fin retirée."); }
  else if (b === "mode") { S.mode = el.dataset.v; presentationParDefaut(); snapFilter(); S.stageTab = "title"; keepFocus(() => { renderCards(); renderSide(); }); announce(S.mode === "lr" ? "Titres et auteur de Lightroom." : "Saisie manuelle des titres et de l'auteur."); }
  else if (b === "showTitles") { S.showTitles = el.dataset.v === "1"; S.stageTab = "photo"; keepFocus(() => { renderCards(); renderSide(); }); }
  else if (b === "corner") { S.corner = el.dataset.v; S.stageTab = "photo"; keepFocus(renderSide); }
}
document.addEventListener("input", (e) => e.target.dataset && e.target.dataset.bind && onBind(e.target, "input"));
document.addEventListener("change", (e) => e.target.dataset && e.target.dataset.bind && onBind(e.target, "change"));

/* Onglets de l'aperçu : flèches gauche / droite */
document.addEventListener("keydown", (e) => {
  const t = e.target.closest && e.target.closest('[role="tab"]');
  if (t && (e.key === "ArrowLeft" || e.key === "ArrowRight" || e.key === "Home" || e.key === "End")) {
    e.preventDefault();
    const ids = STAGE_TABS.map(([v]) => v), i = ids.indexOf(S.stageTab);
    S.stageTab = ids[e.key === "Home" ? 0 : e.key === "End" ? ids.length - 1 : (i + (e.key === "ArrowRight" ? 1 : -1) + ids.length) % ids.length];
    keepFocus(renderSide);
    $(`#stab-${S.stageTab}`).focus();
  }
});

/* Glisser-déposer : réordonner les photos, ou déposer un dossier (fictif) */
document.addEventListener("dragstart", (e) => {
  const th = e.target.closest && e.target.closest(".thumb[draggable]"); if (!th) return;
  S.dragId = th.dataset.id; e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", S.dragId);
  th.closest(".tile").classList.add("is-dragging");
});
const clearDrop = () => $$(".drop-before,.drop-after,.is-dragging,.is-over").forEach((x) => x.classList.remove("drop-before", "drop-after", "is-dragging", "is-over"));
document.addEventListener("dragover", (e) => {
  e.preventDefault(); // empêche le navigateur d'ouvrir le fichier déposé
  const tile = e.target.closest && e.target.closest(".tile");
  if (S.dragId && tile) {
    $$(".drop-before,.drop-after").forEach((x) => x.classList.remove("drop-before", "drop-after"));
    if (tile.dataset.id === S.dragId) return;
    const r = tile.getBoundingClientRect(); tile.classList.add(e.clientX > r.left + r.width / 2 ? "drop-after" : "drop-before");
  }
  const z = e.target.closest && e.target.closest(".dropzone"); if (z && !S.dragId) z.classList.add("is-over");
});
document.addEventListener("dragleave", (e) => { const z = e.target.closest && e.target.closest(".dropzone"); if (z) z.classList.remove("is-over"); });
document.addEventListener("drop", (e) => {
  e.preventDefault();
  if (S.dragId) {
    const tile = e.target.closest && e.target.closest(".tile");
    if (tile && tile.dataset.id !== S.dragId) { const r = tile.getBoundingClientRect(); const id = S.dragId; S.dragId = null; clearDrop(); movePhoto(id, tile.dataset.id, e.clientX > r.left + r.width / 2); return; }
  } else if (S.screen === "app" || S.screen === "home") { clearDrop(); ACTIONS.dropFolder(); return; }
  S.dragId = null; clearDrop();
});
document.addEventListener("dragend", () => { S.dragId = null; clearDrop(); });

/* ═══ 7. SCÉNARIOS ═══════════════════════════════════════════════════════════ */

function base() { resetProject(); loadFolder("automne"); S.music = { ...MUSIQUES[0] }; S.openCard = 1; S.screen = "app"; }

function scenario(id) {
  closeModal(true); stopPlay();
  clearInterval(ticker); ticker = null;
  S.scenario = id;
  switch (id) {
    case "home": S.screen = "home"; break;
    case "preset-absent": S.screen = "home"; S.preset = "absent"; S.presetNote = ""; break;
    case "preset-installed": S.screen = "home"; S.preset = "installed"; S.presetNote = ""; break;
    case "preset-update": S.screen = "home"; S.preset = "update"; S.presetNote = ""; break;
    case "nouveau": resetProject(); S.screen = "app"; break;
    case "base": base(); break;
    case "vide": base(); loadFolder("vide"); S.openCard = 1; break;
    case "ignores": base(); S.folder.ignored = 3; S.openCard = 1; break;
    case "hors": base(); S.photos = S.photos.concat(makeHors(2)); S.openCard = 1; break;
    case "auteurs": base(); [4, 15, 26, 33].forEach((i) => (S.photos[i].authorLr = AUTRES_AUTEURS[i])); presentationParDefaut(); S.openCard = 4; S.stageTab = "title"; break;
    case "aucun-auteur": base(); S.photos.forEach((p) => (p.authorLr = "")); presentationParDefaut(); S.openCard = 4; break;
    case "sans-titre": base(); S.photos.forEach((p, i) => { if (i % 3 !== 0) p.lrTitle = ""; }); S.openCard = 2; S.stageTab = "photo"; S.previewIdx = 1; break;
    case "fin-credit": base(); S.musicOk = true; S.openCard = 4; S.stageTab = "end"; break;
    case "fin-sans-credit": base(); S.music = { ...MUSIQUES.find((m) => m.id === "notag") }; S.musicOk = false; S.openCard = 4; S.stageTab = "end"; break;
    case "fond-noir": base(); S.bg = "black"; S.musicOk = true; S.openCard = 4; S.stageTab = "title"; break;
    case "sans-fin": base(); S.musicOk = true; S.endOn = false; S.openCard = 4; S.stageTab = "end"; break;
    case "sans-musique": base(); S.music = null; S.openCard = 3; break;
    case "trop-courte": resetProject(); loadFolder("grand"); S.music = { ...MUSIQUES.find((m) => m.id === "long7") }; S.openCard = 3; break;
    case "maj-question": S.screen = "home"; S.upd = { mode: "off", offer: null }; break;
    case "maj-stable": S.screen = "home"; S.upd = { mode: "stable", offer: { ...UPD_STABLE } }; break;
    case "maj-beta": S.screen = "home"; S.upd = { mode: "beta", offer: { ...UPD_BETA } }; break;
    case "maj-install": S.screen = "home"; S.upd = { mode: "beta", offer: { ...UPD_BETA } }; break;
    case "maj-pret": S.screen = "home"; S.upd = { mode: "stable", offer: { ...UPD_STABLE } }; break;
    case "rendu": base(); S.render = { state: "running", pct: 37, name: "Sortie d'automne.mp4" }; S.openCard = 5; startTicker(); break;
    case "annule": base(); S.render = { state: "cancelled", pct: 0, name: "" }; S.openCard = 5; break;
    case "termine": base(); S.render = { state: "done", pct: 100, name: "Sortie d'automne.mp4" }; S.openCard = 5; break;
  }
  if (S.render.state === "running" || S.preview.state === "running") startTicker();
  render();
  if (!id.startsWith("maj-")) S.upd = { mode: "off", offer: null };
  render();
  if (id === "maj-question") openUpdateQuestion();
  else if (id === "maj-stable" || id === "maj-beta") openUpdateConfirm();
  else if (id === "maj-install") openUpdateConfirm("install");
  else if (id === "maj-pret") openUpdateConfirm("pret");
  announce("Scénario affiché : " + SCENARIOS.flatMap(([, i]) => i).find(([k]) => k === id)[1] + ".");
}

function protoClick(el) {
  const a = el.dataset.proto;
  if (a === "toggle") { protoOpen = !protoOpen; renderProto(); $('[data-proto="toggle"]').focus(); return; }
  if (a === "sc") { scenario(el.dataset.id); $(`[data-proto="sc"][data-id="${el.dataset.id}"]`).focus(); }
  else if (a === "os") { S.os = el.dataset.v; if (S.os === "win") S.macBanner = false; render(); $(`[data-proto="os"][data-v="${S.os}"]`).focus(); }
  else if (a === "banner") { S.macBanner = el.checked; if (el.checked) S.os = "mac"; render(); $('[data-proto="banner"]').focus(); }
  else if (a === "large") { S.large = el.checked; render(); $('[data-proto="large"]').focus(); }
}

/* ═══ 8. DÉMARRAGE ═══════════════════════════════════════════════════════════ */
render();
// Raccourci pour les relecteurs : index.html#termine ouvre directement un scénario.
{ const id = location.hash.slice(1); if (SCENARIOS.some(([, items]) => items.some(([k]) => k === id))) scenario(id); }

})();
