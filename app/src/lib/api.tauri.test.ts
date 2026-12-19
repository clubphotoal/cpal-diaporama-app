// Correspondance entre l'interface `Api` et les commandes Rust (noms en snake_case, arguments en
// camelCase côté JS) ; les modules Tauri sont simulés.

import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
const save = vi.fn();
const open = vi.fn();
const listen = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...a: unknown[]) => invoke(...a),
  convertFileSrc: (p: string) => `asset://localhost/${encodeURIComponent(p)}`,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: (...a: unknown[]) => listen(...a) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: (...a: unknown[]) => save(...a),
  open: (...a: unknown[]) => open(...a),
}));

const { tauriApi } = await import("./api.tauri");

beforeEach(() => {
  invoke.mockReset();
  save.mockReset();
  open.mockReset();
  listen.mockReset();
});

describe("api.tauri", () => {
  it("appelle les commandes avec leurs noms et arguments", async () => {
    invoke.mockResolvedValue(undefined);
    await tauriApi.openProject("/p/dossier");
    await tauriApi.setSlideshow({ title: "T", author: "A", subtitle: "" }, true);
    await tauriApi.createVideo("/v/a.mp4");
    await tauriApi.previewEndPage();
    await tauriApi.setPresentation({
      photo_title_corner: "top_left",
      show_photo_titles: true,
      background: "black",
      end_page: { enabled: true, text: "Fin" },
    });
    expect(invoke.mock.calls).toEqual([
      ["open_project", { folder: "/p/dossier" }],
      ["set_slideshow", { slideshow: { title: "T", author: "A", subtitle: "" }, authorConfirmed: true }],
      ["create_video", { output: "/v/a.mp4" }],
      ["preview_end_page", undefined],
      [
        "set_presentation",
        {
          presentation: {
            photo_title_corner: "top_left",
            show_photo_titles: true,
            background: "black",
            end_page: { enabled: true, text: "Fin" },
          },
        },
      ],
    ]);
  });

  it("oublie un projet et valide des titres avec les bons arguments (D-41)", async () => {
    invoke.mockResolvedValue(undefined);
    await tauriApi.forgetProject("/p/dossier");
    await tauriApi.suggestMissingTitles();
    await tauriApi.acceptSuggestedTitles(["0001.jpg"]);
    expect(invoke.mock.calls).toEqual([
      ["forget_project", { sourceFolder: "/p/dossier" }],
      ["suggest_missing_titles", undefined],
      ["accept_suggested_titles", { files: ["0001.jpg"] }],
    ]);
  });

  it("ouvre les liens de « À propos » par leur nom, jamais par une adresse", async () => {
    invoke.mockResolvedValue(undefined);
    await tauriApi.openLink("club");
    await tauriApi.openLink("contact");
    await tauriApi.openLink("source");
    expect(invoke.mock.calls).toEqual([
      ["open_link", { link: "club" }],
      ["open_link", { link: "contact" }],
      ["open_link", { link: "source" }],
    ]);
  });

  it("relance les erreurs (chaînes françaises) en Error", async () => {
    invoke.mockRejectedValue("Choisissez d'abord un dossier d'images.");
    await expect(tauriApi.rereadFolder()).rejects.toThrow("Choisissez d'abord un dossier d'images.");
  });

  it("propose le dernier dossier de sortie à l'enregistrement", async () => {
    invoke.mockResolvedValue({ videos_dir: "/home/eve/Vidéos" });
    save.mockResolvedValue("/home/eve/Vidéos/sortie.mp4");
    expect(await tauriApi.chooseVideoOutput("sortie")).toBe("/home/eve/Vidéos/sortie.mp4");
    expect(save.mock.calls[0][0].defaultPath).toBe("/home/eve/Vidéos/sortie.mp4");

    invoke.mockResolvedValue({ videos_dir: "C:\\Users\\eve\\Videos\\" });
    await tauriApi.chooseVideoOutput("sortie");
    expect(save.mock.calls[1][0].defaultPath).toBe("C:\\Users\\eve\\Videos\\sortie.mp4");
  });

  it("n'appelle choose_music que si un fichier est choisi", async () => {
    open.mockResolvedValue(null);
    expect(await tauriApi.chooseMusic()).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
    open.mockResolvedValue("/m/a.mp3");
    invoke.mockResolvedValue({ file_name: "a.mp3" });
    await tauriApi.chooseMusic();
    expect(invoke).toHaveBeenCalledWith("choose_music", { path: "/m/a.mp3" });
  });

  it("n'enregistre le paramètre que si le membre a choisi un fichier", async () => {
    save.mockResolvedValue(null);
    expect(await tauriApi.savePresetFile()).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
    save.mockResolvedValue("/x/CPAL Diaporama.lrtemplate");
    invoke.mockResolvedValue(undefined);
    await tauriApi.savePresetFile();
    expect(invoke).toHaveBeenCalledWith("save_preset_file", { path: "/x/CPAL Diaporama.lrtemplate" });
  });

  it("écoute la progression et le dépôt de dossier envoyés par Rust", async () => {
    listen.mockImplementation((_name: string, cb: (e: { payload: unknown }) => void) => {
      cb({ payload: "/p/dossier" });
      return Promise.resolve(() => {});
    });
    const got: string[] = [];
    await tauriApi.onFolderDropped((f) => got.push(f));
    expect(listen.mock.calls[0][0]).toBe("folder-dropped");
    expect(got).toEqual(["/p/dossier"]);
    await tauriApi.onProgress(() => {});
    expect(listen.mock.calls[1][0]).toBe("render-progress");
    const refused: string[] = [];
    await tauriApi.onFolderDropRefused((m) => refused.push(m));
    expect(listen.mock.calls[2][0]).toBe("folder-drop-refused");
    expect(refused).toEqual(["/p/dossier"]);
  });

  it("le son : commandes sans chemin venu de l'interface, progression écoutée", async () => {
    invoke.mockResolvedValue(null);
    await tauriApi.measureMusic();
    await tauriApi.checkVideosSound();
    await tauriApi.cancelSoundCheck();
    expect(invoke.mock.calls).toEqual([
      ["measure_music", undefined],
      ["check_videos_sound", undefined],
      ["cancel_sound_check", undefined],
    ]);
    // La boîte de sélection des vidéos est ouverte par Rust, jamais par le greffon côté interface.
    expect(open).not.toHaveBeenCalled();
    listen.mockResolvedValue(() => {});
    await tauriApi.onSoundProgress(() => {});
    expect(listen.mock.calls[0][0]).toBe("sound://progress");
  });

  it("les mises à jour : commandes en snake_case, événement update://progress", async () => {
    invoke.mockResolvedValue(null);
    await tauriApi.updateStatus();
    await tauriApi.setUpdateMode("beta");
    await tauriApi.checkUpdate(true);
    await tauriApi.skipUpdate("1.3.0");
    await tauriApi.installUpdate();
    await tauriApi.restartApp();
    expect(invoke.mock.calls).toEqual([
      ["update_status", undefined],
      ["set_update_mode", { mode: "beta" }],
      ["check_update", { manual: true }],
      ["skip_update", { version: "1.3.0" }],
      ["install_update", undefined],
      ["restart_app", undefined],
    ]);
    listen.mockResolvedValue(() => {});
    await tauriApi.onUpdateProgress(() => {});
    expect(listen.mock.calls[0][0]).toBe("update://progress");
  });

  it("donne une URL d'asset pour les fichiers du cache", () => {
    expect(tauriApi.mediaUrl("/c/a b.mp4")).toBe("asset://localhost/%2Fc%2Fa%20b.mp4");
  });
});
