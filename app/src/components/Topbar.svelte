<script lang="ts">
  import Clapperboard from "@lucide/svelte/icons/clapperboard";
  import Info from "@lucide/svelte/icons/info";
  import Settings from "@lucide/svelte/icons/settings";
  import { app } from "../lib/store.svelte";
</script>

<header class="topbar">
  <button type="button" class="brand" aria-label="CPAL Diaporama, retour à l'accueil" onclick={() => app.goHome()}>
    <Clapperboard size={22} strokeWidth={2} class="i" aria-hidden="true" /> CPAL Diaporama
  </button>
  {#if app.screen === "app"}
    <span class="project-name">{app.folder?.name ?? "Nouveau diaporama"}</span>
  {/if}
  <span class="topbar-spacer"></span>
  <button type="button" class="cpal-btn-secondary" onclick={() => app.newProject()}>Nouveau diaporama</button>
  <button type="button" class="icon-btn" aria-label="Paramètres" title="Paramètres" onclick={() => (app.settingsOpen = true)}>
    <Settings size={20} strokeWidth={2} class="i" aria-hidden="true" />
  </button>
  <button type="button" class="icon-btn" aria-label="À propos" title="À propos" onclick={() => app.openAbout()}>
    <Info size={20} strokeWidth={2} class="i" aria-hidden="true" />
  </button>
</header>
