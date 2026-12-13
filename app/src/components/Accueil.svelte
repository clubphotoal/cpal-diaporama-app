<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Download from "@lucide/svelte/icons/download";
  import FolderIcon from "@lucide/svelte/icons/folder";
  import { plural } from "../lib/logic";
  import { app } from "../lib/store.svelte";

  const cmd = $derived(app.os === "macos" ? "Cmd" : "Ctrl");
  const state = $derived(app.preset?.state ?? "absent");
  const installed = $derived(app.preset?.installed_version ?? "");
  const available = $derived(app.preset?.available_version ?? "");

  const dateFormat = new Intl.DateTimeFormat("fr-CA", { day: "numeric", month: "long", year: "numeric" });
  const modified = (iso: string): string => {
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? "" : ` · modifié le ${dateFormat.format(d)}`;
  };
</script>

<main class="home" id="home">
  <div class="home-inner">
    <div>
      <h1>Bienvenue dans CPAL Diaporama</h1>
      <p class="lead">Transformez vos photos retouchées dans Lightroom en vidéo, en trois étapes.</p>
    </div>

    <section
      class={`panel preset ${state === "installed" ? "is-ok" : state === "update" ? "is-update" : "is-absent"}`}
      aria-labelledby="preset-h"
    >
      <div class="badge" aria-hidden="true">
        {#if state === "installed"}<Check size={22} strokeWidth={2} class="i" />{:else}<Download size={22} strokeWidth={2} class="i" />{/if}
      </div>
      <div class="body">
        {#if state === "unsupported"}
          <h2 id="preset-h">Le paramètre d'export Lightroom s'importe à la main</h2>
          <p class="hint" style="font-size: 0.9375rem">
            Lightroom Classic n'existe pas sur ce système : enregistrez le fichier du paramètre, puis importez-le dans Lightroom.
          </p>
          <div class="row">
            <button type="button" class="cpal-btn-secondary" onclick={() => (app.presetFileOpen = true)}>Enregistrer le fichier du paramètre…</button>
          </div>
        {:else if state === "absent"}
          <h2 id="preset-h">Le paramètre d'export Lightroom n'est pas encore installé</h2>
          <p class="hint" style="font-size: 0.9375rem">À faire une seule fois. Il règle tout pour vous : taille, qualité, numérotation des photos.</p>
          <div class="row">
            <button type="button" class="cpal-btn" onclick={() => app.installPreset()}>Installer le paramètre d'export Lightroom</button>
            <button type="button" class="cpal-btn-secondary" onclick={() => (app.presetFileOpen = true)}>Enregistrer le fichier du paramètre…</button>
          </div>
        {:else if state === "installed"}
          <h2 id="preset-h">Le paramètre d'export est installé (version {installed})</h2>
          <p class="hint" style="font-size: 0.9375rem">
            Redémarrez Lightroom Classic pour le voir dans Fichier › Exporter avec les paramètres prédéfinis › CPAL Diaporama.
          </p>
          <div class="row">
            <button type="button" class="link-btn" onclick={() => (app.presetFileOpen = true)}>Enregistrer le fichier du paramètre…</button>
          </div>
        {:else}
          <h2 id="preset-h">Une nouvelle version du paramètre est disponible ({available})</h2>
          <p class="hint" style="font-size: 0.9375rem">
            Vous avez la version {installed}. Mettez-la à jour, puis redémarrez Lightroom Classic.
          </p>
          <div class="row">
            <button type="button" class="cpal-btn" onclick={() => app.installPreset()}>Mettre à jour le paramètre d'export</button>
            <button type="button" class="cpal-btn-secondary" onclick={() => (app.presetFileOpen = true)}>Enregistrer le fichier du paramètre…</button>
          </div>
        {/if}
      </div>
    </section>

    <ol class="steps" aria-label="Mode d'emploi en trois étapes">
      <li class="step">
        <div class="step-head"><span class="q-num" aria-hidden="true">1</span> Installer le paramètre</div>
        <div class="step-art" aria-hidden="true">
          <svg viewBox="0 0 200 110" fill="none" stroke="currentColor" style="color: var(--text-2)" stroke-width="2" stroke-linejoin="round" stroke-linecap="round">
            <path d="M52 14h46l20 20v62H52z" fill="var(--bg-panel)" /><path d="M98 14v20h20" />
            <text x="85" y="66" font-size="11" text-anchor="middle" fill="var(--text)" stroke="none" font-family="sans-serif">.lrtemplate</text>
            <path d="M150 40v34m0 0-11-11m11 11 11-11" stroke="var(--success)" stroke-width="3" />
          </svg>
        </div>
        <p>Une seule fois : cliquez sur <b>Installer le paramètre d'export Lightroom</b> ci-dessus, puis redémarrez Lightroom Classic.</p>
      </li>
      <li class="step">
        <div class="step-head"><span class="q-num" aria-hidden="true">2</span> Exporter depuis Lightroom</div>
        <div class="step-art" aria-hidden="true">
          <div class="mock-menu"><div>Fichier</div><div class="sub">Exporter avec les paramètres prédéfinis</div><div class="sub2 on">CPAL Diaporama</div></div>
        </div>
        <p>
          Dans Lightroom : sélectionnez la collection (<b>{cmd} + A</b> pour tout sélectionner), puis
          <b>Fichier › Exporter avec les paramètres prédéfinis › CPAL Diaporama</b>. Créez un <b>nouveau dossier</b> pour ce diaporama.
        </p>
      </li>
      <li class="step">
        <div class="step-head"><span class="q-num" aria-hidden="true">3</span> Choisir le dossier ici</div>
        <div class="step-art" aria-hidden="true">
          <div class="mock-app">
            <div class="f"><FolderIcon size={16} strokeWidth={2} class="i" style="width: 16px; height: 16px; flex: none" /> Images › CPAL Diaporama › Sortie d'automne</div>
            <div class="b">Choisir le dossier d'images…</div>
          </div>
        </div>
        <p>
          Dans CPAL Diaporama, cliquez sur <b>Nouveau diaporama</b>, puis sur <b>Choisir le dossier d'images…</b> et sélectionnez
          le dossier créé à l'étape 2.
        </p>
      </li>
    </ol>

    <div class="row"><button type="button" class="cpal-btn lg" id="new-project-btn" onclick={() => app.newProject()}>Nouveau diaporama</button></div>

    <section class="panel" aria-labelledby="rec-h">
      <h2 class="section-title" id="rec-h">Projets récents</h2>
      {#if app.recents.length === 0}
        <p class="hint">Aucun projet pour l'instant.</p>
      {:else}
        <ul class="recent">
          {#each app.recents as r, i (r.source_folder)}
            <li>
              <FolderIcon size={22} strokeWidth={2} class="i" aria-hidden="true" />
              <div class="info">
                <strong style="font-weight: 600">{r.name}</strong>
                <small>{plural(r.photo_count, "photo", "photos")}{modified(r.modified_at)}</small>
              </div>
              <div class="acts">
                <button type="button" class="cpal-btn-secondary" id={`recent-open-${i}`} aria-label={`Ouvrir ${r.name}`} onclick={() => app.openRecent(r)}>Ouvrir</button>
                <button type="button" class="cpal-btn-secondary" aria-label={`Retirer ${r.name} de la liste`} onclick={() => app.askForget(r)}>Retirer</button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  </div>
</main>
