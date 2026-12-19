<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Info from "@lucide/svelte/icons/info";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import {
    backgroundName,
    CORNER_CLASS,
    CORNER_LABEL,
    END_MAX_CHARS,
    END_MAX_LINES,
    END_SUGGESTIONS,
    plural,
  } from "../lib/logic";
  import { app } from "../lib/store.svelte";
  import type { PhotoTitleCorner } from "../lib/types";

  const CORNERS = Object.keys(CORNER_CLASS) as PhotoTitleCorner[];
  const lightroom = $derived(app.credits === "lightroom");
  const authors = $derived(app.authors);
  const multi = $derived(lightroom && authors.length > 1);
  const none = $derived(lightroom && authors.length === 0);
  /** L'auteur vient des « Paramètres » : rien à confirmer ni à saisir. */
  const usesDefault = $derived(app.defaultAuthor !== "" && app.slideshow.author === app.defaultAuthor);
  const bg = $derived(app.presentation.background);
  const end = $derived(app.end);
  const endText = $derived(app.presentation.end_page.text);

  // Trois lignes au plus : les suivantes sont coupées dès la saisie (le curseur reste dans le champ).
  function onEndInput(e: Event & { currentTarget: HTMLTextAreaElement }): void {
    const el = e.currentTarget;
    const lines = el.value.replace(/\r/g, "").split("\n");
    if (lines.length > END_MAX_LINES) el.value = lines.slice(0, END_MAX_LINES).join("\n");
    app.setEndText(el.value);
  }
</script>

<h3 style="font-size: 1rem; font-weight: 600" id="bg-h">Fond</h3>
<div class="segmented" role="radiogroup" aria-labelledby="bg-h">
  <label class="cpal-radio-row" class:is-on={bg === "white"}>
    <input type="radio" name="bg" checked={bg === "white"} onchange={() => app.setBackground("white")} /> Blanc (texte noir)
  </label>
  <label class="cpal-radio-row" class:is-on={bg === "black"}>
    <input type="radio" name="bg" checked={bg === "black"} onchange={() => app.setBackground("black")} /> Noir (texte blanc)
  </label>
</div>
<p class="hint">
  S'applique à toute la vidéo : pages, photos, fondus {bg === "black" ? "depuis et vers le noir" : "depuis et vers le blanc"}. Les
  fenêtres de l'application ne changent pas.
</p>

<div class="segmented" role="radiogroup" aria-label="D'où viennent les titres et l'auteur ?">
  <label class="cpal-radio-row" class:is-on={lightroom}>
    <input type="radio" name="mode" checked={lightroom} onchange={() => app.setCredits("lightroom")} /> Titres et auteur de Lightroom
  </label>
  <label class="cpal-radio-row" class:is-on={!lightroom}>
    <input type="radio" name="mode" checked={!lightroom} onchange={() => app.setCredits("manual")} /> Saisir moi-même
  </label>
