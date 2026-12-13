<script lang="ts">
  import MusicIcon from "@lucide/svelte/icons/music";
  import Pause from "@lucide/svelte/icons/pause";
  import Play from "@lucide/svelte/icons/play";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import Volume2 from "@lucide/svelte/icons/volume-2";
  import { formatDuration, includedPages, MUSIC_SOUND_LINE, musicTooShortMessage } from "../lib/logic";
  import { app } from "../lib/store.svelte";
  import Onde from "../side/Onde.svelte";

  const m = $derived(app.music);
  const s = $derived(app.stats);
  const hasTags = $derived(!!(m?.title || m?.artist));
</script>

{#if !m}
  <p>Choisissez le morceau qui accompagnera vos photos. Les photos défilent pendant toute la musique.</p>
  <div class="row">
    <button type="button" class="cpal-btn" data-autofocus onclick={() => app.pickMusic()}>
      <MusicIcon size={18} strokeWidth={2} class="i" aria-hidden="true" /> Choisir une musique…
    </button>
  </div>
  <p class="hint">Formats acceptés : MP3, FLAC, WAV, OGG, M4A, AAC.</p>
{:else}
  <div class="selection-box">
    <MusicIcon size={22} strokeWidth={2} class="i" aria-hidden="true" />
    <div class="selection-info">
      <span class="selection-name">{m.file_name}</span>
      <span class="selection-path">Durée audible : {formatDuration(m.audible_duration_s)}</span>
    </div>
    <button type="button" class="cpal-btn-secondary" onclick={() => app.pickMusic()}>Changer de musique…</button>
  </div>
  {#if s.tooShort}
    <div class="notice is-error" role="alert">
      <TriangleAlert size={18} strokeWidth={2} class="i" aria-hidden="true" />
      <div>
        <span>{musicTooShortMessage(s)}</span>
        <div class="row">
          <button type="button" class="cpal-btn-secondary" onclick={() => app.pickMusic()}>Choisir une autre musique…</button>
          <button type="button" class="cpal-btn-secondary" onclick={() => app.setOpen(2, true)}>Retirer des photos</button>
        </div>
      </div>
    </div>
  {/if}
  <div class="wave-row">
    <button type="button" class="play-btn" aria-label={app.playing ? "Mettre en pause" : "Écouter la musique"} onclick={() => app.togglePlay()}>
      {#if app.playing}<Pause size={18} strokeWidth={2} class="i" aria-hidden="true" />{:else}<Play size={18} strokeWidth={2} class="i" aria-hidden="true" />{/if}
    </button>
    <Onde peaks={m.waveform} progress={app.playPos / (m.audible_duration_s || 1)} />
    <span class="time">{formatDuration(app.playPos)} / {formatDuration(m.audible_duration_s)}</span>
  </div>
  <!-- Niveau sonore du club (D-40) : ligne neutre, puis avertissements non bloquants dès la mesure. -->
  <p class="sound-music-line">
    <Volume2 size={16} strokeWidth={2} class="i" aria-hidden="true" />
    <span>{MUSIC_SOUND_LINE}</span>
  </p>
  {#each app.musicSoundWarnings as anomaly (anomaly.code)}
    <div class="notice is-warning" role="status">
      <TriangleAlert size={18} strokeWidth={2} class="i" aria-hidden="true" />
      <div>{anomaly.message}</div>
    </div>
  {/each}
  <div class="two-cols">
    <div class="field-row">
      <label class="field-label" for="mt">Titre du morceau</label>
      <input
        class="cpal-input"
        id="mt"
        value={m.title ?? ""}
        placeholder="Non indiqué"
        oninput={(e) => app.setMusicTags(e.currentTarget.value, m.artist ?? "")}
      />
    </div>
    <div class="field-row">
      <label class="field-label" for="ma">Artiste</label>
      <input
        class="cpal-input"
        id="ma"
        value={m.artist ?? ""}
        placeholder="Non indiqué"
        oninput={(e) => app.setMusicTags(m.title ?? "", e.currentTarget.value)}
      />
    </div>
  </div>
  <p class="hint">
    {hasTags
      ? "Lus dans le fichier de musique. Vérifiez-les ou corrigez-les."
      : "Le fichier ne contient aucune information : saisissez-les si vous le souhaitez, rien n'est inventé."}
  </p>
  <label class="cpal-checkbox-row">
    <input type="checkbox" checked={m.tags_confirmed} onchange={(e) => app.setMusicConfirmed(e.currentTarget.checked)} />
    Ces informations sont correctes
  </label>
  {#if !s.tooShort}
    <div class="facts">
      <span>Durée de la vidéo : <b>{formatDuration(s.total)}</b> ({includedPages(app.end)})</span>
      <span>Environ <b>{Math.round(s.perPhoto)} s</b> par photo</span>
    </div>
  {/if}
{/if}
