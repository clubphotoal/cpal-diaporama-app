#!/usr/bin/env bash
# Test de tools/manifeste-maj.sh avec de fausses signatures. Aucun réseau.
set -euo pipefail
cd "$(dirname "$0")/.."
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
printf 'SIGMAC\n' > "$T/mac.sig"
printf 'SIGWIN\n' > "$T/win.sig"
S=tools/manifeste-maj.sh
D=clubphotoal/cpal-diaporama-app

"$S" --version 1.3.0-beta.1 --tag v1.3.0-beta.1 --depot "$D" --sig-macos "$T/mac.sig" \
  --sig-windows "$T/win.sig" --date 2026-01-02T03:04:05Z --sortie "$T/m.json" >/dev/null
jq -e '.version == "1.3.0-beta.1" and .pub_date == "2026-01-02T03:04:05Z"
  and .notes == "CPAL Diaporama 1.3.0-beta.1"
  and .platforms["darwin-aarch64"] == .platforms["darwin-x86_64"]
  and .platforms["darwin-aarch64"].signature == "SIGMAC"
  and .platforms["windows-x86_64"].signature == "SIGWIN"
  and .platforms["darwin-x86_64"].url == "https://github.com/clubphotoal/cpal-diaporama-app/releases/download/v1.3.0-beta.1/CPAL-Diaporama-1.3.0-beta.1-macOS.app.tar.gz"
  and .platforms["windows-x86_64"].url == "https://github.com/clubphotoal/cpal-diaporama-app/releases/download/v1.3.0-beta.1/CPAL-Diaporama-1.3.0-beta.1-Windows-x64-setup.exe"' \
  "$T/m.json" >/dev/null

refuse() {
  if "$S" "$@" --sortie "$T/x.json" >/dev/null 2>&1; then
    echo "ÉCHEC : devrait refuser : $*" >&2; exit 1
  fi
}
refuse --version 1.3 --tag v1.3 --depot "$D" --sig-macos "$T/mac.sig" --sig-windows "$T/win.sig"
refuse --version 1.3.0 --tag v1.3.1 --depot "$D" --sig-macos "$T/mac.sig" --sig-windows "$T/win.sig"
refuse --version 1.3.0 --tag v1.3.0 --depot "$D" --sig-macos "$T/absent.sig" --sig-windows "$T/win.sig"
refuse --version 1.3.0 --tag v1.3.0 --depot "a b" --sig-macos "$T/mac.sig" --sig-windows "$T/win.sig"
: > "$T/vide.sig"
refuse --version 1.3.0 --tag v1.3.0 --depot "$D" --sig-macos "$T/vide.sig" --sig-windows "$T/win.sig"
[ ! -e "$T/x.json" ] || { echo "ÉCHEC : sortie écrite malgré le refus" >&2; exit 1; }

# Ordre des versions (canaux.yml) : chaque version est strictement avant la suivante.
prec=""
for v in 1.2.9 1.3.0-alpha.1 1.3.0-beta.1 1.3.0-beta.2 1.3.0-beta.10 1.3.0-rc.1 1.3.0 1.3.1 1.10.0; do
  k=$(tools/cle-version.sh "$v")
  if [ -n "$prec" ] && ! [[ "$prec" < "$k" ]]; then echo "ÉCHEC : ordre $v" >&2; exit 1; fi
  prec=$k
done
if tools/cle-version.sh 1.3 >/dev/null 2>&1; then echo "ÉCHEC : 1.3 accepté" >&2; exit 1; fi

echo "test-manifeste-maj : OK"
