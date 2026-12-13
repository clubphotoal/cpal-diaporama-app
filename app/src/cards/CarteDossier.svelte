<script lang="ts">
  import FolderIcon from "@lucide/svelte/icons/folder";
  import Info from "@lucide/svelte/icons/info";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import Check from "@lucide/svelte/icons/check";
  import Upload from "@lucide/svelte/icons/upload";
  import { plural } from "../lib/logic";
  import { app } from "../lib/store.svelte";

  const folder = $derived(app.folder);
  const outOfSequence = $derived(app.kept.filter((p) => p.out_of_sequence).length);
</script>

{#if !folder}
  <p>Choisissez le dossier que Lightroom a créé lors de l'export de votre collection.</p>
  <div class="row">
    <button type="button" class="cpal-btn" data-autofocus onclick={() => app.pickFolder()}>
      <FolderIcon size={18} strokeWidth={2} class="i" aria-hidden="true" /> Choisir le dossier d'images…
    </button>
  </div>
  <button
    type="button"
    class="dropzone"
    aria-label="Glissez un dossier ici, ou cliquez pour choisir un dossier"
    onclick={() => app.pickFolder()}
  >
    <Upload size={30} strokeWidth={2} class="i" aria-hidden="true" />
    <strong>Glissez un dossier ici</strong>
    <span>ou cliquez pour le choisir</span>
  </button>
  <p class="hint">
    Vous n'avez pas encore exporté vos photos ?
    <button type="button" class="link-btn" onclick={() => app.goHome()}>Voir le mode d'emploi</button>
  </p>
{:else}
  <div class="selection-box">
    <FolderIcon size={22} strokeWidth={2} class="i" aria-hidden="true" />
    <div class="selection-info">
      <span class="selection-name">{folder.name}</span>
      <span class="selection-path" title={folder.path}>{folder.path}</span>
    </div>
  </div>
  <div class="row">
    <button type="button" class="cpal-btn-secondary" onclick={() => app.pickFolder()}>Changer de dossier…</button>
    <button type="button" class="cpal-btn-secondary" onclick={() => app.reread()}>Relire le dossier</button>
  </div>
  {#if app.photoCount === 0}
    <div class="notice is-warning" role="alert">
      <TriangleAlert size={18} strokeWidth={2} class="i" aria-hidden="true" />
      <div>
        Ce dossier ne contient aucune photo JPEG. Exportez votre collection depuis Lightroom avec le paramètre « CPAL
        Diaporama ».
      </div>
    </div>
  {:else}
    <div class="ok-line"><Check size={18} strokeWidth={2} class="i" aria-hidden="true" /> <span>{plural(app.photoCount, "photo", "photos")}</span></div>
  {/if}
  {#if folder.ignored > 0}
    <div class="notice">
      <Info size={18} strokeWidth={2} class="i" aria-hidden="true" />
      <div>{plural(folder.ignored, "fichier ignoré", "fichiers ignorés")} (non JPEG)</div>
    </div>
  {/if}
  {#if outOfSequence > 0}
    <div class="notice is-warning">
      <TriangleAlert size={18} strokeWidth={2} class="i" aria-hidden="true" />
      <div>
        <span>
          {plural(outOfSequence, "fichier ne suit", "fichiers ne suivent")} pas la numérotation de Lightroom (ancien export,
          autre image). {outOfSequence > 1 ? "Ils sont placés" : "Il est placé"} à la fin et signalé{outOfSequence > 1 ? "s" : ""}.
        </span>
        <button type="button" class="cpal-btn-secondary" onclick={() => app.ignoreOutOfSequence()}>Les ignorer</button>
      </div>
    </div>
  {/if}
{/if}
