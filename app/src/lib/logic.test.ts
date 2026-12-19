import { describe, expect, it } from "vitest";
import {
  lastCheckLabel,
  plainNotes,
  shouldAskUpdateMode,
  updatePercent,
  updatesEnabled,
  monotonePercent,
  applyOrder,
  authorsOf,
  blockingItems,
  checks,
  countAdded,
  countSuggested,
  countUntitled,
  defaultPresentation,
  endPageOf,
  endSummary,
  filterStatus,
  formatDuration,
  formatOneDecimal,
  includedPages,
  limitEndText,
  moveBefore,
  musicCredit,
  musicTooShortMessage,
  outroSeconds,
  presentationDefaults,
  preventionAnomalies,
  primaryAction,
  soundDetails,
  soundIsOk,
  sortedOrder,
  suggestedSnapshot,
  suggestedVideoName,
  suggestionMessage,
  swapNeighbour,
  timelineStats,
  untitledSnapshot,
  videoDuration,
  videoNameError,
  visibleTiles,
  warningItems,
} from "./logic";
import type { MusicInfo, PhotoView, Slideshow, SoundReport } from "./types";

function photo(n: number, over: Partial<PhotoView> = {}): PhotoView {
  const file = `${String(n).padStart(4, "0")}.jpg`;
  return {
    file,
    order: n,
    title: `Photo ${n}`,
    creator: "Hélène Tremblay",
    title_edited: false,
    title_suggested: false,
    excluded: false,
    is_new: false,
    non_srgb: false,
    out_of_sequence: false,
    width: 300,
    height: 200,
    taken_at: 1_760_000_000 + n,
    ...over,
  };
}

const photos = (n: number, over: (i: number) => Partial<PhotoView> = () => ({})) =>
  Array.from({ length: n }, (_, i) => photo(i + 1, over(i + 1)));

function music(audible: number, over: Partial<MusicInfo> = {}): MusicInfo {
  return {
    path: "/m/clair.mp3",
    file_name: "clair.mp3",
    duration_s: audible,
    audible_duration_s: audible,
    waveform: [],
    title: "Clair de lune",
    artist: "Claude Debussy",
    tags_confirmed: true,
    ...over,
  };
}

const show: Slideshow = { title: "Sortie d'automne", author: "Hélène Tremblay", subtitle: "" };

describe("monotonePercent", () => {
  it("ne recule jamais et reste dans 0..100", () => {
    expect(monotonePercent(40, 30)).toBe(40);
    expect(monotonePercent(40, 55)).toBe(55);
    expect(monotonePercent(40, 140)).toBe(100);
    expect(monotonePercent(40, Number.NaN)).toBe(40);
  });
});

describe("filtre « Toutes / Sans titre »", () => {
  const list = photos(10, (i) => (i % 3 === 0 ? { title: null } : i === 5 ? { title: "  " } : {}));

  it("compte les photos sans titre (titre vide ou blanc), sans les photos retirées", () => {
    expect(countUntitled(list)).toBe(4); // 3, 6, 9 et 5 (blanc)
    const withRemoved = list.map((p) => (p.file === "0003.jpg" ? { ...p, excluded: true } : p));
    expect(countUntitled(withRemoved)).toBe(3);
  });

  it("garde les numéros réels dans la vue filtrée", () => {
    const snap = untitledSnapshot(list);
    const tiles = visibleTiles(list, "untitled", snap);
    expect(tiles.map((t) => t.position)).toEqual([3, 5, 6, 9]);
    expect(visibleTiles(list, "all", snap)).toHaveLength(10);
  });

  it("les numéros ignorent les photos retirées", () => {
    const l = photos(4).map((p, i) => (i === 0 ? { ...p, excluded: true } : p));
    expect(visibleTiles(l, "all", new Set()).map((t) => t.position)).toEqual([1, 2, 3]);
  });

  it("une photo titrée reste visible jusqu'à « Actualiser la liste »", () => {
    const snap = untitledSnapshot(list);
    const edited = list.map((p) => (p.file === "0003.jpg" ? { ...p, title: "Ajouté" } : p));
    expect(visibleTiles(edited, "untitled", snap).map((t) => t.position)).toEqual([3, 5, 6, 9]);
    expect(countAdded(edited, snap)).toBe(1);
    const st = filterStatus(edited, "untitled", snap);
    expect(st.canRefresh).toBe(true);
    expect(st.untitled).toBe(3);
    // Après actualisation, l'instantané est recalculé.
    expect(visibleTiles(edited, "untitled", untitledSnapshot(edited)).map((t) => t.position)).toEqual([5, 6, 9]);
  });

  it("désactive « Sans titre » quand il n'y en a plus, sauf dans la vue filtrée", () => {
    const full = photos(3);
    expect(filterStatus(full, "all", new Set()).untitledDisabled).toBe(true);
    expect(filterStatus(full, "all", new Set()).text).toBe("Toutes les photos ont un titre");
    expect(filterStatus(full, "untitled", new Set()).untitledDisabled).toBe(false);
    expect(filterStatus(full, "untitled", new Set()).text).toContain("Réordonnancement disponible");
  });
});

