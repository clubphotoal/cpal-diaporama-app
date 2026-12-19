<script lang="ts">
  import Volume2 from "@lucide/svelte/icons/volume-2";
  import Modal from "../components/Modal.svelte";
  import { app } from "../lib/store.svelte";

  let author = $state(app.defaultAuthor);

  function close(): void {
    // Échap ne déclenche pas `change` : la saisie en cours est enregistrée ici.
    void app.setDefaultAuthor(author);
    // Rien n'est conservé : une vérification en cours est annulée, les verdicts sont oubliés.
    if (app.soundCheckRunning) void app.cancelSoundCheck();
    app.soundCheckResults = null;
    app.soundCheckError = null;
    app.settingsOpen = false;
  }
</script>

<Modal title="Paramètres" onclose={close}>
  <div class="field-row">
    <label class="field-label" for="default-author">Auteur par défaut</label>
    <input
      class="cpal-input"
      id="default-author"
      bind:value={author}
      placeholder="Nom de l'auteur"
      aria-describedby="default-author-hint"
      data-autofocus
      onchange={() => void app.setDefaultAuthor(author)}
    />
    <span class="hint" id="default-author-hint">
      Proposé pour chaque nouveau diaporama, à la place de l'auteur trouvé dans les photos. Vous pouvez le changer dans chaque diaporama.
      Laissez vide pour utiliser l'auteur des photos.
    </span>
  </div>
  <!-- Contrôle a posteriori : lit l'étiquette cpal-loudness ou mesure le son. La sélection des
       fichiers se fait dans la boîte native ouverte par Rust ; rien n'est conservé. -->
  <h3 class="field-label">Niveau sonore</h3>
  <p class="hint">Le volume de chaque vidéo est ajusté automatiquement au niveau du club. Pour contrôler des vidéos déjà produites :</p>
  <div class="row">
    {#if app.soundCheckRunning}
      <span class="hint" role="status">
        Vérification…{app.soundCheckProgress
          ? ` ${Math.min(app.soundCheckProgress.done + 1, app.soundCheckProgress.total)}/${app.soundCheckProgress.total}`
          : ""}
      </span>
      <button type="button" class="cpal-btn-secondary" onclick={() => app.cancelSoundCheck()}>Annuler</button>
    {:else}
      <button type="button" class="cpal-btn-secondary" onclick={() => void app.checkVideosSound()}>
        <Volume2 size={16} strokeWidth={2} class="i" aria-hidden="true" /> Vérifier le son de vidéos…
      </button>
    {/if}
  </div>
  {#if app.soundCheckError}
    <p class="hint" role="alert">{app.soundCheckError}</p>
  {/if}
  {#if app.soundCheckResults}
    <ul class="sound-check-results" role="status" aria-label="Son des vidéos vérifiées">
      {#each app.soundCheckResults as result, i (i)}
        <li>
          {#if result.anomalies.length > 0}<span class="sound-check-warn" aria-hidden="true">▲</span>{/if}
          <strong>{result.name}</strong> : {result.verdict}
        </li>
      {/each}
    </ul>
  {/if}
  {#snippet foot()}
    <button type="button" class="cpal-btn" onclick={close}>Fermer</button>
  {/snippet}
</Modal>
