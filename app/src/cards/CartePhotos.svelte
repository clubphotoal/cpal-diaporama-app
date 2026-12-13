<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import Lightbulb from "@lucide/svelte/icons/lightbulb";
  import X from "@lucide/svelte/icons/x";
  import Photo from "../components/Photo.svelte";
  import { hasTitle, titleOf } from "../lib/logic";
  import { app } from "../lib/store.svelte";

  const SORTS = [
    ["dossier", "Ordre du dossier"],
    ["date", "Date de prise de vue"],
    ["nom", "Nom du fichier"],
    ["alea", "Aléatoire"],
  ] as const;

  const untitledView = $derived(app.filter === "untitled");
  const suggestedView = $derived(app.filter === "suggested");
  /** Vue filtrée (« Sans titre » ou « Titres suggérés ») : pas de réordonnancement. */
  const filtered = $derived(app.filter !== "all");
  const info = $derived(app.filterInfo);
  const total = $derived(app.photoCount);

  // Glisser-déposer par événements pointeur plutôt que HTML5 : sous Windows (WebView2), le
  // dépôt de fichiers natif de Tauri (`dragDropEnabled`) empêche les `dragover`/`drop`
  // internes (même choix que `steps/OrdrePhotos.svelte` de CPAL Vidéo).
  const DRAG_THRESHOLD_PX = 6;
  const EDGE_PX = 48;
  let dragging = $state<string | null>(null);
  let target = $state<{ file: string; after: boolean } | null>(null);
  let start: { id: number; x: number; y: number; file: string } | null = null;
  let suppressClick = false;

  function tileAt(x: number, y: number): HTMLElement | null {
    return document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-file]") ?? null;
  }

  function onPointerDown(e: PointerEvent, file: string): void {
    if (filtered || e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    start = { id: e.pointerId, x: e.clientX, y: e.clientY, file };
  }

  function onPointerMove(e: PointerEvent): void {
    if (!start || e.pointerId !== start.id) return;
    if (dragging === null) {
      if (Math.hypot(e.clientX - start.x, e.clientY - start.y) < DRAG_THRESHOLD_PX) return;
      dragging = start.file;
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    }
    e.preventDefault();
    const tile = tileAt(e.clientX, e.clientY);
    if (tile && tile.dataset.file !== dragging) {
      const r = tile.getBoundingClientRect();
      target = { file: tile.dataset.file as string, after: e.clientX > r.left + r.width / 2 };
    } else {
      target = null;
    }
    // Liste longue : la colonne défile près de ses bords.
    const col = document.getElementById("cards-col");
    if (col) {
      const r = col.getBoundingClientRect();
      if (e.clientY < r.top + EDGE_PX) col.scrollBy(0, -14);
      else if (e.clientY > r.bottom - EDGE_PX) col.scrollBy(0, 14);
    }
  }

  function endDrag(): void {
    start = null;
    dragging = null;
    target = null;
  }

  function onPointerUp(e: PointerEvent): void {
    if (!start || e.pointerId !== start.id) return;
    const moved = dragging;
    const drop = target;
    suppressClick = moved !== null;
    endDrag();
    if (moved && drop) app.dropMove(moved, drop.file, drop.after);
  }
</script>

{#if app.photoCount === 0}
  <p class="hint">Aucune photo pour l'instant. Choisissez d'abord un dossier d'images.</p>
  <div class="row">
    <button type="button" class="cpal-btn-secondary" onclick={() => app.setOpen(1, true)}>Aller au dossier d'images</button>
  </div>
{:else}
  <div class="toolbar">
    <div class="segmented" role="radiogroup" aria-label="Photos à afficher">
      <label class="cpal-radio-row" class:is-on={!filtered}>
        <input
          type="radio"
          name="pfilter"
          id="filter-all"
          checked={!filtered}
          onchange={() => app.showAll()}
        />
        <span>Toutes ({info.all})</span>
      </label>
      <label class="cpal-radio-row" class:is-on={untitledView}>
        <input
          type="radio"
          name="pfilter"
          checked={untitledView}
          disabled={info.untitledDisabled}
          onchange={() => app.showUntitled()}
        />
        <span>Sans titre ({info.untitled})</span>
      </label>
      <label class="cpal-radio-row" class:is-on={suggestedView}>
        <input
          type="radio"
          name="pfilter"
          checked={suggestedView}
          disabled={info.suggestedDisabled}
          onchange={() => app.showSuggested()}
        />
        <span>Titres suggérés ({info.suggested})</span>
      </label>
    </div>
    <label class="field-label" for="sort">Trier :</label>
    <select
      class="cpal-select"
      id="sort"
      disabled={filtered}
      value={app.sort}
      onchange={(e) => app.applySort(e.currentTarget.value as (typeof SORTS)[number][0])}
    >
      {#each SORTS as [value, label] (value)}<option {value}>{label}</option>{/each}
      {#if app.sort === "perso"}<option value="perso" selected disabled>Ordre personnalisé</option>{/if}
    </select>
    <button
      type="button"
      class="cpal-btn-secondary"
      disabled={app.sort === "dossier" || filtered}
      onclick={() => app.applySort("dossier")}>Revenir à l'ordre du dossier</button
    >
  </div>
  <div class="row filter-row">
    <button
      type="button"
      class="cpal-btn-secondary"
      id="suggest-btn"
      disabled={app.untitledCount === 0 || app.suggesting}
      onclick={() => app.suggestTitles()}
    >
      <Lightbulb size={16} strokeWidth={2} class="i" aria-hidden="true" /> Suggérer les titres manquants
    </button>
    {#if suggestedView}
      <button type="button" class="cpal-btn-secondary" id="accept-all-btn" disabled={app.suggestedCount === 0} onclick={() => app.acceptAllSuggested()}>
        <Check size={16} strokeWidth={2} class="i" aria-hidden="true" /> Valider tous les titres suggérés
      </button>
    {/if}
    <span class="hint" hidden={!info.text}>{info.text}</span>
    <button type="button" class="link-btn" hidden={!info.canRefresh} onclick={() => app.refreshFilter()}>
      Actualiser la liste
    </button>
  </div>
  {#if !(filtered && app.tiles.length === 0)}
    <p class="hint">
      {#if suggestedView}
        Ces titres ont été proposés d'après les mots-clés, les légendes et les lieux de Lightroom. Vérifiez-les : « Valider »
        les garde, ou modifiez le titre directement. Rien n'est écrit dans vos fichiers.
      {:else if untitledView}
        Saisissez un titre sous chaque photo. Une photo reste affichée après sa saisie ; « Actualiser la liste » la retire de
        cette vue.
      {:else}
        Glissez une photo pour la déplacer, ou utilisez les flèches sous chaque photo. Le titre se modifie directement. «
        Retirer » (la croix) enlève la photo du diaporama sans toucher au fichier.
      {/if}
    </p>
  {/if}
  {#if filtered && app.tiles.length === 0}
    <div class="empty-state">
      <p><strong>{suggestedView ? "Aucun titre suggéré à valider." : "Toutes les photos ont un titre."}</strong></p>
      <div class="row">
        <button type="button" class="cpal-btn" id="show-all-btn" onclick={() => app.showAll()}>Voir toutes les photos</button>
      </div>
    </div>
  {:else}
    <ul class="grid" id="grid" aria-label={suggestedView ? "Photos à titre suggéré" : untitledView ? "Photos sans titre" : "Photos du diaporama"}>
      {#each app.tiles as { photo: p, position: pos } (p.file)}
        {@const t = titleOf(p)}
        <li
          class="tile"
          class:is-dragging={dragging === p.file}
          class:drop-before={target?.file === p.file && !target.after}
          class:drop-after={target?.file === p.file && target.after}
          data-file={p.file}
        >
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="thumb"
            onpointerdown={(e) => onPointerDown(e, p.file)}
            onpointermove={onPointerMove}
            onpointerup={onPointerUp}
            onpointercancel={endDrag}
            onclickcapture={(e) => {
              if (suppressClick) {
                suppressClick = false;
                e.stopPropagation();
              }
            }}
            ondblclick={() => {
              app.previewIdx = pos - 1;
              app.stageTab = "photo";
            }}
          >
            <Photo file={p.file} width={p.width} height={p.height} />
            <span class="num" aria-hidden="true">{pos}</span>
            <button
              type="button"
              class="rm"
              aria-label={`Retirer la photo ${pos} du diaporama`}
              title="Retirer du diaporama (le fichier n'est pas supprimé)"
              onclick={() => app.remove(p.file)}
            >
              <X size={14} strokeWidth={2} class="i" aria-hidden="true" />
            </button>
          </div>
          <label class="visually-hidden" for={`t-${p.file}`}>Titre de la photo {pos}</label>
          <input
            class="cpal-input tinput"
            id={`t-${p.file}`}
            value={t}
            placeholder="Ajouter un titre"
            autocomplete="off"
            oninput={(e) => app.setPhotoTitle(p.file, e.currentTarget.value)}
            onfocus={() => {
              app.previewIdx = pos - 1;
              app.stageTab = "photo";
            }}
          />
          {#if p.title_suggested}
            <button type="button" class="cpal-btn-secondary tile-accept" aria-label={`Valider le titre suggéré de la photo ${pos}`} onclick={() => app.acceptSuggested(p.file)}>
              <Check size={14} strokeWidth={2} class="i" aria-hidden="true" /> Valider
            </button>
          {/if}
          <div class="tile-foot">
            <div class="tile-tags">
              <span class="mini-pill is-warn" hidden={hasTitle(p)}>sans titre</span>
              {#if p.title_suggested}
                <span class="mini-pill is-info"><Lightbulb size={12} strokeWidth={2} class="i" aria-hidden="true" /> Titre suggéré</span>
              {:else if suggestedView}
                <span class="mini-pill is-ok"><Check size={12} strokeWidth={2} class="i" aria-hidden="true" /> titre validé</span>
              {/if}
              {#if untitledView}
                <span class="mini-pill is-ok" hidden={!hasTitle(p)}><Check size={12} strokeWidth={2} class="i" aria-hidden="true" /> titre ajouté</span>
              {/if}
              {#if p.out_of_sequence}<span class="mini-pill is-warn">hors séquence</span>{/if}
              {#if p.non_srgb}<span class="mini-pill is-warn">profil non sRGB</span>{/if}
              {#if p.is_new}<span class="mini-pill is-info">nouvelle</span>{/if}
            </div>
            {#if !filtered}
              <div class="mv">
                <button type="button" aria-label={`Déplacer la photo ${pos} avant`} disabled={pos === 1} onclick={() => app.move(p.file, -1)}>
                  <ChevronLeft size={14} strokeWidth={2} class="i" aria-hidden="true" />
                </button>
                <button type="button" aria-label={`Déplacer la photo ${pos} après`} disabled={pos === total} onclick={() => app.move(p.file, 1)}>
                  <ChevronRight size={14} strokeWidth={2} class="i" aria-hidden="true" />
                </button>
              </div>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
{/if}