describe("titres suggérés (D-41)", () => {
  const list = photos(6, (i) => (i === 2 || i === 4 ? { title: "Proposé", title_suggested: true } : i === 6 ? { title: null } : {}));

  it("compte et fige les titres suggérés des photos retenues", () => {
    expect(countSuggested(list)).toBe(2);
    expect(countSuggested(list.map((p) => (p.file === "0002.jpg" ? { ...p, excluded: true } : p)))).toBe(1);
    expect([...suggestedSnapshot(list)]).toEqual(["0002.jpg", "0004.jpg"]);
    expect(visibleTiles(list, "suggested", suggestedSnapshot(list)).map((t) => t.position)).toEqual([2, 4]);
  });

  it("le filtre se désactive quand il n'y en a plus, sauf s'il est actif", () => {
    expect(filterStatus(list, "all", new Set()).suggestedDisabled).toBe(false);
    expect(filterStatus(photos(3), "all", new Set()).suggestedDisabled).toBe(true);
    expect(filterStatus(photos(3), "suggested", new Set()).suggestedDisabled).toBe(false);
    expect(filterStatus(list, "all", new Set()).suggested).toBe(2);
  });

  it("une photo validée reste visible jusqu'à « Actualiser la liste »", () => {
    const snap = suggestedSnapshot(list);
    const validated = list.map((p) => (p.file === "0002.jpg" ? { ...p, title_suggested: false } : p));
    expect(visibleTiles(validated, "suggested", snap)).toHaveLength(2);
    expect(filterStatus(validated, "suggested", snap).canRefresh).toBe(true);
    expect(filterStatus(list, "suggested", snap).canRefresh).toBe(false);
  });

  it("annonce le résultat avec les bons accords", () => {
    expect(suggestionMessage(1)).toBe("1 titre suggéré à partir des métadonnées de Lightroom ou des noms de fichiers. À vérifier.");
    expect(suggestionMessage(12)).toBe("12 titres suggérés à partir des métadonnées de Lightroom ou des noms de fichiers. À vérifier.");
    expect(suggestionMessage(0)).toBe(
      "Aucun titre n'a pu être suggéré : ces photos n'ont ni légende, ni mots-clés, ni lieu dans Lightroom, et leurs noms de fichiers ne disent rien (0001.jpg, IMG_1234…).",
    );
  });

  it("donne un avertissement non bloquant dans la liste de contrôle D-33", () => {
    const base = { folderName: "Sortie", photos: list, music: music(100), slideshow: show, authorConfirmed: true };
    const c = checks(base);
    expect(blockingItems(c)).toHaveLength(0);
    expect(warningItems(c).map((w) => w.detail)).toEqual(["1 photo sans titre · 2 titres suggérés à vérifier"]);
    expect(primaryAction(c, "idle").kind).toBe("create");
    const only = checks({ ...base, photos: photos(4, (i) => (i === 1 ? { title_suggested: true } : {})) });
    expect(warningItems(only).map((w) => w.detail)).toEqual(["1 titre suggéré à vérifier"]);
    expect(only[1].shortcut).toBe("showSuggested");
    expect(checks({ ...base, photos: photos(3) })[1].state).toBe("ok");
  });
});

