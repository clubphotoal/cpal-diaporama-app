<script lang="ts">
  import FolderIcon from "@lucide/svelte/icons/folder";
  import MusicIcon from "@lucide/svelte/icons/music";
  import Modal from "../components/Modal.svelte";
  import { MOCK_FOLDERS, MOCK_MUSICS } from "../lib/api.mock";
  import { videoNameError } from "../lib/logic";
  import { mockUi } from "../lib/mockUi.svelte";
  import { app } from "../lib/store.svelte";
  import type { PhotoView } from "../lib/types";
  import Stage from "../side/Stage.svelte";

  // Fenêtres simulées du mode démonstration (navigateur seulement) : dans l'application, ce
  // sont les fenêtres du système (choix de dossier, de fichier, enregistrement) et le lecteur
  // du système. Reprises du prototype validé.
  const d = $derived(mockUi.dialog);

  let folderId = $state("automne");
  let musicId = $state("debussy");
  let name = $state("");
  let error = $state("");

  $effect(() => {
    if (d?.kind === "save") {
      name = d.suggestedName;
      error = "";
    }
  });

  function cancel(): void {
    if (!d) return;
    if (d.kind === "player") mockUi.close();
    else d.resolve(null);
  }

  function saveOk(): void {
    if (d?.kind !== "save") return;
    error = videoNameError(name);
    if (error) {
      document.getElementById("sv-name")?.focus();
      return;
    }
    d.resolve(name.trim());
  }

  // Lecteur : la page titre, les six premières photos, puis la page de fin (si elle est affichée), en boucle.
  let slide = $state(0);
  type Slide = { tab: "title" | "photo" | "end"; photo?: PhotoView };
  const slides = $derived<Slide[]>([
    { tab: "title" },
    ...app.kept.slice(0, 6).map((photo): Slide => ({ tab: "photo", photo })),
    ...(app.end.shown ? [{ tab: "end" } as Slide] : []),
  ]);
  $effect(() => {
    if (d?.kind !== "player") return;
    slide = 0;
    const t = setInterval(() => (slide = (slide + 1) % slides.length), 1800);
    return () => clearInterval(t);
  });
</script>

{#if d?.kind === "folder"}
  <Modal title="Choisir le dossier d'images" onclose={cancel}>
    <p class="crumbs">Images › CPAL Diaporama</p>
    <ul class="pick-list" role="radiogroup" aria-label="Dossiers disponibles">
      {#each MOCK_FOLDERS.filter((f) => !f.hidden) as f (f.id)}
        <li>
          <label class="pick-row">
            <FolderIcon size={22} strokeWidth={2} class="i" aria-hidden="true" />
            <input type="radio" name="fd" value={f.id} bind:group={folderId} data-autofocus={f.id === folderId ? "" : undefined} />
            <span class="info"><strong style="font-weight: 600">{f.name}</strong><small>{f.note}</small></span>
          </label>
        </li>
      {/each}
    </ul>
    <p class="hint">Fenêtre simulée : dans l'application, c'est la fenêtre de choix de dossier de votre ordinateur.</p>
    {#snippet foot()}
      <button type="button" class="cpal-btn-secondary" onclick={cancel}>Annuler</button>
      <button type="button" class="cpal-btn" onclick={() => d.resolve(folderId)}>Choisir ce dossier</button>
    {/snippet}
  </Modal>
{:else if d?.kind === "music"}
  <Modal title="Choisir une musique" onclose={cancel}>
    <p class="crumbs">Musique › Mes morceaux</p>
    <ul class="pick-list" role="radiogroup" aria-label="Fichiers de musique">
      {#each MOCK_MUSICS.filter((m) => !m.hidden) as m (m.id)}
        <li>
          <label class="pick-row">
            <MusicIcon size={22} strokeWidth={2} class="i" aria-hidden="true" />
            <input type="radio" name="mu" value={m.id} bind:group={musicId} data-autofocus={m.id === musicId ? "" : undefined} />
            <span class="info"><strong style="font-weight: 600">{m.file}</strong><small>{m.note}</small></span>
          </label>
        </li>
      {/each}
    </ul>
    <p class="hint">Fenêtre simulée : dans l'application, c'est la fenêtre de choix de fichier de votre ordinateur.</p>
    {#snippet foot()}
      <button type="button" class="cpal-btn-secondary" onclick={cancel}>Annuler</button>
      <button type="button" class="cpal-btn" onclick={() => d.resolve(musicId)}>Choisir ce fichier</button>
    {/snippet}
  </Modal>
{:else if d?.kind === "save"}
  <Modal title="Créer la vidéo" onclose={cancel}>
    <div class="field-row">
      <label class="field-label" for="sv-name">Nom de la vidéo</label>
      <div class="row" style="flex-wrap: nowrap">
        <input
          class="cpal-input"
          id="sv-name"
          style="max-width: none"
          data-autofocus
          bind:value={name}
          oninput={() => (error = videoNameError(name))}
          onkeydown={(e) => e.key === "Enter" && saveOk()}
        />
        <span class="hint">.mp4</span>
      </div>
      <span class="status-text is-error" role="alert" hidden={!error}>{error}</span>
    </div>
    <p class="hint">Fenêtre simulée : dans l'application, c'est la fenêtre d'enregistrement de votre ordinateur, ouverte à chaque fois.</p>
    {#snippet foot()}
      <button type="button" class="cpal-btn-secondary" onclick={cancel}>Annuler</button>
      <button type="button" class="cpal-btn" onclick={saveOk}>Enregistrer</button>
    {/snippet}
  </Modal>
{:else if d?.kind === "player"}
  <Modal title={d.title} wide cls="player" onclose={cancel}>
    <div class="stage" class:is-black={app.presentation.background === "black"}>
      <Stage tab={slides[slide % slides.length].tab} photo={slides[slide % slides.length].photo} />
    </div>
    <p class="hint">{d.caption}</p>
    {#snippet foot()}
      <button type="button" class="cpal-btn" data-autofocus onclick={cancel}>Fermer</button>
    {/snippet}
  </Modal>
{/if}
