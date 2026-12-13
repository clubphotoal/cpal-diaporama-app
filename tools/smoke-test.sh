#!/usr/bin/env bash
# Test de fumée des installateurs (CI : jobs macOS et Windows de release.yml).
#
# Reproduit la disposition installée : le sidecar ffmpeg/ffprobe est copié à côté de
# `diaporama-cli` (là où `render::locate_ffmpeg` le cherche en premier), puis le CLI de release
# rend une vraie vidéo 1080p30 à partir de photos et d'une musique GÉNÉRÉES ici (jamais de média
# réel), et ffprobe vérifie codec, taille et durée. Contrôle aussi que le ffmpeg embarqué décode
# les formats de musique acceptés par l'application (mp3, m4a/aac, flac, ogg, wav).
#
# Usage : tools/smoke-test.sh <triplet-rust-de-l-hôte>     (depuis la racine du dépôt)
# Prérequis : `cargo build --release -p diaporama-cli --bins --examples` et sidecars dans
# app/src-tauri/binaries/ (ffmpeg-<triplet>[.exe], ffprobe-<triplet>[.exe]).
set -euo pipefail

TRIPLE=${1:?triplet Rust requis (ex. aarch64-apple-darwin)}
EXT=""
case "$TRIPLE" in *windows*) EXT=".exe" ;; esac
BIN=target/release
SIDECARS=app/src-tauri/binaries

cp "$SIDECARS/ffmpeg-$TRIPLE$EXT" "$BIN/ffmpeg$EXT"
cp "$SIDECARS/ffprobe-$TRIPLE$EXT" "$BIN/ffprobe$EXT"
chmod +x "$BIN/ffmpeg$EXT" "$BIN/ffprobe$EXT" 2>/dev/null || true
FFMPEG="$BIN/ffmpeg$EXT"
FFPROBE="$BIN/ffprobe$EXT"

WORK=$(mktemp -d)
# Git Bash (Windows) : chemin « C:/... » pour que les programmes natifs le reçoivent intact.
if command -v cygpath >/dev/null 2>&1; then WORK=$(cygpath -m "$WORK"); fi
trap 'rm -rf "$WORK"' EXIT

echo "== ffmpeg embarqué"
# Sorties capturées d'abord : `grep -q` dans un tube ferme tôt et ferait échouer ffmpeg (pipefail).
VERSION_OUT=$("$FFMPEG" -hide_banner -version)
ENCODERS_OUT=$("$FFMPEG" -hide_banner -encoders)
echo "$VERSION_OUT" | head -n 1
grep -q libx264 <<<"$ENCODERS_OUT" || { echo "libx264 absent"; exit 1; }
grep -qE '^ A.* aac ' <<<"$ENCODERS_OUT" || { echo "encodeur aac absent"; exit 1; }
grep -q -- '--enable-gpl' <<<"$VERSION_OUT" || { echo "build non GPL ?"; exit 1; }
if grep -q -- '--enable-nonfree' <<<"$VERSION_OUT"; then
  echo "ERREUR : build non redistribuable (--enable-nonfree)"; exit 1
fi

echo "== Formats de musique décodés par le ffmpeg embarqué"
"$BIN/examples/smoke_fixtures$EXT" "$WORK/data"
TONE="$WORK/data/musique.wav"
"$FFMPEG" -v error -y -i "$TONE" -c:a aac -b:a 128k "$WORK/tone.m4a"
"$FFMPEG" -v error -y -i "$TONE" -c:a flac "$WORK/tone.flac"
"$FFMPEG" -v error -y -i "$TONE" -ac 2 -c:a vorbis -strict -2 "$WORK/tone.ogg"
"$FFMPEG" -v error -y -i "$TONE" -c:a aac -f adts "$WORK/tone.aac"
for f in "$TONE" "$WORK/tone.m4a" "$WORK/tone.flac" "$WORK/tone.ogg" "$WORK/tone.aac" \
         crates/diaporama-core/tests/fixtures/audio/cbr_44100_mono_xing.mp3 \
         crates/diaporama-core/tests/fixtures/audio/vbr_48000_mono_xing.mp3; do
  "$FFMPEG" -v error -i "$f" -c:a aac -f null - || { echo "décodage impossible : $f"; exit 1; }
  echo "ok : $(basename "$f")"
done

echo "== Rendu 1080p30 par diaporama-cli (sidecar à côté de l'exécutable)"
OUT="$WORK/smoke.mp4"
# La progression (retours chariot) est filtrée : elle noierait le journal de la CI.
"$BIN/diaporama-cli$EXT" "$WORK/data/Sortie de fumée" "$TONE" "$OUT" 2>&1 \
  | tr '\r' '\n' | awk '!/^ *Rendu :/' | tee "$WORK/cli.log"
grep -q '^ffmpeg : ' "$WORK/cli.log" || { echo "ffmpeg non trouvé par le CLI"; exit 1; }
[ -f "$OUT" ] || { echo "vidéo absente"; exit 1; }
[ ! -e "$OUT.cpal-part" ] || { echo "fichier .cpal-part restant"; exit 1; }

echo "== Vérification ffprobe"
V=$("$FFPROBE" -v error -select_streams v:0 \
  -show_entries stream=codec_name,width,height,pix_fmt,r_frame_rate -of default=nw=1 "$OUT")
A=$("$FFPROBE" -v error -select_streams a:0 -show_entries stream=codec_name -of default=nw=1 "$OUT")
DUR=$("$FFPROBE" -v error -show_entries format=duration -of default=nw=1:nk=1 "$OUT")
echo "$V"; echo "$A"; echo "durée=$DUR"
for want in codec_name=h264 width=1920 height=1080 pix_fmt=yuv420p r_frame_rate=30/1; do
  echo "$V" | grep -qx "$want" || { echo "attendu : $want"; exit 1; }
done
echo "$A" | grep -qx 'codec_name=aac' || { echo "codec audio inattendu"; exit 1; }
# Ouverture 10 s + musique 26 s + clôture avec page de fin 9 s = 45 s (voir crates/diaporama-cli/tests/cli.rs).
awk -v d="$DUR" 'BEGIN { exit !(d > 44.8 && d < 45.2) }' || { echo "durée hors tolérance : $DUR"; exit 1; }
echo "Test de fumée réussi."