describe("éléments bloquants et avertissements (D-33)", () => {
  const base = { folderName: "Sortie d'automne", photos: photos(10), music: music(100), slideshow: show, authorConfirmed: true };

  it("tout est complet : rien ne bloque, bouton « Créer la vidéo… »", () => {
    const c = checks(base);
    expect(blockingItems(c)).toHaveLength(0);
    expect(primaryAction(c, "idle")).toEqual({ kind: "create", label: "Créer la vidéo…" });
    expect(primaryAction(c, "done").kind).toBe("playVideo");
    expect(primaryAction(c, "running")).toMatchObject({ kind: "goto", card: 5 });
  });

  it("des photos sans titre donnent seulement un avertissement", () => {
    const c = checks({ ...base, photos: photos(10, (i) => (i <= 2 ? { title: null } : {})) });
    expect(blockingItems(c)).toHaveLength(0);
    expect(warningItems(c).map((w) => w.detail)).toEqual(["2 photos sans titre"]);
    expect(primaryAction(c, "idle").kind).toBe("create");
    expect(c[1].shortcut).toBe("showUntitled");
  });

  it("un titre vide bloque et le bouton le dit", () => {
    const c = checks({ ...base, slideshow: { ...show, title: "  " } });
    expect(blockingItems(c).map((b) => b.detail)).toEqual(["Titre à saisir"]);
    expect(primaryAction(c, "idle")).toEqual({ kind: "goto", label: "Saisissez le titre du diaporama", card: 4 });
  });

  it("un auteur vide ou non confirmé bloque", () => {
    expect(primaryAction(checks({ ...base, slideshow: { ...show, author: "" } }), "idle").label).toBe(
      "Saisissez l'auteur du diaporama",
    );
    expect(primaryAction(checks({ ...base, authorConfirmed: false }), "idle").label).toBe(
      "Confirmez l'auteur du diaporama",
    );
  });

  it("sans dossier, sans musique, dossier vide, musique trop courte", () => {
    expect(primaryAction(checks({ ...base, folderName: null, photos: [] }), "idle").label).toBe(
      "Choisissez un dossier d'images",
    );
    expect(primaryAction(checks({ ...base, photos: [] }), "idle").label).toBe("Choisissez un autre dossier");
    expect(primaryAction(checks({ ...base, music: null }), "idle").label).toBe("Choisissez une musique");
    expect(primaryAction(checks({ ...base, music: music(30) }), "idle")).toEqual({
      kind: "goto",
      label: "Choisissez une musique plus longue",
      card: 3,
    });
  });

  it("le premier élément bloquant dans l'ordre des cartes l'emporte", () => {
    const c = checks({ ...base, music: null, slideshow: { ...show, title: "" } });
    expect(primaryAction(c, "idle")).toMatchObject({ card: 3 });
  });
});

describe("minimum de 4 s par photo (D-35) et message E4", () => {
  it("180 photos avec 7:00 : retirez 75 photos ou une musique d'au moins 12:00", () => {
    const s = timelineStats(180, music(420));
    expect(s.tooShort).toBe(true);
    expect(s.fit).toBe(105);
    expect(s.remove).toBe(75);
    expect(s.need).toBe(720);
    expect(musicTooShortMessage(s)).toBe(
      "Musique trop courte pour 180 photos : retirez 75 photos ou choisissez une musique d'au moins 12:00",
    );
  });

  it("exactement 4 s par photo suffit", () => {
    expect(timelineStats(75, music(300)).tooShort).toBe(false);
    expect(timelineStats(75, music(299.9)).tooShort).toBe(true);
  });

  it("sans musique ou sans photo, jamais « trop courte »", () => {
    expect(timelineStats(10, null).tooShort).toBe(false);
    expect(timelineStats(0, music(10)).tooShort).toBe(false);
  });
});

