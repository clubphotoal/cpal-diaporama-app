<script lang="ts">
  import { thumbCache } from "../lib/thumbs";

  // Image d'une photo du diaporama, chargée à la demande (adapté de `steps/Thumb.svelte` de
  // CPAL Vidéo) : l'appel `thumbnail` n'a lieu qu'une fois la vignette près de l'écran, et la
  // réponse d'une photo précédente est ignorée si la photo change entre-temps. La largeur est
  // donnée par `--ar` (rapport largeur/hauteur de la photo) ; l'image est décorative.
  let {
    file,
    width,
    height,
    size = 280,
    alt = "",
  }: { file: string; width: number; height: number; size?: number; alt?: string } = $props();

  let url = $state<string | null>(null);
  let root = $state<HTMLDivElement | null>(null);
  let visible = $state(typeof IntersectionObserver === "undefined");

  $effect(() => {
    if (visible || !root) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          visible = true;
          observer.disconnect();
        }
      },
      { rootMargin: "300px" },
    );
    observer.observe(root);
    return () => observer.disconnect();
  });

  $effect(() => {
    if (!visible) return;
    const f = file;
    const s = size;
    let cancelled = false;
    url = null;
    thumbCache
      .get(f, s)
      .then((u) => {
        if (!cancelled) url = u;
      })
      .catch(() => {
        if (!cancelled) url = null;
      });
    return () => {
      cancelled = true;
    };
  });
</script>

<div class="ph" class:is-loading={!url} style={`--ar:${width}/${height}`} bind:this={root}>
  {#if url}<img src={url} {alt} draggable="false" />{/if}
</div>
