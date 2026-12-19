// Parcours complets de l'état de l'interface sur le backend fictif (`api.mock.ts`) : dossier,
// filtre « Sans titre », retrait annulable, musique trop courte (E4), auteur à confirmer,
// « Saisir moi-même », création et annulation de la vidéo.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.stubGlobal("document", {
  documentElement: { dataset: {} },
  getElementById: () => null,
  querySelector: () => null,
});

const { app } = await import("./store.svelte");
const { api } = await import("./api");
const { mockUi } = await import("./mockUi.svelte");

/** Laisse passer les délais simulés du backend fictif. */
const settle = (ms = 400) => vi.advanceTimersByTimeAsync(ms);

async function answer(kind: "folder" | "music", id: string): Promise<void> {
  await settle(1);
  const d = mockUi.dialog;
  expect(d?.kind).toBe(kind);
  if (d && (d.kind === "folder" || d.kind === "music")) d.resolve(id);
  await settle();
}

async function openFolder(id: string): Promise<void> {
  const p = app.pickFolder();
  await answer("folder", id);
  await p;
}

async function chooseMusic(id: string): Promise<void> {
  const p = app.pickMusic();
  await answer("music", id);
  await p;
}

/** Laisse passer le délai de `announce` puis lit la région `aria-live`. */
const live = async (): Promise<string> => {
  await settle(50);
  return app.live;
};

let started = false;