describe("durée de la vidéo", () => {
  it("10 s + musique audible + clôture (9 s avec page de fin, 2 s sinon)", () => {
    expect(videoDuration(300, true)).toBe(319);
    expect(videoDuration(300, false)).toBe(312);
    expect([outroSeconds(true), outroSeconds(false)]).toEqual([9, 2]);
    // Page de fin par défaut (texte « Merci de votre attention ») : 9 s, crédit ou non.
    expect(timelineStats(42, music(312)).total).toBe(331);
    expect(timelineStats(42, music(312, { tags_confirmed: false })).total).toBe(331);
    expect(timelineStats(42, null).total).toBe(0);
  });

  it("la page de fin sans texte dépend du crédit musical confirmé (titre ou artiste seul compte)", () => {
    const empty = { ...defaultPresentation(), end_page: { enabled: true, text: "  " } };
    expect(timelineStats(42, music(312), empty).total).toBe(331);
    expect(timelineStats(42, music(312, { tags_confirmed: false }), empty).total).toBe(324);
    expect(timelineStats(42, music(312, { artist: null }), empty).total).toBe(331);
    expect(timelineStats(42, music(312, { title: null, artist: null }), empty).total).toBe(324);
    const off = { ...defaultPresentation(), end_page: { enabled: false, text: "Fin" } };
    expect(timelineStats(42, music(312), off).total).toBe(324);
  });

  it("crédit musical : titre — artiste, l'un ou l'autre s'il est seul, rien sans confirmation", () => {
    expect(musicCredit(music(10))).toBe("Clair de lune — Claude Debussy");
    expect(musicCredit(music(10, { artist: null }))).toBe("Clair de lune");
    expect(musicCredit(music(10, { title: " ", artist: "Debussy" }))).toBe("Debussy");
    expect(musicCredit(music(10, { title: null, artist: null }))).toBe("");
    expect(musicCredit(music(10, { tags_confirmed: false }))).toBe("");
    expect(musicCredit(null)).toBe("");
  });

  it("page de fin : texte, crédit, rien, désactivée ; récapitulatif de la carte Vidéo", () => {
    const pres = (enabled: boolean, text: string) => ({ ...defaultPresentation(), end_page: { enabled, text } });
    const both = endPageOf(pres(true, " Merci \nà tous "), music(10));
    expect(both).toEqual({ on: true, text: "Merci \nà tous", credit: "Clair de lune — Claude Debussy", shown: true });
    expect(endSummary(both)).toBe("« Merci / à tous » · crédit musical");
    expect(endSummary(endPageOf(pres(true, ""), music(10)))).toBe("crédit musical");
    expect(endSummary(endPageOf(pres(true, "Fin"), null))).toBe("« Fin »");
    const nothing = endPageOf(pres(true, ""), music(10, { tags_confirmed: false }));
    expect(nothing).toMatchObject({ on: true, shown: false });
    expect(endSummary(nothing)).toBe("aucune");
    const off = endPageOf(pres(false, "Fin"), music(10));
    expect(off).toEqual({ on: false, text: "", credit: "", shown: false });
    expect(endSummary(off)).toBe("aucune");
    expect(includedPages(both)).toBe("page titre et page de fin comprises");
    expect(includedPages(off)).toBe("page titre comprise");
  });

  it("nouveau projet : fond blanc, page de fin activée ; le texte est borné à 3 lignes et 120 caractères", () => {
    expect(defaultPresentation()).toMatchObject({
      background: "white",
      end_page: { enabled: true, text: "Merci de votre attention" },
    });
    expect(limitEndText("a\nb\nc\nd")).toBe("a\nb\nc");
    expect(limitEndText("é".repeat(200))).toHaveLength(120);
  });

  it("formate les durées", () => {
    expect(formatDuration(720)).toBe("12:00");
    expect(formatDuration(65.4)).toBe("1:05");
    expect(formatDuration(3725)).toBe("1:02:05");
    expect(formatDuration(-3)).toBe("0:00");
  });
});

describe("ordre des photos", () => {
  const order = ["a", "b", "c", "d"];

  it("déplace avant ou après une cible", () => {
    expect(moveBefore(order, "a", "c", false)).toEqual(["b", "a", "c", "d"]);
    expect(moveBefore(order, "a", "c", true)).toEqual(["b", "c", "a", "d"]);
    expect(moveBefore(order, "d", "a", false)).toEqual(["d", "a", "b", "c"]);
    expect(moveBefore(order, "a", "a", true)).toEqual(order);
  });

  it("échange avec le voisin, sans sortir de la liste", () => {
    expect(swapNeighbour(order, "b", -1)).toEqual(["b", "a", "c", "d"]);
    expect(swapNeighbour(order, "a", -1)).toEqual(order);
    expect(swapNeighbour(order, "d", 1)).toEqual(order);
  });

  it("trie : dossier (hors séquence à la fin), date, nom, aléatoire reproductible", () => {
    const l = [
      photo(2, { taken_at: 30 }),
      photo(1, { taken_at: 20 }),
      photo(3, { taken_at: null }),
      photo(4, { file: "ancien.jpg", out_of_sequence: true, taken_at: 10 }),
    ];
    expect(sortedOrder(l, "dossier")).toEqual(["0001.jpg", "0002.jpg", "0003.jpg", "ancien.jpg"]);
    expect(sortedOrder(l, "date")).toEqual(["ancien.jpg", "0001.jpg", "0002.jpg", "0003.jpg"]);
    expect(sortedOrder(l, "nom")).toEqual(["0001.jpg", "0002.jpg", "0003.jpg", "ancien.jpg"]);
    const r1 = sortedOrder(l, "alea", 7);
    expect(sortedOrder(l, "alea", 7)).toEqual(r1);
    expect([...r1].sort()).toEqual(["0001.jpg", "0002.jpg", "0003.jpg", "ancien.jpg"]);
  });

  it("applyOrder renumérote et garde les photos retirées à la fin", () => {
    const l = photos(4).map((p) => (p.file === "0002.jpg" ? { ...p, excluded: true } : p));
    const out = applyOrder(l, ["0004.jpg", "0003.jpg", "0001.jpg"]);
    expect(out.map((p) => p.file)).toEqual(["0004.jpg", "0003.jpg", "0001.jpg", "0002.jpg"]);
    expect(out.map((p) => p.order)).toEqual([1, 2, 3, 4]);
  });
});

