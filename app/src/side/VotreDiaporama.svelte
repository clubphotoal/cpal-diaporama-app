<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import Circle from "@lucide/svelte/icons/circle";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import { backgroundName, formatDuration, plural, titleOf } from "../lib/logic";
  import { app, type StageTab } from "../lib/store.svelte";
  import Stage from "./Stage.svelte";

  const TABS: Array<[StageTab, string]> = [
    ["title", "Page titre"],
    ["photo", "Photo"],
    ["end", "Page de fin"],
  ];
  const STAGE_LABEL: Record<StageTab, string> = { title: "la page titre", photo: "la photo", end: "la page de fin" };

  const miss = $derived(app.missing.length);
  const photo = $derived(app.stagePhoto);
  const n = $derived(app.photoCount);
  const duration = $derived(app.music && !app.stats.tooShort);

  // Onglets : flèches gauche/droite, Début, Fin (patron ARIA « tabs »).
  function onKeydown(e: KeyboardEvent): void {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    const ids = TABS.map(([v]) => v);
    const i = ids.indexOf(app.stageTab);
    const next =
      ids[e.key === "Home" ? 0 : e.key === "End" ? ids.length - 1 : (i + (e.key === "ArrowRight" ? 1 : -1) + ids.length) % ids.length];
    app.setStageTab(next);
    void app.focusId(`stab-${next}`);
  }
</script>

<div class="side-head">
  <h2>Votre diaporama</h2>
  {#if miss}
    <span class="pill is-warn">{miss === 1 ? "1 élément manquant" : `${miss} éléments manquants`}</span>
  {:else}
    <span class="pill is-ok"><Check size={14} strokeWidth={2} aria-hidden="true" class="i" /> Prêt à générer</span>
  {/if}
</div>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="stage-tabs" role="tablist" aria-label="Aperçu" onkeydown={onKeydown}>
  {#each TABS as [value, label] (value)}
    <button
      type="button"
      role="tab"
      id={`stab-${value}`}
      aria-selected={app.stageTab === value}
      aria-controls="stage-panel"
      tabindex={app.stageTab === value ? 0 : -1}
      onclick={() => app.setStageTab(value)}>{label}</button
    >
  {/each}
</div>
<div
  class="stage"
  class:is-black={app.presentation.background === "black"}
  id="stage-panel"
  role="tabpanel"
  aria-labelledby={`stab-${app.stageTab}`}
  aria-label={`Aperçu de ${STAGE_LABEL[app.stageTab]}`}
>
  <Stage tab={app.stageTab} {photo} />
</div>
<div class="stage-caption">
  {#if app.stageTab === "photo"}
    <span>
      {#if photo && !titleOf(photo).trim()}Cette photo n'a pas de titre : rien n'est affiché.
      {:else if app.presentation.show_photo_titles}Titre dans la marge, sans fond, jamais sur la photo.
      {:else}Titres masqués.{/if}
    </span>
    <span class="pager">
      <button type="button" aria-label="Photo précédente" disabled={app.index <= 0} onclick={() => app.pager(-1)}>
        <ChevronLeft size={16} strokeWidth={2} aria-hidden="true" />
      </button>
      <span aria-live="off">{n ? app.index + 1 : 0} / {n}</span>
      <button type="button" aria-label="Photo suivante" disabled={app.index >= n - 1} onclick={() => app.pager(1)}>
        <ChevronRight size={16} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  {:else if app.stageTab === "end"}
    <span>
      {#if app.end.shown}Texte choisi, puis crédit de la musique s'il est confirmé.
      {:else if !app.end.on}Page de fin désactivée : la vidéo se termine sur un {backgroundName(app.presentation.background)}.
      {:else}Rien à afficher : ajoutez un texte ou confirmez la musique.{/if}
    </span>
  {:else}
    <span>La page titre porte le titre et l'auteur du diaporama.</span>
  {/if}
</div>
<p class="duration-line">
  {#if duration}
    Durée de la vidéo : <b>{formatDuration(app.stats.total)}</b> · {plural(n, "photo", "photos")}
  {:else}
    Durée de la vidéo : à calculer avec la musique
  {/if}
</p>
<ul class="checklist" aria-label="Ce qu'il reste à faire">
  {#each app.items as item (item.card)}
    <li class={item.state}>
      <button
        type="button"
        aria-label={item.shortcut
          ? `${item.label} : ${item.detail}. ${item.shortcut === "showSuggested" ? "Afficher les titres suggérés" : "Afficher les photos sans titre"}`
          : undefined}
        onclick={() => app.runShortcut(item)}
      >
        <span class="ic" aria-hidden="true">
          {#if item.state === "ok"}<Check size={14} strokeWidth={2.6} class="i" />
          {:else if item.state === "warn"}<TriangleAlert size={14} strokeWidth={2.6} class="i" />
          {:else}<Circle size={14} strokeWidth={2.6} class="i" />{/if}
        </span>
        <span class="lbl"><span>{item.label}</span><small>{item.detail}</small></span>
      </button>
    </li>
  {/each}
</ul>
<div class="side-foot">
  <button type="button" class="cpal-btn lg block" onclick={() => app.runPrimary()}>{app.primary.label}</button>
</div>
