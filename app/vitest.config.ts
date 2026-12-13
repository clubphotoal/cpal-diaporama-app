import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

// Config Vitest séparée de vite.config.ts (utilisé par `vite build` / `tauri dev`). Les tests
// portent sur des fonctions pures et des stores sans DOM : environnement Node.
export default defineConfig({
  plugins: [svelte()],
  resolve: { conditions: ["browser"] },
  test: {
    environment: "node",
    globals: false,
    include: ["src/**/*.test.ts"],
  },
});