describe("auteur et page titre", () => {
  it("l'auteur le plus fréquent est proposé ; plusieurs auteurs : à confirmer", () => {
    const l = photos(6, (i) => (i === 2 ? { creator: "Marc Gagnon" } : i === 5 ? { creator: "Louise Roy" } : {}));
    expect(authorsOf(l).map((a) => [a.name, a.n])).toEqual([
      ["Hélène Tremblay", 4],
      ["Marc Gagnon", 1],
      ["Louise Roy", 1],
    ]);
    const d = presentationDefaults("Sortie", l, "lightroom");
    expect(d.slideshow.author).toBe("Hélène Tremblay");
    expect(d.authorConfirmed).toBe(false);
  });

  it("un seul auteur : confirmé d'office ; aucun : à saisir ; « Saisir moi-même » : vide", () => {
    expect(presentationDefaults("Sortie", photos(3), "lightroom").authorConfirmed).toBe(true);
    const none = presentationDefaults("Sortie", photos(3, () => ({ creator: null })), "lightroom");
    expect(none.slideshow.author).toBe("");
    const manual = presentationDefaults("Sortie", photos(3), "manual");
    expect(manual.slideshow).toEqual({ title: "Sortie", author: "", subtitle: "" });
    // Auteur par défaut configuré : l'emporte dans les deux modes, sans confirmation.
    for (const mode of ["lightroom", "manual"] as const) {
      const set = presentationDefaults("Sortie", photos(3), mode, "", " Marie Roy ");
      expect(set.slideshow.author).toBe("Marie Roy");
      expect(set.authorConfirmed).toBe(true);
    }
  });

  it("nom de vidéo : proposé depuis le titre, caractères interdits refusés", () => {
    expect(suggestedVideoName('Sortie: "automne"?')).toBe("Sortie automne");
    expect(suggestedVideoName("  ")).toBe("Diaporama");
    expect(videoNameError("")).toBe("Donnez un nom à la vidéo.");
    expect(videoNameError("a/b")).toContain("caractères");
    expect(videoNameError("Sortie d'automne")).toBe("");
  });
});

