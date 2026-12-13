// Fenêtres simulées du mode démonstration (navigateur) : choix de dossier, choix de musique,
// enregistrement de la vidéo, lecteur. Dans Tauri, ce sont les vraies fenêtres du système ;
// ce fichier n'est utilisé que par `api.mock.ts` et `MockDialogs.svelte`.

export type MockDialog =
  | { kind: "folder"; resolve: (id: string | null) => void }
  | { kind: "music"; resolve: (id: string | null) => void }
  | { kind: "save"; suggestedName: string; resolve: (name: string | null) => void }
  | { kind: "player"; title: string; caption: string };

class MockUi {
  dialog = $state<MockDialog | null>(null);
  /** Branché par l'application : message court (notification). */
  notify: (message: string) => void = () => {};

  ask<T>(make: (resolve: (value: T | null) => void) => MockDialog): Promise<T | null> {
    return new Promise((resolve) => {
      this.dialog = make((value) => {
        this.dialog = null;
        resolve(value);
      });
    });
  }

  showPlayer(title: string, caption: string): void {
    this.dialog = { kind: "player", title, caption };
  }

  close(): void {
    this.dialog = null;
  }
}

export const mockUi = new MockUi();
