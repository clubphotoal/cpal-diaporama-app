<script lang="ts">
  import Modal from "../components/Modal.svelte";
  import { app } from "../lib/store.svelte";

  function close(): void {
    app.presetFileOpen = false;
  }

  async function save(): Promise<void> {
    if (await app.savePresetFile()) close();
  }
</script>

<Modal title="Enregistrer le fichier du paramètre" onclose={close}>
  <p>
    Le fichier <strong style="font-weight: 600">CPAL Diaporama.lrtemplate</strong> sera enregistré dans le dossier de votre
    choix.
  </p>
  <p>Ensuite, dans Lightroom Classic :</p>
  <ol class="steps-list">
    <li>Fichier › Exporter…</li>
    <li>Clic droit sur « Paramètres prédéfinis de l'utilisateur » › Importer…</li>
    <li>Choisissez le fichier enregistré.</li>
  </ol>
  <p class="hint">Cette méthode sert si le bouton « Installer » ne fonctionne pas chez vous.</p>
  {#snippet foot()}
    <button type="button" class="cpal-btn-secondary" onclick={close}>Annuler</button>
    <button type="button" class="cpal-btn" data-autofocus onclick={save}>Enregistrer le fichier…</button>
  {/snippet}
</Modal>
