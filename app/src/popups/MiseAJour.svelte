<script lang="ts">
  import Modal from "../components/Modal.svelte";
  import { formatSize, plainNotes, updatePercent } from "../lib/logic";
  import { app } from "../lib/store.svelte";

  // Confirmation avant tout téléchargement. Les notes sont affichées en TEXTE BRUT (jamais de
  // HTML) ; « Ignorer cette version » ne la propose plus automatiquement ; l'installation est
  // refusée pendant la création d'une vidéo.
  const info = $derived(app.updateAvailable);
  const percent = $derived(updatePercent(app.updateProgress));
  const phase = $derived(app.updateProgress?.phase);
  const busyRender = $derived(app.rendering);
  /** Faux sous Linux : la version est annoncée, mais aucun installateur n'est publié. */
  const installable = $derived(app.updateStatus?.supported ?? false);
</script>

{#if info || app.updateReady}
  <Modal title={app.updateReady ? "Mise à jour installée" : "Mise à jour disponible"} onclose={() => app.closeUpdateConfirm()}>
    {#if info}
      <p>
        <strong>Version {info.version}</strong>
        {#if info.prerelease}<span class="mini-pill is-warn">Bêta</span>{/if}
        <span class="hint">(vous avez la version {app.updateStatus?.current_version})</span>
      </p>
    {/if}
    {#if app.updateReady}
      <p role="status">La mise à jour est installée. Redémarrez CPAL Diaporama pour l'utiliser.</p>
    {:else if app.updateInstalling}
      <div
        class="progress-bar"
        role="progressbar"
        aria-label="Téléchargement de la mise à jour"
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={percent ?? undefined}
        aria-valuetext={phase === "install" ? "Installation" : percent === null ? "Téléchargement" : `${percent} %`}
      >
        <div class="progress-fill" style:width={`${phase === "install" ? 100 : (percent ?? 5)}%`}></div>
      </div>
      <p class="hint">
        {#if phase === "install"}
          Installation…
        {:else if app.updateProgress && app.updateProgress.downloaded > 0}
          Téléchargement… {formatSize(app.updateProgress.downloaded)}{app.updateProgress.total ? ` sur ${formatSize(app.updateProgress.total)}` : ""}
        {:else}
          Téléchargement…
        {/if}
      </p>
    {:else if info}
      {#if info.prerelease}
        <p class="notice is-warning" role="note">Version d'essai : elle peut contenir des erreurs.</p>
      {/if}
      {#if info.notes.trim()}
        <h3 class="field-label">Nouveautés</h3>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <pre class="update-notes" role="region" tabindex="0" aria-label="Notes de la version">{plainNotes(info.notes)}</pre>
      {/if}
      {#if !installable}
        <p class="hint">L'installation automatique n'est pas offerte sur ce système.</p>
      {:else if busyRender}
        <p class="hint">Une vidéo est en cours de création : l'installation sera possible à la fin.</p>
      {/if}
    {/if}
    {#if app.updateError}
      <p class="notice is-error" role="alert">{app.updateError}</p>
    {/if}
    {#snippet foot()}
      {#if app.updateReady}
        <button type="button" class="cpal-btn-secondary" onclick={() => app.closeUpdateConfirm()}>Plus tard</button>
        <button type="button" class="cpal-btn" data-autofocus onclick={() => void app.restartApp()}>Redémarrer maintenant</button>
      {:else if !app.updateInstalling}
        <button type="button" class="cpal-btn-secondary" onclick={() => void app.skipUpdate()}>Ignorer cette version</button>
        <button type="button" class="cpal-btn-secondary" onclick={() => app.closeUpdateConfirm()}>Plus tard</button>
        {#if installable}
          <button type="button" class="cpal-btn" data-autofocus disabled={busyRender} onclick={() => void app.installUpdate()}>
            Installer maintenant
          </button>
        {:else}
          <button type="button" class="cpal-btn" data-autofocus onclick={() => app.openReleases()}>Ouvrir la page des versions</button>
        {/if}
      {/if}
    {/snippet}
  </Modal>
{/if}
