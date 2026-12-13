#!/usr/bin/env bash
# Développement sous macOS ou Windows (Git Bash) : `tauri-build` exige les sidecars déclarés dans
# tauri.macos.conf.json / tauri.windows.conf.json (app/src-tauri/binaries/ffmpeg-<triplet>).
# Ce script y place des copies du ffmpeg/ffprobe du PATH, pour `cargo test` et `tauri dev`.
# Les vrais sidecars des installateurs viennent des actions .github/actions/ffmpeg-*.
# Inutile sous Linux : aucun sidecar n'y est déclaré.
set -euo pipefail
cd "$(dirname "$0")/../app/src-tauri"
TRIPLE=$(rustc -vV | sed -n 's/^host: //p')
EXT=""
case "$TRIPLE" in *windows*) EXT=".exe" ;; esac
mkdir -p binaries
for tool in ffmpeg ffprobe; do
  src=$(command -v "$tool") || { echo "$tool introuvable dans le PATH" >&2; exit 1; }
  cp "$src" "binaries/$tool-$TRIPLE$EXT"
  # La copie doit fonctionner seule : un lanceur chocolatey (« shim ») copié ailleurs ne trouve
  # plus le vrai programme. Mettre alors le dossier bin d'ffmpeg en tête du PATH.
  "binaries/$tool-$TRIPLE$EXT" -hide_banner -version >/dev/null 2>&1 || {
    echo "binaries/$tool-$TRIPLE$EXT ne fonctionne pas une fois copié ($src est-il un lanceur chocolatey ?)" >&2
    exit 1
  }
done
[ -f binaries/FFMPEG-LICENSE.txt ] || echo "Licence ffmpeg : voir NOTICE.md (fichier de développement)" > binaries/FFMPEG-LICENSE.txt
case "$TRIPLE" in
  aarch64-apple-darwin|x86_64-apple-darwin)
    for tool in ffmpeg ffprobe; do cp "binaries/$tool-$TRIPLE" "binaries/$tool-universal-apple-darwin"; done ;;
esac
ls -l binaries
