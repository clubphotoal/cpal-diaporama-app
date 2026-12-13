import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

// Config attendue par `app/src-tauri/tauri.conf.json` (devUrl http://localhost:1422,
// frontendDist ../dist). Port différent de CPAL Vidéo (1421) pour pouvoir lancer les deux
// applications en développement en même temps.
const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 1422,
    strictPort: true,
    host: host || false,
    watch: {
      // Empêche Vite de redémarrer sur les recompilations Rust de src-tauri.
      ignored: ["**/src-tauri/**"],
    },
  },
});
