<script lang="ts">
  import Photo from "../components/Photo.svelte";
  import { api, inTauri } from "../lib/api";
  import { titleOf } from "../lib/logic";
  import { app } from "../lib/store.svelte";
  import type { PhotoView, Presentation, Slideshow } from "../lib/types";

  // Cadre 16:9 de l'aperçu : page titre (fond blanc, texte foncé, D-33), photo avec son titre
  // en texte nu dans la bande de marge du cadre (jamais sur la photo) comme le moteur, ou page de fin
  // (D-38). Le fond est celui de la vidéo (D-39) : la classe `is-black` est posée par le cadre.
  // Dans Tauri : image exacte composée par le moteur (`previewTitlePage()`, `previewPhoto()`,
  // `previewEndPage()`),
  // redemandée après une courte pause de saisie ; le dessin CSS sert d'attente et dans le
  // navigateur (mode démonstration).
  let {
    tab,
    photo,
    slideshow = app.slideshow,
    presentation = app.presentation,
  }: {
    tab: "title" | "photo" | "end";
    photo?: PhotoView | undefined;
    slideshow?: Slideshow;
    presentation?: Presentation;
  } = $props();

  const title = $derived(slideshow.title.trim());
  const author = $derived(slideshow.author.trim());
  const subtitle = $derived(slideshow.subtitle.trim());
  const photoTitle = $derived(photo ? titleOf(photo).trim() : "");
  const end = $derived(app.end);
  const ENGINE_DELAY_MS = 700;
  let engineSrc = $state<string | null>(null);
  let lastTab: "title" | "photo" | "end" | null = null;
  $effect(() => {
    if (!inTauri) return;
    // Dépendances : tout ce qui change l'image composée par le moteur.
    const key = [
      tab,
      title,
      author,
      subtitle,
      photo?.file,
      photo ? titleOf(photo) : "",
      presentation.show_photo_titles,
      presentation.photo_title_corner,
      presentation.background,
      end.shown,
      end.text,
      end.credit,
      app.index,
    ];
    void key;
    if (tab !== lastTab) {
      lastTab = tab;
      engineSrc = null;
    }
    const wantPhoto = tab === "photo";
    if ((wantPhoto && !photo) || (tab === "end" && !end.shown)) {
      engineSrc = null;
      return;
    }
    let cancelled = false;
    const timer = setTimeout(() => {
      const request =
        tab === "end" ? api.previewEndPage() : wantPhoto ? api.previewPhoto(app.index) : api.previewTitlePage();
      request
        .then((url) => {
          if (!cancelled) engineSrc = url;
        })
        .catch(() => {
          if (!cancelled) engineSrc = null;
        });
    }, ENGINE_DELAY_MS);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  });
  const corner = $derived(
    { top_left: "tl", top_right: "tr", bottom_left: "bl", bottom_right: "br" }[presentation.photo_title_corner],
  );
</script>

{#if inTauri && engineSrc}
  <img
    class="stage-engine"
    src={engineSrc}
    alt={tab === "title" ? "Page titre du diaporama" : tab === "end" ? "Page de fin du diaporama" : "Photo avec son titre"}
  />
{:else if tab === "end"}
  <div class="stage-title">
    {#if !end.shown}
      <div class="s empty">Pas de page de fin</div>
    {:else}
      {#if end.text}<div class="e">{end.text}</div>{/if}
      {#if end.text && end.credit}<div class="rule"></div>{/if}
      {#if end.credit}<div class="c">Musique : {end.credit}</div>{/if}
    {/if}
  </div>
{:else if tab === "title"}
  <div class="stage-title">
    <div class="t" class:empty={!title}>{title || "Titre du diaporama"}</div>
    <div class="rule"></div>
    <div class="a" class:empty={!author}>{author || "Auteur à saisir"}</div>
    {#if subtitle}<div class="s">{subtitle}</div>{/if}
  </div>
{:else if !photo}
  <div class="stage-title"><div class="s empty">Aucune photo à afficher</div></div>
{:else}
  <div class="stage-photo">
    <div class="pic" style={`--ar:${photo.width}/${photo.height}`}>
      <Photo file={photo.file} width={photo.width} height={photo.height} size={960} />
    </div>
    {#if presentation.show_photo_titles && photoTitle}
      <span class={`ptitle ${corner}`}>{photoTitle}</span>
    {/if}
  </div>
{/if}
