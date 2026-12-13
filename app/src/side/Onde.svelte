<script lang="ts">
  // Forme d'onde de la musique (crêtes 0..1 de `musicInfo`), dessinée en barres. Les barres
  // déjà jouées (`progress` de 0 à 1) sont mises en évidence pendant l'écoute. Reprise de
  // `side/Onde.svelte` de CPAL Vidéo, avec la mise en page du prototype.
  let { peaks, progress = 0, bars = 120 }: { peaks: number[]; progress?: number; bars?: number } = $props();

  const rects = $derived.by(() => {
    if (peaks.length === 0) return [];
    const n = Math.min(bars, peaks.length);
    return Array.from({ length: n }, (_, i) => {
      const from = Math.floor((i * peaks.length) / n);
      const to = Math.max(from + 1, Math.floor(((i + 1) * peaks.length) / n));
      let peak = 0;
      for (let k = from; k < to; k++) peak = Math.max(peak, peaks[k] ?? 0);
      const h = Math.max(4, peak * 44);
      return { x: i * 2, y: 24 - h / 2, h };
    });
  });
  const played = $derived(Math.floor(rects.length * Math.min(Math.max(progress, 0), 1)));
</script>

<div class="wave">
  <svg viewBox={`0 0 ${rects.length * 2} 48`} preserveAspectRatio="none" role="img" aria-label="Forme d'onde de la musique">
    {#each rects as r, i (i)}
      <rect class="bar" class:on={i < played} x={r.x} y={r.y} width="1.4" height={r.h} rx="0.7" />
    {/each}
  </svg>
</div>
