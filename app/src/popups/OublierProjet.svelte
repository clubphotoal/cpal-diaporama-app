<script lang="ts">
  import Modal from "../components/Modal.svelte";
  import { app } from "../lib/store.svelte";

  // « Retirer » un projet récent (D-41) : confirmation avant de supprimer les fichiers de
  // l'application pour ce dossier. Le dossier de photos n'est jamais touché.
  const target = $derived(app.forgetTarget);
</script>

{#if target}
  <Modal title="Oublier ce projet ?" onclose={() => app.cancelForget()}>
    <p>
      Vos titres, l'ordre et les réglages faits dans l'application pour « {target.name} » seront perdus. Le dossier de photos n'est
      pas touché.
    </p>
    {#snippet foot()}
      <button type="button" class="cpal-btn-secondary" data-autofocus onclick={() => app.cancelForget()}>Annuler</button>
      <button type="button" class="cpal-btn" onclick={() => void app.confirmForget()}>Oublier</button>
    {/snippet}
  </Modal>
{/if}
