#!/usr/bin/env bash
# Génère manifeste.json (format statique de tauri-plugin-updater v2) pour une release.
#
#   tools/manifeste-maj.sh --version 1.3.0 --tag v1.3.0 --depot clubphotoal/cpal-diaporama-app \
#       --sig-macos <fichier.app.tar.gz.sig> --sig-windows <fichier-setup.exe.sig> \
#       [--notes "texte"] [--date RFC3339] [--sortie manifeste.json]
#
# Les URL pointent vers les fichiers de la release (noms fixés par release.yml). Le bundle macOS
# est universel : la même entrée sert darwin-aarch64 et darwin-x86_64.
set -euo pipefail

usage() { sed -n '2,8p' "$0" >&2; exit 2; }

VERSION="" TAG="" DEPOT="" SIG_MAC="" SIG_WIN="" NOTES="" DATE="" SORTIE="manifeste.json"
while [ $# -gt 0 ]; do
  [ $# -ge 2 ] || usage
  case "$1" in
    --version) VERSION=$2 ;;
    --tag) TAG=$2 ;;
    --depot) DEPOT=$2 ;;
    --sig-macos) SIG_MAC=$2 ;;
    --sig-windows) SIG_WIN=$2 ;;
    --notes) NOTES=$2 ;;
    --date) DATE=$2 ;;
    --sortie) SORTIE=$2 ;;
    *) usage ;;
  esac
  shift 2
done

fail() { echo "manifeste-maj : $*" >&2; exit 1; }

if [ -z "$VERSION" ] || [ -z "$TAG" ] || [ -z "$DEPOT" ] || [ -z "$SIG_MAC" ] || [ -z "$SIG_WIN" ]; then
  usage
fi
[[ "$VERSION" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(alpha|beta|rc)\.[0-9]+)?$ ]] \
  || fail "version invalide : '$VERSION'"
[ "$TAG" = "v$VERSION" ] || fail "l'étiquette '$TAG' ne correspond pas à la version '$VERSION'"
[[ "$DEPOT" =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]] || fail "dépôt invalide : '$DEPOT'"
for f in "$SIG_MAC" "$SIG_WIN"; do
  [ -s "$f" ] || fail "fichier de signature absent ou vide : $f"
done
[ -n "$DATE" ] || DATE=$(date -u +%Y-%m-%dT%H:%M:%SZ)
[[ "$DATE" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$ ]] || fail "date invalide (RFC 3339 UTC attendu) : '$DATE'"
[ -n "$NOTES" ] || NOTES="CPAL Diaporama $VERSION"

BASE="https://github.com/$DEPOT/releases/download/$TAG"
# La signature est le contenu du .sig tel quel (déjà en base64, sur une ligne), sans fin de ligne.
SIG_M=$(tr -d '\r\n' < "$SIG_MAC")
SIG_W=$(tr -d '\r\n' < "$SIG_WIN")

jq -n \
  --arg version "$VERSION" --arg notes "$NOTES" --arg date "$DATE" \
  --arg sigm "$SIG_M" --arg urlm "$BASE/CPAL-Diaporama-$VERSION-macOS.app.tar.gz" \
  --arg sigw "$SIG_W" --arg urlw "$BASE/CPAL-Diaporama-$VERSION-Windows-x64-setup.exe" \
  '{version: $version, notes: $notes, pub_date: $date,
    platforms: {
      "darwin-aarch64": {signature: $sigm, url: $urlm},
      "darwin-x86_64": {signature: $sigm, url: $urlm},
      "windows-x86_64": {signature: $sigw, url: $urlw}}}' > "$SORTIE.tmp"
mv "$SORTIE.tmp" "$SORTIE"
echo "manifeste-maj : $SORTIE écrit (version $VERSION)"
