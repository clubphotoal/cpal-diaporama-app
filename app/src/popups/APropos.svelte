<script lang="ts">
  import Volume2 from "@lucide/svelte/icons/volume-2";
  import Modal from "../components/Modal.svelte";
  import { api, type ExternalLink } from "../lib/api";
  import { app } from "../lib/store.svelte";

  const presetVersion = $derived.by(() => {
    const p = app.preset;
    if (!p || p.state === "absent") return "non installé";
    if (p.state === "unsupported") return `${p.available_version} (import manuel)`;
    return p.state === "update"
      ? `${p.installed_version} (${p.available_version} disponible)`
      : (p.installed_version ?? "");
  });

  function openLink(link: ExternalLink): void {
    api.openLink(link).catch((e) => app.toast(String(e.message ?? e)));
  }

  function close(): void {
    // Rien n'est conservé : une vérification en cours est annulée, les verdicts sont oubliés.
    if (app.soundCheckRunning) void app.cancelSoundCheck();
    app.soundCheckResults = null;
    app.soundCheckError = null;
    app.aboutOpen = false;
  }
</script>

<Modal title="À propos de CPAL Diaporama" onclose={close}>
  <dl class="about-grid">
    <dt>Application</dt>
    <dd>{app.info?.version ?? "…"}</dd>
    <dt>Paramètre d'export</dt>
    <dd>{presetVersion}</dd>
    <dt>Club photo AL</dt>
    <dd><button type="button" class="link-btn about-link" onclick={() => openLink("club")}>www.clubphotoal.com</button></dd>
    <dt>Nous écrire</dt>
    <dd><button type="button" class="link-btn about-link" onclick={() => openLink("contact")}>information@clubphotoal.com</button></dd>
    <dt>Code source</dt>
    <dd><button type="button" class="link-btn about-link" onclick={() => openLink("source")}>GitHub (licence GPL-3.0)</button></dd>
  </dl>
  <div class="row">
    <button type="button" class="cpal-btn-secondary" onclick={() => api.openReleases().catch((e) => app.toast(String(e.message ?? e)))}>
      Vérifier les mises à jour
    </button>
    <button type="button" class="cpal-btn-secondary" onclick={() => api.openLogs().catch((e) => app.toast(String(e.message ?? e)))}>
      Ouvrir les journaux
    </button>
    <button type="button" class="cpal-btn-secondary" onclick={() => app.clearCache()}>Vider le cache</button>
  </div>
  <p class="hint">« Vérifier les mises à jour » ouvre la page des versions dans votre navigateur.</p>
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
  <label class="cpal-checkbox-row">
    <input type="checkbox" checked={app.textLarge} onchange={(e) => app.setTextLarge(e.currentTarget.checked)} />
    Agrandir le texte
  </label>
  {#snippet foot()}
    <button type="button" class="cpal-btn" data-autofocus onclick={close}>Fermer</button>
  {/snippet}
</Modal>
