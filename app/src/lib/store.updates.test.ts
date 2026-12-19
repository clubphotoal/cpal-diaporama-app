// Mises à jour sur le backend fictif : question du premier lancement, aucune requête avant le
// choix, vérification automatique ~15 s après le démarrage (stable/bêta seulement), ignorer,
// installer, refus pendant un rendu. Fichier séparé : le backend fictif garde son état.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.stubGlobal("document", {
  documentElement: { dataset: {} },
  getElementById: () => null,
  querySelector: () => null,
});

const { app } = await import("./store.svelte");
const { api } = await import("./api");

const settle = (ms = 400) => vi.advanceTimersByTimeAsync(ms);
/** Attend une action asynchrone en laissant passer les délais simulés du backend fictif. */
async function run(p: Promise<unknown>): Promise<void> {
  await settle(1000);
  await p;
}

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

describe("mises à jour", () => {
  it("au premier lancement : question posée, aucune vérification, rien de proposé", async () => {
    const check = vi.spyOn(api, "checkUpdate");
    const init = app.init();
    await settle();
    await init;
    expect(app.updateStatus?.mode).toBe("ask");
    expect(app.updateQuestionOpen).toBe(true);
    expect(app.modalOpen).toBe(true);
    await settle(60_000);
    expect(check).not.toHaveBeenCalled();
    expect(app.updateAvailable).toBeNull();
    // Fermer la question ne change rien : elle ne revient pas pendant la session.
    app.dismissUpdateQuestion();
    expect(app.updateQuestionOpen).toBe(false);
    expect(app.updateStatus?.mode).toBe("ask");
    // « Vérifier » en mode « ask » vérifie dans l'application, sans ouvrir le navigateur ni
    // changer le réglage.
    const open = vi.spyOn(api, "openReleases");
    await run(app.checkUpdates(true));
    expect(check).toHaveBeenCalledExactlyOnceWith(true);
    expect(open).not.toHaveBeenCalled();
    expect(app.updateStatus?.mode).toBe("ask");
    expect(app.toasts.at(-1)?.message).toMatch(/Aucune mise à jour/);
    check.mockRestore();
    open.mockRestore();
  });

  it("« Non » : mode désactivé, aucune vérification", async () => {
    const check = vi.spyOn(api, "checkUpdate");
    await run(app.setUpdateMode("off"));
    await settle(60_000);
    expect(app.updateStatus?.mode).toBe("off");
    expect(check).not.toHaveBeenCalled();
    check.mockRestore();
  });

  it("bouton manuel en mode désactivé : la mise à jour trouvée est proposée", async () => {
    const before = app.updateStatus!;
    const open = vi.spyOn(api, "openReleases");
    const check = vi.spyOn(api, "checkUpdate").mockResolvedValue({
      ...before,
      available: { version: "9.9.9", prerelease: false, notes: "", date: null },
    });
    await run(app.checkUpdates(true));
    expect(app.updateStatus?.mode).toBe("off");
    expect(app.updateConfirmOpen).toBe(true);
    expect(open).not.toHaveBeenCalled();
    // Système sans installateur (Linux) : annoncée, jamais installée.
    const install = vi.spyOn(api, "installUpdate");
    app.updateStatus = { ...app.updateStatus!, supported: false };
    await app.installUpdate();
    expect(install).not.toHaveBeenCalled();
    app.closeUpdateConfirm();
    app.updateStatus = before;
    check.mockRestore();
    install.mockRestore();
    open.mockRestore();
  });

  it("« Oui, versions stables » : vérifie, rien de plus récent", async () => {
    await run(app.setUpdateMode("stable"));
    await settle(1000);
    expect(app.updateStatus?.mode).toBe("stable");
    expect(app.updateStatus?.last_check).not.toBeNull();
    expect(app.updateAvailable).toBeNull();
    // Manuel : message « aucune mise à jour » et fenêtre fermée.
    await run(app.checkUpdates(true));
    await settle(1000);
    expect(app.updateConfirmOpen).toBe(false);
    expect(app.toasts.at(-1)?.message).toMatch(/Aucune mise à jour/);
  });

  it("« Oui, y compris les bêtas » : propose la bêta, bandeau, annonce, confirmation avant tout", async () => {
    await run(app.setUpdateMode("beta"));
    await settle(1000);
    expect(app.updateAvailable?.version).toBe("9.9.9-beta.1");
    expect(app.updateAvailable?.prerelease).toBe(true);
    expect(app.updateConfirmOpen).toBe(false); // jamais d'installation ni de fenêtre imposée
    expect(app.updateInstalling).toBe(false);
    expect(app.live).toMatch(/9\.9\.9-beta\.1.*bêta/);
  });

  it("ignorer cette version : plus proposée automatiquement, visible en manuel", async () => {
    app.openUpdateConfirm();
    expect(app.updateConfirmOpen).toBe(true);
    await run(app.skipUpdate());
    expect(app.updateConfirmOpen).toBe(false);
    expect(app.updateAvailable).toBeNull();
    await run(app.checkUpdates(false));
    await settle(1000);
    expect(app.updateAvailable).toBeNull();
    await run(app.checkUpdates(true));
    await settle(1000);
    expect(app.updateAvailable?.version).toBe("9.9.9-beta.1");
    expect(app.updateConfirmOpen).toBe(true);
  });

  it("plus tard : la fenêtre se ferme, la mise à jour reste proposée", () => {
    app.closeUpdateConfirm();
    expect(app.updateConfirmOpen).toBe(false);
    expect(app.updateAvailable).not.toBeNull();
  });

  it("installation refusée pendant un rendu", async () => {
    const install = vi.spyOn(api, "installUpdate");
    app.render = { ...app.render, state: "running" };
    await app.installUpdate();
    expect(install).not.toHaveBeenCalled();
    expect(app.updateError ?? '').toMatch(/vidéo/);
    app.render = { ...app.render, state: "idle" };
    install.mockRestore();
  });

  it("installer : progression puis « prêt à redémarrer »", async () => {
    const p = app.installUpdate();
    await settle(1);
    expect(app.updateInstalling).toBe(true);
    await settle(900);
    expect(app.updateProgress?.phase).toBe("download");
    expect(app.updateProgress?.downloaded).toBeGreaterThan(0);
    await settle(3000);
    await p;
    expect(app.updateInstalling).toBe(false);
    expect(app.updateReady).toBe(true);
    expect(app.updateProgress?.phase).toBe("done");
    const restart = vi.spyOn(api, "restartApp");
    await run(app.restartApp());
    expect(restart).toHaveBeenCalledOnce();
  });

  it("après l'installation, « Plus tard » puis « Installer » ne retélécharge rien", async () => {
    const install = vi.spyOn(api, "installUpdate");
    expect(app.updateReady).toBe(true);
    app.closeUpdateConfirm();
    expect(app.updateReady).toBe(true);
    await app.installUpdate();
    expect(install).not.toHaveBeenCalled();
    install.mockRestore();
  });

  it("vérification automatique ~15 s après le démarrage en mode bêta, pas pendant un rendu", async () => {
    app.destroy();
    const check = vi.spyOn(api, "checkUpdate");
    app.render = { ...app.render, state: "running" };
    const init = app.init();
    await settle(15_500);
    await init;
    expect(check).not.toHaveBeenCalled(); // rendu en cours : reportée
    app.render = { ...app.render, state: "idle" };
    await settle(60_500);
    expect(check).toHaveBeenCalledWith(false);
    check.mockRestore();
    app.destroy();
  });
});
