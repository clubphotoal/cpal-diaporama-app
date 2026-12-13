<script lang="ts">
  import { app } from "../lib/store.svelte";

  // Notifications non modales (annulables pendant 8 s, comme `side/Notification.svelte` de
  // CPAL Vidéo). Annoncées aux lecteurs d'écran par la zone `role="status"` de `app.live`.
</script>

<div class="toast-slot">
  {#each app.toasts as t (t.id)}
    <div class="toast">
      <span>{t.message}</span>
      {#if t.action}
        {@const action = t.action}
        <button
          type="button"
          class="cpal-btn-secondary"
          onclick={() => {
            action.run();
            app.dismissToast(t.id);
          }}>{action.label}</button
        >
      {/if}
    </div>
  {/each}
</div>
