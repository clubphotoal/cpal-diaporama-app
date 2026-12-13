<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Info from "@lucide/svelte/icons/info";
  import Play from "@lucide/svelte/icons/play";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import { api } from "../lib/api";
  import { backgroundName, endSummary, formatDuration, formatEta, formatSize, soundDetails } from "../lib/logic";
  import { app } from "../lib/store.svelte";

  const r = $derived(app.render);
  const pv = $derived(app.preview);
  const missing = $derived(app.missing);
  // Tauri : l'aperçu se lit dans l'application (protocole d'asset) ; sinon, application du système.
  const previewSrc = $derived(pv.path ? api.mediaUrl(pv.path) : null);
  const sound = $derived(r.sound);
  const folder = $derived(r.path ? r.path.replace(/[\\/][^\\/]*$/, "") : "");
</script>

{#if r.state === "running"}
  <p>Création de la vidéo en cours. Vous pouvez continuer à consulter vos choix, sans les modifier.</p>
  <div
    class="progress-bar"
    role="progressbar"
    aria-label="Création de la vidéo"
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={Math.round(r.pct)}
  >
    <div class="progress-fill" style={`width:${r.pct}%`}></div>
  </div>
  <div class="row" style="justify-content: space-between">
    <span>{Math.round(r.pct)} %{formatEta(r.eta)}</span>
    <button type="button" class="cpal-btn-secondary is-danger" onclick={() => app.cancelRender()}>Annuler</button>
  </div>
{:else if r.state === "done"}
  <div class="done-box" role="status">
    <strong><Check size={18} strokeWidth={2} class="i" aria-hidden="true" /> Votre vidéo est prête</strong>
    <span>{r.name}</span>
    <span class="hint">
      {folder}{r.duration !== null ? ` · ${formatDuration(r.duration)}` : ""}{r.size !== null ? ` · ${formatSize(r.size)}` : ""}
    </span>
  </div>
  {#if sound}
    <!-- Bilan sonore (jamais bloquant) : icône ▲ + texte, jamais la couleur seule. -->
    <div class="sound-line" role="status">
      <span class="hint">Son</span>
      {#if sound.anomalies.length === 0}
        <span class="sound-ok"><Check size={14} strokeWidth={2.5} class="i" aria-hidden="true" />{sound.status}</span>
      {:else}
        <span class="sound-warn"><TriangleAlert size={14} strokeWidth={2} class="i" aria-hidden="true" />{sound.status}</span>
        <ul class="sound-anomalies">
          {#each sound.anomalies as anomaly (anomaly.code)}
            <li><span aria-hidden="true">▲</span> {anomaly.message}</li>
          {/each}
        </ul>
      {/if}
      <details class="sound-details">
        <summary>Détails techniques</summary>
        <p>{soundDetails(sound)}</p>
      </details>
    </div>
  {/if}
  <div class="row">
    <button type="button" class="cpal-btn" data-autofocus onclick={() => app.playVideo()}>
      <Play size={16} strokeWidth={2} class="i" aria-hidden="true" /> Lire
    </button>
    <button type="button" class="cpal-btn-secondary" onclick={() => app.revealVideo()}>Afficher dans {app.fileManager}</button>
    <button type="button" class="link-btn" onclick={() => app.create()}>Créer une autre version…</button>
  </div>
{:else}
  {#if r.state === "cancelled"}
    <div class="notice" role="status">
      <Info size={18} strokeWidth={2} class="i" aria-hidden="true" />
      <div>Création annulée. Aucun fichier n'a été laissé.</div>
    </div>
  {:else if r.state === "error"}
    <div class="notice is-error" role="alert">
      <TriangleAlert size={18} strokeWidth={2} class="i" aria-hidden="true" />
      <div>{r.message ?? "La création a échoué."} Aucun fichier n'a été laissé.</div>
    </div>
  {/if}
  <p>Vous pouvez d'abord vérifier le résultat avec un aperçu rapide (facultatif), puis créer la vidéo.</p>
  <div class="facts">
    <span>Fond : <b>{backgroundName(app.presentation.background)}</b></span>
    <span>Page de fin : <b>{endSummary(app.end)}</b></span>
  </div>
  {#if missing.length}
    <div class="notice is-warning">
      <TriangleAlert size={18} strokeWidth={2} class="i" aria-hidden="true" />
      <div>
        Avant de créer la vidéo : {missing.map((x) => (x.action ? x.action.toLowerCase() : x.label)).join(" ; ")}.
      </div>
    </div>
  {/if}
  {#if pv.state === "running"}
    <div
      class="progress-bar"
      role="progressbar"
      aria-label="Aperçu en préparation"
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={Math.round(pv.pct)}
    >
      <div class="progress-fill" style={`width:${pv.pct}%`}></div>
    </div>
    <span class="hint">Préparation de l'aperçu… {Math.round(pv.pct)} %</span>
  {:else if pv.state === "ready"}
    <div class="ok-line">
      <Check size={18} strokeWidth={2} class="i" aria-hidden="true" /> Aperçu prêt
      {#if !previewSrc}
        <button type="button" class="cpal-btn-secondary" onclick={() => app.playPreview()}>
          <Play size={16} strokeWidth={2} class="i" aria-hidden="true" /> Lire l'aperçu
        </button>
      {/if}
    </div>
    {#if previewSrc}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video class="preview-player" controls preload="metadata" src={previewSrc} aria-label="Aperçu de la vidéo"></video>
    {/if}
  {/if}
  <div class="row">
    <button type="button" class="cpal-btn-secondary" disabled={pv.state === "running" || app.rendering} onclick={() => app.startPreview()}>
      Aperçu 540p
    </button>
    <button type="button" class="cpal-btn" disabled={pv.state === "running" || app.rendering} onclick={() => app.create()}>Créer la vidéo…</button>
  </div>
{/if}
