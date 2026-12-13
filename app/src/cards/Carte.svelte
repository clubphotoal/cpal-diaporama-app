<script lang="ts">
  import type { Snippet } from "svelte";
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { plural, type CardNumber } from "../lib/logic";
  import { app, CARD_NAMES } from "../lib/store.svelte";

  // Une carte-question : en-tête toujours visible (pastille, nom, résumé en une phrase), corps
  // déplié sur place ; une seule carte ouverte à la fois (modèle de CPAL Vidéo, prototype D-34).
  let { n, last = false, children }: { n: CardNumber; last?: boolean; children: Snippet } = $props();

  const name = $derived(CARD_NAMES[n - 1]);
  const open = $derived(app.openCard === n);
  const meta = $derived(app.cardMeta(n));
</script>

<li class="q-card" class:is-open={open} class:is-done={meta.done} data-n={n}>
  <h2 class="q-card-head">
    <button
      type="button"
      class="q-card-toggle"
      id={`cardh-${n}`}
      aria-expanded={open}
      aria-controls={`cardb-${n}`}
      onclick={() => app.toggleCard(n)}
    >
      <span class="q-num" aria-hidden="true">
        {#if meta.done}<Check size={16} strokeWidth={2} class="i" />{:else}{n}{/if}
      </span>
      <span class="q-text">
        <span class="q-question">{name}<span class="visually-hidden">{meta.done ? " (terminé)" : ""}</span></span>
        <span class="q-summary" class:is-warn={meta.warn}>
          {#if meta.untitled}{meta.prefix}<span class="q-ghost">{plural(meta.untitled, "sans titre", "sans titre")}</span>{:else}{meta.summary}{/if}
        </span>
      </span>
      <ChevronDown size={20} strokeWidth={2} class="i q-toggle-chevron" aria-hidden="true" />
    </button>
    {#if n === 2 && meta.untitled}
      <!-- « N sans titre » est un vrai bouton, superposé au texte du bouton de la carte (un
           bouton ne peut pas en contenir un autre) -->
      <div class="q-overlay">
        <span class="q-ov-num"></span>
        <span class="q-ov-text">
          <span class="q-question">&nbsp;</span>
          <span class="q-summary is-warn">
            <span class="q-ghost">{meta.prefix}</span><button type="button" class="q-sumlink" onclick={() => app.showUntitled()}
              >{plural(meta.untitled, "sans titre", "sans titre")}</button
            >
          </span>
        </span>
      </div>
    {/if}
  </h2>
  <div class="q-card-body-wrap" id={`cardb-${n}`} role="region" aria-labelledby={`cardh-${n}`} hidden={!open}>
    {#if open}
      <!-- Pendant une création, les choix restent consultables mais ne se modifient pas (cartes 1 à 4). -->
      <div class="q-card-body" inert={app.rendering && n < 5}>
        {@render children()}
        {#if !last}
          <div class="q-card-foot">
            <button type="button" class="cpal-btn" onclick={() => app.setOpen(n + 1, true)}>Continuer</button>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</li>
