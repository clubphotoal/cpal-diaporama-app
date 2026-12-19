<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import Download from "@lucide/svelte/icons/download";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import Accueil from "./components/Accueil.svelte";
  import Topbar from "./components/Topbar.svelte";
  import CarteDossier from "./cards/CarteDossier.svelte";
  import Carte from "./cards/Carte.svelte";
  import CartePhotos from "./cards/CartePhotos.svelte";
  import CarteMusique from "./cards/CarteMusique.svelte";
  import CartePresentation from "./cards/CartePresentation.svelte";
  import CarteVideo from "./cards/CarteVideo.svelte";
  import { useMock } from "./lib/api";
  import { app } from "./lib/store.svelte";
  import APropos from "./popups/APropos.svelte";
  import FichierPreset from "./popups/FichierPreset.svelte";
  import MiseAJour from "./popups/MiseAJour.svelte";
  import MisesAJourQuestion from "./popups/MisesAJourQuestion.svelte";
  import Parametres from "./popups/Parametres.svelte";
  import OublierProjet from "./popups/OublierProjet.svelte";
  import Notification from "./side/Notification.svelte";
  import VotreDiaporama from "./side/VotreDiaporama.svelte";

  // Fenêtres du backend fictif : chargées à la demande, donc absentes du paquet de production.
  let MockDialogs = $state<typeof import("./popups/MockDialogs.svelte").default | null>(null);
  onMount(() => {
    void app.init();
    if (import.meta.env.DEV && useMock) void import("./popups/MockDialogs.svelte").then((m) => (MockDialogs = m.default));
  });
  onDestroy(() => app.destroy());
</script>

<!-- Tout ce qui est derrière une fenêtre modale est rendu inert (focus, clavier, lecteurs d'écran). -->
<div class="inert-shell" inert={app.modalOpen}>
  {#if app.info?.os === "macos" && app.info.translocated}
    <div class="banner" role="alert">
      <TriangleAlert size={20} strokeWidth={2} class="i" aria-hidden="true" />
      <span>Glissez CPAL Diaporama dans le dossier Applications, puis relancez-la.</span>
    </div>
  {/if}

  {#if app.info?.ffmpeg_error}
    <div class="banner" role="alert">
      <TriangleAlert size={20} strokeWidth={2} class="i" aria-hidden="true" />
      <span>{app.info.ffmpeg_error}</span>
    </div>
  {/if}

  {#if app.updateAvailable}
    <div class="banner is-info" role="status">
      <Download size={20} strokeWidth={2} class="i" aria-hidden="true" />
      <span>
        {app.updateReady ? "Mise à jour installée, redémarrez pour l'utiliser" : "Mise à jour disponible"} : version {app.updateAvailable.version}
        {#if app.updateAvailable.prerelease}<span class="mini-pill is-warn">Bêta</span>{/if}
      </span>
      <button type="button" class="cpal-btn-secondary banner-action" onclick={() => app.openUpdateConfirm()}>{app.updateReady ? "Redémarrer…" : "Voir la mise à jour"}</button>
    </div>
  {/if}

  <Topbar />

  {#if app.screen === "home"}
    <Accueil />
  {:else}
    <div class="workspace">
      <div class="cards-col" id="cards-col">
        <div class="cards-intro">
          <h1>Cinq étapes pour votre vidéo</h1>
          <p class="hint">Répondez dans l'ordre que vous voulez. Rien n'est modifié dans vos fichiers.</p>
        </div>
        <ol class="cards" id="cards">
          <Carte n={1}><CarteDossier /></Carte>
          <Carte n={2}><CartePhotos /></Carte>
          <Carte n={3}><CarteMusique /></Carte>
          <Carte n={4}><CartePresentation /></Carte>
          <Carte n={5} last><CarteVideo /></Carte>
        </ol>
      </div>
      <aside class="side-col" aria-label="Votre diaporama"><VotreDiaporama /></aside>
    </div>
  {/if}
</div>

<!-- Annonces pour les lecteurs d'écran -->
<div class="visually-hidden" role="status" aria-live="polite">{app.live}</div>
<Notification />

{#if app.aboutOpen}<APropos />{/if}
{#if app.settingsOpen}<Parametres />{/if}
{#if app.presetFileOpen}<FichierPreset />{/if}
{#if app.forgetTarget}<OublierProjet />{/if}
{#if app.updateQuestionOpen}<MisesAJourQuestion />{/if}
{#if app.updateConfirmOpen}<MiseAJour />{/if}
{#if MockDialogs}<MockDialogs />{/if}
