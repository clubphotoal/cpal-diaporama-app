// Cache mémoire des vignettes (data-URL) : une photo affichée à plusieurs endroits (grille,
// aperçu) ne déclenche qu'un appel `thumbnail` par taille. Vidé à chaque changement de dossier.

import { api } from "./api";

const MAX_ENTRIES = 600;
const cache = new Map<string, Promise<string>>();

export const thumbCache = {
  get(file: string, size: number): Promise<string> {
    const key = `${size}|${file}`;
    let hit = cache.get(key);
    if (!hit) {
      hit = api.thumbnail(file, size);
      hit.catch(() => cache.delete(key));
      cache.set(key, hit);
      if (cache.size > MAX_ENTRIES) {
        const oldest = cache.keys().next().value;
        if (oldest !== undefined) cache.delete(oldest);
      }
    }
    return hit;
  },
  clear(): void {
    cache.clear();
  },
};