describe("niveau sonore du club (D-40)", () => {
  const report = (over: Partial<SoundReport> = {}): SoundReport => ({
    source: { integrated_lufs: -11.2, true_peak_dbtp: -0.3, clip_runs: 0, longest_silence_s: 0, duration_s: 180 },
    gain: { gain_db: -6.8, target_gain_db: -6.8, capped: false },
    output: { integrated_lufs: -18.06, true_peak_dbtp: -2.0 },
    anomalies: [],
    tag: "cpal-loudness=v1;target=-18.0;src_i=-11.2;src_tp=-0.3;gain=-6.8;capped=0;clip=0",
    status: "Son : niveau du club ✓",
    ...over,
  });

  it("met en forme à une décimale avec virgule", () => {
    expect(formatOneDecimal(-18.06)).toBe("−18,1");
    expect(formatOneDecimal(-0.04)).toBe("0,0");
    expect(formatOneDecimal(12)).toBe("12,0");
  });

  it("résume les détails techniques", () => {
    expect(soundDetails(report())).toBe("Niveau mesuré : −18,1 LUFS · crête : −2,0 dBTP · correction : −6,8 dB");
    expect(soundDetails(report({ output: null }))).toBe(
      "Niveau mesuré : −11,2 LUFS · crête : −0,3 dBTP · correction : −6,8 dB",
    );
    expect(soundDetails(report({ output: null, source: null, gain: null }))).toBe(
      "Niveau mesuré : non contrôlé · correction : aucune",
    );
  });

  it("ne garde en prévention que les anomalies de la source", () => {
    const anomalies = [
      { code: "clipping" as const, message: "a" },
      { code: "unmeasured" as const, message: "b" },
      { code: "output_peak" as const, message: "c" },
    ];
    expect(preventionAnomalies({ anomalies }).map((a) => a.code)).toEqual(["clipping"]);
    expect(preventionAnomalies(null)).toEqual([]);
    expect(soundIsOk(report())).toBe(true);
    expect(soundIsOk(report({ anomalies }))).toBe(false);
  });

  it("un avertissement sonore reste non bloquant dans la liste de contrôle", () => {
    const base = { folderName: "Sortie", photos: photos(10), music: music(100), slideshow: show, authorConfirmed: true };
    const warned = checks({ ...base, musicSoundWarnings: [{ code: "clipping" }] });
    expect(warned[2]).toMatchObject({ state: "warn", soft: true });
    expect(warned[2].detail).toContain("son à vérifier");
    expect(blockingItems(warned)).toHaveLength(0);
    expect(warningItems(warned).map((c) => c.card)).toEqual([3]);
    expect(primaryAction(warned, "idle")).toEqual({ kind: "create", label: "Créer la vidéo…" });
    // Musique trop courte : le blocage prime sur l'avertissement.
    const short = checks({ ...base, music: music(30), musicSoundWarnings: [{ code: "quieter" }] });
    expect(short[2].state).toBe("missing");
    // Sans anomalie : inchangé.
    expect(checks({ ...base, musicSoundWarnings: [] })[2].state).toBe("ok");
  });
});

describe("mises à jour", () => {
  it("n'active les vérifications qu'en mode stable ou bêta sur un système pris en charge", () => {
    expect(updatesEnabled(null)).toBe(false);
    for (const mode of ["ask", "off"] as const) expect(updatesEnabled({ supported: true, mode })).toBe(false);
    expect(updatesEnabled({ supported: true, mode: "stable" })).toBe(true);
    expect(updatesEnabled({ supported: true, mode: "beta" })).toBe(true);
    expect(updatesEnabled({ supported: false, mode: "beta" })).toBe(false);
  });

  it("ne pose la question qu'en mode « ask » pris en charge", () => {
    expect(shouldAskUpdateMode({ supported: true, mode: "ask" })).toBe(true);
    expect(shouldAskUpdateMode({ supported: false, mode: "ask" })).toBe(false);
    expect(shouldAskUpdateMode({ supported: true, mode: "off" })).toBe(false);
    expect(shouldAskUpdateMode(null)).toBe(false);
  });

  it("notes : texte brut normalisé et borné, balises conservées telles quelles", () => {
    expect(plainNotes("a\r\nb\n\n\n\nc  ")).toBe("a\nb\n\nc");
    expect(plainNotes("<b>x</b>")).toBe("<b>x</b>");
    expect(plainNotes("x".repeat(50), 10)).toBe(`${"x".repeat(10)}…`);
  });

  it("pourcentage de téléchargement", () => {
    expect(updatePercent(null)).toBeNull();
    expect(updatePercent({ downloaded: 5, total: null })).toBeNull();
    expect(updatePercent({ downloaded: 5, total: 0 })).toBeNull();
    expect(updatePercent({ downloaded: 25, total: 100 })).toBe(25);
    expect(updatePercent({ downloaded: 300, total: 100 })).toBe(100);
  });

  it("dernière vérification", () => {
    expect(lastCheckLabel(null)).toBe("jamais");
    const now = new Date(2027, 0, 15, 15, 0);
    expect(lastCheckLabel(new Date(2027, 0, 15, 9, 5).getTime() / 1000, now)).toBe("aujourd'hui à 9 h 05");
    expect(lastCheckLabel(new Date(2027, 0, 14, 9, 5).getTime() / 1000, now)).toMatch(/^le .*2027 à 9 h 05$/);
  });
});