</div>
{#if !lightroom}
  <p class="hint">Les titres de Lightroom sont mis de côté. Saisissez le titre de chaque photo dans la carte Photos.</p>
{/if}

<h3 style="font-size: 1rem; font-weight: 600">Page titre</h3>
<div class="field-row">
  <label class="field-label" for="dt">Titre du diaporama</label>
  <input
    class="cpal-input"
    id="dt"
    value={app.slideshow.title}
    placeholder="Titre du diaporama"
    oninput={(e) => app.setSlideshowField("title", e.currentTarget.value)}
  />
</div>
<div class="field-row">
  <label class="field-label" for="da">Auteur du diaporama</label>
  <input
    class="cpal-input"
    id="da"
    value={app.slideshow.author}
    placeholder="Nom de l'auteur"
    oninput={(e) => app.setSlideshowField("author", e.currentTarget.value)}
  />
  <span class="hint">Il apparaît seulement sur la page titre, pas sur les photos.</span>
</div>
{#if usesDefault}
  <p class="hint">Auteur par défaut de vos paramètres.</p>
{/if}
{#if multi && !usesDefault}
  <div class="notice is-warning">
    <TriangleAlert size={18} strokeWidth={2} class="i" aria-hidden="true" />
    <div>
      <span>
        {authors.length} auteurs trouvés : {authors.map((a) => `${a.name} (${plural(a.n, "photo", "photos")})`).join(", ")}.
        {authors[0].name} est proposé : confirmez ou choisissez-en un autre.
      </span>
      <div class="author-chips" role="group" aria-label="Choisir l'auteur du diaporama">
        {#each authors as a (a.name)}
          <button
            type="button"
            class="chip"
            aria-pressed={app.slideshow.author === a.name && app.authorConfirmed}
            onclick={() => app.chooseAuthor(a.name)}>{a.name}</button
          >
        {/each}
      </div>
      {#if app.authorConfirmed}
        <span class="ok-line"><Check size={18} strokeWidth={2} class="i" aria-hidden="true" /> Auteur confirmé</span>
      {:else}
        <button type="button" class="cpal-btn-secondary" onclick={() => app.confirmAuthor()}>Confirmer {app.slideshow.author}</button>
      {/if}
    </div>
  </div>
{:else if none && !usesDefault}
  <div class="notice">
    <Info size={18} strokeWidth={2} class="i" aria-hidden="true" />
    <div>Aucun auteur trouvé dans les photos : saisissez l'auteur du diaporama ci-dessus.</div>
  </div>
{:else if lightroom && authors.length === 1}
  <p class="hint">Auteur trouvé dans toutes les photos : {authors[0].name}.</p>
{/if}
<div class="field-row">
  <label class="field-label" for="ds">Sous-titre (facultatif)</label>
  <input
    class="cpal-input"
    id="ds"
    value={app.slideshow.subtitle}
    placeholder="Par exemple : Automne 2026"
    oninput={(e) => app.setSlideshowField("subtitle", e.currentTarget.value)}
  />
</div>

<h3 style="font-size: 1rem; font-weight: 600">Titre des photos</h3>
<div class="segmented" role="radiogroup" aria-label="Afficher le titre sur chaque photo ?">
  <label class="cpal-radio-row" class:is-on={app.presentation.show_photo_titles}>
    <input type="radio" name="showT" checked={app.presentation.show_photo_titles} onchange={() => app.setShowTitles(true)} /> Afficher
  </label>
  <label class="cpal-radio-row" class:is-on={!app.presentation.show_photo_titles}>
    <input type="radio" name="showT" checked={!app.presentation.show_photo_titles} onchange={() => app.setShowTitles(false)} /> Ne pas afficher
  </label>
</div>
{#if app.presentation.show_photo_titles}
  <fieldset style="border: 0; padding: 0; margin: 0">
    <legend class="field-label" style="margin-bottom: 6px">Dans quel coin ?</legend>
    <div class="corner-pick">
      {#each CORNERS as c (c)}
        <label class="corner-opt" class:is-on={app.presentation.photo_title_corner === c}>
          <input
            type="radio"
            name="corner"
            checked={app.presentation.photo_title_corner === c}
            onchange={() => app.setCorner(c)}
          /><span class="frame" aria-hidden="true"><i class={CORNER_CLASS[c]}></i></span>{CORNER_LABEL[c]}
        </label>
      {/each}
    </div>
  </fieldset>
  <p class="hint">Sur chaque photo, seul son titre s'affiche, en petit dans la marge, sans jamais toucher la photo. Une photo sans titre n'affiche rien.</p>
{/if}

<h3 style="font-size: 1rem; font-weight: 600">Page de fin</h3>
<label class="cpal-checkbox-row">
  <input type="checkbox" checked={end.on} onchange={(e) => app.setEndEnabled(e.currentTarget.checked)} /> Ajouter une page de fin
</label>
{#if end.on}
  <div class="field-row">
    <label class="field-label" for="et">Texte de la page de fin</label>
    <textarea
      class="cpal-input cpal-textarea"
      id="et"
      rows="3"
      maxlength={END_MAX_CHARS}
      aria-describedby="et-hint et-count"
      placeholder="Par exemple : Merci de votre attention"
      value={endText}
      oninput={onEndInput}
    ></textarea>
    <div class="end-meta">
      <span class="hint" id="et-hint">{END_MAX_LINES} lignes au plus. Facultatif.</span>
      <span class="hint" id="et-count" aria-hidden="true">{endText.length} / {END_MAX_CHARS}</span>
    </div>
    <div class="author-chips" role="group" aria-label="Suggestions de texte pour la page de fin">
      {#each END_SUGGESTIONS as t (t)}
        <button type="button" class="chip" aria-pressed={endText.trim() === t} onclick={() => app.chooseEndText(t)}>{t}</button>
      {/each}
    </div>
  </div>
  {#if end.credit}
    <p class="ok-line"><Check size={18} strokeWidth={2} class="i" aria-hidden="true" /> <span>Crédit musical : {end.credit}</span></p>
  {:else}
    <div class="notice">
      <Info size={18} strokeWidth={2} class="i" aria-hidden="true" />
      <div>
        <span>Pas de crédit musical : renseignez et confirmez la musique dans la carte Musique</span>
        <button type="button" class="cpal-btn-secondary" onclick={() => app.setOpen(3, true)}>Aller à la musique</button>
      </div>
    </div>
  {/if}
  <p class="hint">{end.shown ? "" : "La page de fin n'est pas affichée : ni texte ni crédit musical."}</p>
{:else}
  <p class="hint">Sans page de fin, la vidéo se termine sur un écran {backgroundName(bg)} de 2 s.</p>
{/if}
<p class="hint">L'aperçu est dans la colonne de droite (onglets « Page titre », « Photo » et « Page de fin »).</p>