beforeEach(async () => {
  vi.useFakeTimers();
  if (!started) {
    started = true;
    const init = app.init(); // écoute la progression du rendu
    await settle();
    await init;
  }
  await app.newProject();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("dossier d'images", () => {
  it("propose le titre (nom du dossier) et l'auteur des photos", async () => {
    await openFolder("automne");
    expect(app.screen).toBe("app");
    expect(app.folder?.name).toBe("Sortie d'automne");
    expect(app.photoCount).toBe(42);
    expect(app.slideshow).toEqual({ title: "Sortie d'automne", author: "Hélène Tremblay", subtitle: "" });
    expect(app.authorConfirmed).toBe(true);
    expect(app.primary).toMatchObject({ kind: "goto", label: "Choisissez une musique", card: 3 });
  });

  it("dossier vide : bloquant, message dédié", async () => {
    await openFolder("vide");
    expect(app.photoCount).toBe(0);
    expect(app.primary).toMatchObject({ kind: "goto", card: 1, label: "Choisissez un autre dossier" });
  });

  it("fichiers hors séquence : « Les ignorer » les retire du diaporama", async () => {
    await openFolder("concours");
    expect(app.photoCount).toBe(38);
    expect(app.kept.filter((p) => p.out_of_sequence)).toHaveLength(2);
    app.ignoreOutOfSequence();
    expect(app.photoCount).toBe(36);
    expect(app.kept.some((p) => p.out_of_sequence)).toBe(false);
  });

  it("« Relire le dossier » ajoute les nouvelles photos à la fin, une seule fois", async () => {
    await openFolder("automne");
    const p = app.reread();
    await settle();
    await p;
    expect(app.photoCount).toBe(43);
    expect(app.kept[42].is_new).toBe(true);
    expect(app.toasts.at(-1)?.message).toContain("1 nouvelle photo ajoutée à la fin et signalée");
    const q = app.reread();
    await settle();
    await q;
    expect(app.toasts.at(-1)?.message).toBe("Dossier relu : aucun changement.");
  });
});

describe("projets récents (D-41)", () => {
  it("un dossier ouvert pendant la session figure à l'accueil au retour", async () => {
    await openFolder("concours");
    app.goHome();
    await settle();
    expect(app.screen).toBe("home");
    expect(app.recents[0].name).toBe("Concours hiver 2026");
    await openFolder("auteurs");
    app.goHome();
    await settle();
    expect(app.recents[0].name).toBe("Sortie du club (plusieurs auteurs)");
    expect(app.recents.filter((r) => r.name === "Concours hiver 2026")).toHaveLength(1);
  });

  it("refreshRecents garde la liste si le backend échoue", async () => {
    const before = app.recents;
    const spy = vi.spyOn(api, "recentProjects").mockRejectedValue(new Error("boum"));
    await app.refreshRecents();
    expect(app.recents).toBe(before);
    spy.mockRestore();
  });

  it("oublier un projet : confirmation, liste relue, annonce", async () => {
    await openFolder("concours");
    app.goHome();
    await settle();
    const r = app.recents.find((x) => x.name === "Voyage en Gaspésie");
    expect(r).toBeDefined();
    app.askForget(r!);
    expect(app.forgetTarget?.name).toBe("Voyage en Gaspésie");
    expect(app.modalOpen).toBe(true);
    app.cancelForget();
    expect(app.recents.some((x) => x.name === "Voyage en Gaspésie")).toBe(true);
    app.askForget(r!);
    const p = app.confirmForget();
    await settle();
    await p;
    expect(app.forgetTarget).toBeNull();
    expect(app.recents.some((x) => x.name === "Voyage en Gaspésie")).toBe(false);
    expect(await live()).toBe("Projet retiré : Voyage en Gaspésie.");
  });

  it("oublier le projet ouvert le ferme d'abord", async () => {
    await openFolder("automne");
    app.goHome();
    await settle();
    const r = app.recents.find((x) => x.name === "Sortie d'automne")!;
    app.askForget(r);
    const p = app.confirmForget();
    await settle();
    await p;
    expect(app.folder).toBeNull();
    expect(app.recents.some((x) => x.name === "Sortie d'automne")).toBe(false);
  });
});

describe("titres suggérés (D-41)", () => {
  it("suggère, annonce, valide, et la modification retire la suggestion", async () => {
    await openFolder("automne");
    expect(app.untitledCount).toBe(5);
    const run = app.suggestTitles();
    await settle();
    await run;
    expect(app.suggestedCount).toBe(3);
    expect(app.untitledCount).toBe(2);
    expect(app.toasts.at(-1)?.message).toBe(
      "3 titres suggérés à partir des métadonnées de Lightroom ou des noms de fichiers. À vérifier.",
    );
    const avert = app.items[1];
    expect(avert.state).toBe("warn");
    expect(avert.detail).toContain("3 titres suggérés à vérifier");

    app.showSuggested();
    expect(app.filter).toBe("suggested");
    expect(app.tiles).toHaveLength(3);
    const [a, b] = app.tiles.map((t) => t.photo.file);
    app.acceptSuggested(a);
    expect(app.suggestedCount).toBe(2);
    expect(app.photos.find((p) => p.file === a)?.title_edited).toBe(true);
    app.setPhotoTitle(b, "Mon titre");
    expect(app.photos.find((p) => p.file === b)?.title_suggested).toBe(false);
    expect(app.suggestedCount).toBe(1);
    app.acceptAllSuggested();
    expect(app.suggestedCount).toBe(0);
    expect(app.tiles).toHaveLength(3);
    app.refreshFilter();
    expect(app.tiles).toHaveLength(0);
    // Le déplacement des photos reste désactivé dans les vues filtrées.
    const before = app.kept.map((p) => p.file);
    app.move(before[0], 1);
    expect(app.kept.map((p) => p.file)).toEqual(before);
  });

  it("annonce « aucun titre » quand rien n'est possible", async () => {
    await openFolder("automne");
    app.suggestTitles();
    await settle();
    await settle();
    const again = app.suggestTitles();
    await settle();
    await again;
    expect(app.toasts.at(-1)?.message).toContain("Aucun titre n'a pu être suggéré");
  });
});

describe("filtre « Sans titre »", () => {
  it("garde la photo titrée visible jusqu'à « Actualiser la liste »", async () => {
    await openFolder("automne");
    expect(app.untitledCount).toBe(5);
    app.showUntitled();
    expect(app.filter).toBe("untitled");
    expect(app.tiles.map((t) => t.position)).toEqual([4, 12, 20, 28, 37]);

    app.setPhotoTitle(app.tiles[0].photo.file, "Un titre");
    expect(app.untitledCount).toBe(4);
    expect(app.tiles).toHaveLength(5);
    expect(app.filterInfo.canRefresh).toBe(true);

    app.refreshFilter();
    expect(app.tiles.map((t) => t.position)).toEqual([12, 20, 28, 37]);

    app.showAll();
    expect(app.tiles).toHaveLength(42);
  });

  it("le réordonnancement est désactivé dans la vue filtrée", async () => {
    await openFolder("automne");
    app.showUntitled();
    const before = app.kept.map((p) => p.file);
    app.move(before[0], 1);
    expect(app.kept.map((p) => p.file)).toEqual(before);
  });
});

describe("ordre et retrait des photos", () => {
  it("déplace, trie, puis revient à l'ordre du dossier", async () => {
    await openFolder("automne");
    const [a, b] = app.kept.map((p) => p.file);
    app.move(a, 1);
    expect(app.kept[0].file).toBe(b);
    expect(app.sort).toBe("perso");
    app.applySort("dossier");
    expect(app.kept[0].file).toBe(a);
    expect(app.sort).toBe("dossier");
  });

  it("retire une photo avec annulation, à sa place d'origine", async () => {
    await openFolder("automne");
    const files = app.kept.map((p) => p.file);
    app.remove(files[5]);
    expect(app.photoCount).toBe(41);
    const toast = app.toasts.at(-1);
    expect(toast?.action?.label).toBe("Annuler");
    toast?.action?.run();
    expect(app.photoCount).toBe(42);
    expect(app.kept.map((p) => p.file)).toEqual(files);
  });
});

describe("musique", () => {
  it("180 photos et 7:00 : message E4 et bouton principal", async () => {
    // Le projet « Voyage en Gaspésie » (projets récents) revient avec sa musique de 7:00.
    const open = app.openFolder("/Users/helene/Images/CPAL Diaporama/Voyage en Gaspésie");
    await settle();
    await open;
    expect(app.photoCount).toBe(180);
    expect(app.stats.tooShort).toBe(true);
    expect(app.stats.remove).toBe(75);
    expect(app.stats.need).toBe(720);
    expect(app.primary).toMatchObject({ label: "Choisissez une musique plus longue", card: 3 });
    expect(app.cardMeta(3).summary).toBe("Musique trop courte pour 180 photos");
    expect(app.cardMeta(3).warn).toBe(true);
  });

  it("durée de la vidéo : 10 s + audible + clôture (9 s avec page de fin, 2 s sans)", async () => {
    await openFolder("automne");
    await chooseMusic("debussy");
    // Page de fin activée d'office (« Merci de votre attention »), crédit non confirmé.
    expect(app.stats.total).toBe(10 + 312 + 9);
    app.setEndEnabled(false);
    expect(app.stats.total).toBe(10 + 312 + 2);
    app.setEndEnabled(true);
    app.setEndText("");
    expect(app.end.shown).toBe(false);
    expect(app.stats.total).toBe(10 + 312 + 2);
    app.setMusicConfirmed(true);
    expect(app.end.shown).toBe(true);
    expect(app.stats.total).toBe(10 + 312 + 9);
    expect(app.missing).toHaveLength(0);
    expect(app.primary).toEqual({ kind: "create", label: "Créer la vidéo…" });
  });

  it("musique sans étiquettes : rien n'est inventé", async () => {
    await openFolder("automne");
    await chooseMusic("notag");
    expect(app.music?.title).toBeNull();
    expect(app.music?.artist).toBeNull();
    app.setMusicConfirmed(true);
    // Texte « Merci de votre attention » : la page de fin reste affichée, sans crédit.
    expect(app.end).toMatchObject({ shown: true, credit: "" });
    expect(app.stats.total).toBe(10 + 260 + 9);
    app.setEndText("");
    expect(app.end.shown).toBe(false);
    expect(app.stats.total).toBe(10 + 260 + 2);
  });
});

describe("page de fin et fond (D-38, D-39)", () => {
  it("un nouveau projet démarre en fond blanc, page de fin activée, texte par défaut", async () => {
    await openFolder("automne");
    expect(app.presentation.background).toBe("white");
    expect(app.presentation.end_page).toEqual({ enabled: true, text: "Merci de votre attention" });
    app.setBackground("black");
    app.setEndEnabled(false);
    await app.newProject();
    expect(app.presentation.background).toBe("white");
    expect(app.presentation.end_page.enabled).toBe(true);
    await openFolder("automne");
    expect(app.presentation.background).toBe("white");
    expect(app.presentation.end_page).toEqual({ enabled: true, text: "Merci de votre attention" });
  });

  it("fond : réglage enregistré, annonce aria-live, aperçus du moteur", async () => {
    await openFolder("automne");
    const { api } = await import("./api");
    app.setBackground("black");
    expect(app.presentation.background).toBe("black");
    expect(await live()).toBe("Fond de la vidéo : noir.");
    await settle();
    expect(decodeURIComponent(await api.previewTitlePage())).toContain('fill="#000"');
    app.setBackground("white");
    expect(await live()).toBe("Fond de la vidéo : blanc.");
  });

  it("page de fin : activation, texte borné, suggestions, annonces", async () => {
    await openFolder("automne");
    expect(app.end.shown).toBe(true);
    app.setEndEnabled(false);
    expect(await live()).toBe("Page de fin retirée.");
    expect(app.stageTab).toBe("end");
    expect(app.end.shown).toBe(false);
    app.setEndEnabled(true);
    expect(await live()).toBe("Page de fin ajoutée.");
    app.setEndText("a\nb\nc\nd");
    expect(app.presentation.end_page.text).toBe("a\nb\nc");
    app.chooseEndText("Club photo AL");
    expect(await live()).toBe("Texte de la page de fin : Club photo AL.");
    expect(app.presentation.end_page.text).toBe("Club photo AL");
    app.setEndText("");
    expect(await live()).toBe("Page de fin non affichée : ni texte ni crédit musical.");
    app.setEndText("Fin");
    expect(await live()).toBe("Page de fin affichée.");
  });

  it("crédit musical sur la page de fin : seulement une fois confirmé ; carte 4 et aperçu", async () => {
    await openFolder("automne");
    await chooseMusic("debussy");
    const { api } = await import("./api");
    app.setEndText("");
    expect(app.end).toMatchObject({ shown: false, credit: "" });
    expect(await api.previewEndPage()).toBeNull();
    app.setMusicConfirmed(true);
    expect(await live()).toBe("Informations de la musique confirmées.");
    expect(app.end.credit).toBe("Clair de lune — Claude Debussy");
    expect(app.cardMeta(4).summary).toMatch(/ · page de fin$/);
    expect(decodeURIComponent((await api.previewEndPage()) ?? "")).toContain("Musique : Clair de lune — Claude Debussy");
    app.setMusicConfirmed(false);
    expect(await live()).toBe("Informations de la musique non confirmées : pas de crédit musical.");
    expect(app.cardMeta(4).summary).not.toMatch(/page de fin/);
  });

  it("la page de fin n'est jamais bloquante", async () => {
    await openFolder("automne");
    await chooseMusic("debussy");
    app.setEndText("");
    expect(app.end.shown).toBe(false);
    expect(app.missing).toHaveLength(0);
    expect(app.primary).toEqual({ kind: "create", label: "Créer la vidéo…" });
    expect(app.items[3].label).toBe("Page titre et page de fin");
  });
});

describe("présentation (D-33)", () => {
  it("plusieurs auteurs : l'auteur doit être confirmé", async () => {
    await openFolder("auteurs");
    expect(app.authors.length).toBeGreaterThan(1);
    expect(app.authorConfirmed).toBe(false);
    await chooseMusic("debussy");
    expect(app.primary).toMatchObject({ label: "Confirmez l'auteur du diaporama", card: 4 });
    app.chooseAuthor(app.authors[1].name);
    expect(app.authorConfirmed).toBe(true);
    expect(app.slideshow.author).toBe(app.authors[1].name);
    expect(app.missing).toHaveLength(0);
  });

  it("« Saisir moi-même » : photos sans titre (avertissement), auteur à saisir (bloquant)", async () => {
    await openFolder("automne");
    await chooseMusic("debussy");
    const p = app.setCredits("manual");
    await settle();
    await p;
    expect(app.untitledCount).toBe(42);
    expect(app.missing.map((m) => m.detail)).toEqual(["Auteur à saisir"]);
    expect(app.items[1].state).toBe("warn");
    expect(app.items[1].soft).toBe(true);

    app.setSlideshowField("author", "Hélène");
    expect(app.missing).toHaveLength(0);
    expect(app.primary.kind).toBe("create"); // des photos sans titre ne bloquent pas

    const q = app.setCredits("lightroom");
    await settle();
    await q;
    expect(app.untitledCount).toBe(5);
    expect(app.slideshow.author).toBe("Hélène Tremblay");
  });

  it("auteur par défaut : complète un auteur vide, sert aux nouveaux diaporamas, ne remplace rien", async () => {
    app.info = { version: "", preset_version: "", os: "linux", translocated: false, videos_dir: "", default_author: "" };
    const set = async (name: string) => {
      const p = app.setDefaultAuthor(name);
      await settle();
      await p;
    };
    await openFolder("automne");
    await set("Marie Roy");
    expect(app.defaultAuthor).toBe("Marie Roy");
    expect(app.slideshow.author).toBe("Hélène Tremblay"); // déjà inscrit : gardé
    app.setSlideshowField("author", "");
    await set("Marie Gagnon");
    expect(app.slideshow.author).toBe("Marie Gagnon");
    await openFolder("auteurs");
    expect(app.slideshow.author).toBe("Marie Gagnon");
    expect(app.authorConfirmed).toBe(true);
    await set("");
    await openFolder("auteurs");
    expect(app.authorConfirmed).toBe(false);
  });

  it("un titre de diaporama vide bloque", async () => {
    await openFolder("automne");
    await chooseMusic("debussy");
    app.setSlideshowField("title", "  ");
    expect(app.primary).toMatchObject({ label: "Saisissez le titre du diaporama", card: 4 });
  });
});

describe("création de la vidéo", () => {
  it("ne s'ouvre pas tant qu'il manque quelque chose : on va à la carte concernée", async () => {
    await openFolder("automne");
    await app.create();
    expect(mockUi.dialog).toBeNull();
    expect(app.openCard).toBe(3);
  });

  it("un double clic n'ouvre qu'une fenêtre d'enregistrement et ne lance qu'un rendu", async () => {
    await openFolder("automne");
    await chooseMusic("debussy");
    const first = app.create();
    const second = app.create();
    await settle(1);
    expect(mockUi.dialog?.kind).toBe("save");
    if (mockUi.dialog?.kind === "save") mockUi.dialog.resolve("Double");
    await settle(1);
    await Promise.all([first, second]);
    expect(app.render.state).toBe("running");
    // Pendant la création : ni aperçu, ni seconde création.
    await app.startPreview();
    expect(app.preview.state).toBe("idle");
    await app.create();
    expect(mockUi.dialog).toBeNull();
    await app.cancelRender();
    expect(app.render.state).toBe("cancelled");
  });

  it("pas de création pendant la préparation d'un aperçu", async () => {
    await openFolder("automne");
    await chooseMusic("debussy");
    await app.startPreview();
    expect(app.preview.state).toBe("running");
    await app.create();
    expect(mockUi.dialog).toBeNull();
    expect(app.render.state).toBe("idle");
    await settle(20000);
  });

  it("progression, annulation sans fichier, puis nouvelle création jusqu'au bout", async () => {
    await openFolder("automne");
    await chooseMusic("debussy");

    const create = app.create();
    await settle(1);
    expect(mockUi.dialog).toMatchObject({ kind: "save", suggestedName: "Sortie d'automne" });
    if (mockUi.dialog?.kind === "save") mockUi.dialog.resolve("Sortie d'automne");
    await settle(1);
    await create;
    await settle(1000);
    expect(app.render.state).toBe("running");
    expect(app.render.pct).toBeGreaterThan(0);
    expect(app.cardMeta(5).summary).toMatch(/^Création en cours : \d+ %$/);

    await app.cancelRender();
    expect(app.render.state).toBe("cancelled");

    const again = app.create();
    await settle(1);
    if (mockUi.dialog?.kind === "save") mockUi.dialog.resolve("Version 2");
    await settle(1);
    await again;
    await settle(20000);
    expect(app.render.state).toBe("done");
    expect(app.render.name).toBe("Version 2.mp4");
    expect(app.render.size).toBeGreaterThan(0);
    expect(app.primary.kind).toBe("playVideo");
    expect(app.openCard).toBe(5);
    // Bilan sonore joint à la fin du rendu (D-40) : ligne « Son » de l'écran de fin.
    expect(app.render.sound?.status).toBe("Son : niveau du club ✓");
    expect(app.render.sound?.anomalies).toEqual([]);
  });

  it.each([
    { withEndPage: true, seconds: 331 }, // 5:31 = 10 s + 5:12 + 9 s
    { withEndPage: false, seconds: 324 }, // 5:24 = 10 s + 5:12 + 2 s
  ])("durée de la vidéo terminée, page de fin : $withEndPage", async ({ withEndPage, seconds }) => {
    await openFolder("automne");
    await chooseMusic("debussy");
    app.setEndEnabled(withEndPage);
    await settle(1000);
    const create = app.create();
    await settle(1);
    if (mockUi.dialog?.kind === "save") mockUi.dialog.resolve("Durée");
    await settle(1);
    await create;
    await settle(20000);
    expect(app.render.state).toBe("done");
    expect(app.render.duration).toBe(seconds);
    expect(app.stats.total).toBe(seconds);
  });
});

describe("niveau sonore du club (D-40)", () => {
  it("mesure la musique en arrière-plan et avertit sans jamais bloquer", async () => {
    await openFolder("automne");
    await chooseMusic("debussy");
    await settle();
    expect(app.musicSound?.path).toContain("Clair de lune");
    expect(app.musicSoundWarnings).toEqual([]);
    expect(app.items[2].state).toBe("ok");

    // Enregistrement faible, saturé ou troué : avertissements non bloquants.
    await chooseMusic("notag");
    await settle();
    const codes = app.musicSoundWarnings.map((a) => a.code);
    expect(codes).toContain("very_low");
    expect(codes).toContain("long_silence");
    expect(app.items[2]).toMatchObject({ state: "warn", soft: true });
    expect(app.missing).toHaveLength(0);
    expect(app.primary.kind).toBe("create");
    expect(app.cardMeta(3).warn).toBe(true);
  });

  it("ignore un résultat périmé quand la musique a changé entre-temps", async () => {
    await openFolder("automne");
    const first = app.pickMusic();
    await answer("music", "notag");
    await first;
    // Nouvelle musique avant la fin de la mesure de la précédente.
    const second = app.pickMusic();
    await answer("music", "debussy");
    await second;
    await settle();
    expect(app.musicSound?.path).toContain("Clair de lune");
    expect(app.musicSoundWarnings).toEqual([]);
  });

  it("« Vérifier le son de vidéos… » : une phrase par vidéo, annulable, rien de persistant", async () => {
    const running = app.checkVideosSound();
    expect(app.soundCheckRunning).toBe(true);
    await settle(2000);
    await running;
    expect(app.soundCheckRunning).toBe(false);
    expect(app.soundCheckResults).toHaveLength(3);
    expect(app.soundCheckResults?.[0].verdict).toBe("Conforme au niveau du club.");
    expect(app.soundCheckResults?.[1].anomalies[0].code).toBe("quieter");

    const cancelled = app.checkVideosSound();
    await settle(100);
    await app.cancelSoundCheck();
    await settle(1000);
    await cancelled;
    expect(app.soundCheckResults).toBeNull();
    expect(app.soundCheckError).toBeNull();
  });
});

describe("changement de projet : courses de l'interface (M-7 à M-10)", () => {
  const AUTOMNE = "/Images/Sortie d'automne";
  const CONCOURS = "/Images/Concours hiver 2026";

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("M-7 : un titre tapé juste avant d'ouvrir un autre dossier va à l'ancien projet, pas au nouveau", async () => {
    await openFolder("automne");
    const file = app.kept[0].file;
    const setTitle = vi.spyOn(api, "setPhotoTitle");
    const open = vi.spyOn(api, "openProject");
    app.setPhotoTitle(file, "Titre tapé");
    const p = app.openFolder(CONCOURS);
    await settle(1000);
    await p;
    expect(setTitle).toHaveBeenCalledTimes(1);
    expect(setTitle.mock.invocationCallOrder[0]).toBeLessThan(open.mock.invocationCallOrder[0]);
    expect(app.folder?.name).toBe("Concours hiver 2026");
    expect(app.photos.find((x) => x.file === file)?.title).not.toBe("Titre tapé");
  });

  it("M-7 : une saisie tapée pendant le chargement est abandonnée, pas appliquée au nouveau projet", async () => {
    await openFolder("automne");
    const file = app.kept[0].file;
    const p = app.openFolder(CONCOURS);
    const setTitle = vi.spyOn(api, "setPhotoTitle");
    app.setPhotoTitle(file, "Trop tard");
    app.setSlideshowField("title", "Titre du diaporama tardif");
    const setShow = vi.spyOn(api, "setSlideshow");
    await settle(1000);
    await p;
    expect(setTitle).not.toHaveBeenCalled();
    expect(setShow).toHaveBeenCalledTimes(1); // seulement les valeurs par défaut du nouveau projet
    expect(setShow.mock.calls[0][0].title).toBe("Concours hiver 2026");
  });

  it("M-7 : « Nouveau diaporama » envoie d'abord la saisie en attente, puis ne renvoie rien", async () => {
    await openFolder("automne");
    const show = vi.spyOn(api, "setSlideshow");
    const neu = vi.spyOn(api, "newProject");
    app.setSlideshowField("title", "Mon titre");
    await app.newProject();
    await settle(1000);
    expect(show).toHaveBeenCalledTimes(1);
    expect(show.mock.invocationCallOrder[0]).toBeLessThan(neu.mock.invocationCallOrder[0]);
  });

  it("M-8 : deux ouvertures concurrentes, la réponse périmée est ignorée", async () => {
    const real = api.openProject.bind(api);
    vi.spyOn(api, "openProject").mockImplementationOnce(async (f) => {
      const v = await real(f);
      await new Promise((r) => setTimeout(r, 500));
      return v; // arrive APRÈS la réponse de la seconde demande
    });
    const a = app.openFolder(AUTOMNE);
    const b = app.openFolder(CONCOURS);
    await settle(2000);
    await Promise.all([a, b]);
    expect(app.folder?.name).toBe("Concours hiver 2026");
    expect(app.photoCount).toBe(38);
  });

  it("M-9 : l'aperçu prêt repasse à « idle » dès que le projet change", async () => {
    await openFolder("automne");
    const ready = () => (app.preview = { state: "ready", pct: 100, path: "/cache/apercu.mp4" });
    const mutations: Array<() => void> = [
      () => app.setPhotoTitle(app.kept[0].file, "Autre titre"),
      () => app.move(app.kept[0].file, 1),
      () => app.remove(app.kept[0].file),
      () => app.setSlideshowField("title", "Nouveau titre"),
      () => app.setShowTitles(!app.presentation.show_photo_titles),
      () => app.setBackground(app.presentation.background === "white" ? "black" : "white"),
      () => app.setEndText("Merci"),
    ];
    for (const mutate of mutations) {
      ready();
      mutate();
      expect(app.preview.state).toBe("idle");
    }
    await settle(1000);
  });

  it("M-10 : changer de projet vide les toasts, et l'« Annuler » d'un ancien projet ne fait rien", async () => {
    await openFolder("automne");
    const first = app.kept[0].file;
    app.remove(first);
    const undo = app.toasts.at(-1)?.action;
    expect(undo).toBeDefined();
    await openFolder("concours");
    expect(app.toasts).toHaveLength(0);
    const exclude = vi.spyOn(api, "exclude");
    undo?.run();
    expect(exclude).not.toHaveBeenCalled();
    expect(app.kept[0].excluded).toBe(false);
  });

  it("M-10 : « Nouveau diaporama » vide aussi les toasts", async () => {
    await openFolder("automne");
    app.remove(app.kept[0].file);
    expect(app.toasts.length).toBeGreaterThan(0);
    await app.newProject();
    expect(app.toasts).toHaveLength(0);
  });
});
