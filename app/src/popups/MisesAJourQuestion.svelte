<script lang="ts">
  import Modal from "../components/Modal.svelte";
  import { app } from "../lib/store.svelte";

  // Question du premier lancement : aucune requête réseau n'a eu lieu avant la réponse, et aucun
  // choix n'est présélectionné. Fermer la fenêtre (Échap, ×) ne change rien : la question revient
  // au prochain lancement.
</script>

<Modal title="Vérifier les mises à jour une fois par jour ?" onclose={() => app.dismissUpdateQuestion()}>
  <!-- Focus sur le texte (pas sur un bouton) : aucun choix n'est présélectionné. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <p data-autofocus tabindex="-1">
    L'application peut regarder, au plus une fois par jour, si une nouvelle version existe : elle lit un petit fichier publié sur
    GitHub. Rien n'est téléchargé ni installé sans votre accord.
  </p>
  <p class="hint">
    Les versions bêtas sont des versions d'essai : elles peuvent contenir des erreurs. Vous pourrez changer ce choix dans « À propos ».
  </p>
  {#snippet foot()}
    <button type="button" class="cpal-btn-secondary" onclick={() => void app.setUpdateMode("off")}>Non</button>
    <button type="button" class="cpal-btn-secondary" onclick={() => void app.setUpdateMode("stable")}>Oui, versions stables</button>
    <button type="button" class="cpal-btn-secondary" onclick={() => void app.setUpdateMode("beta")}>Oui, y compris les bêtas</button>
  {/snippet}
</Modal>
