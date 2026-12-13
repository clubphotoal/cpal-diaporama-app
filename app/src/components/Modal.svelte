<script lang="ts">
  import type { Snippet } from "svelte";
  import X from "@lucide/svelte/icons/x";
  import { dialog } from "../lib/dialog";

  // Fenêtre modale : rôle `dialog`, piège de focus, Échap pour fermer, focus rendu à la
  // fermeture (action `dialog`, reprise de CPAL Vidéo). Le contenu derrière est rendu `inert`
  // par App.svelte tant qu'une fenêtre est ouverte.
  let {
    title,
    onclose,
    wide = false,
    cls = "",
    children,
    foot,
  }: {
    title: string;
    onclose: () => void;
    wide?: boolean;
    cls?: string;
    children: Snippet;
    foot?: Snippet;
  } = $props();

  const titleId = `dlg-${Math.random().toString(36).slice(2, 8)}`;
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="overlay"
  onmousedown={(e) => {
    if (e.target === e.currentTarget) onclose();
  }}
>
  <div
    class={`popup ${wide ? "wide" : ""} ${cls}`}
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    use:dialog={{ onescape: onclose }}
  >
    <div class="popup-head">
      <h2 id={titleId}>{title}</h2>
      <button type="button" class="icon-btn" aria-label="Fermer" onclick={onclose}>
        <X size={18} strokeWidth={2} aria-hidden="true" />
      </button>
    </div>
    <div class="popup-body">{@render children()}</div>
    {#if foot}<div class="popup-foot">{@render foot()}</div>{/if}
  </div>
</div>
