#!/usr/bin/env bash
# À lancer une fois par clone : active les hooks de .githooks/ (contrôle des adresses courriel).
set -euo pipefail

cd "$(dirname "$0")/.."
git config core.hooksPath .githooks
echo "Hooks activés (.githooks/)."

if ! git config user.email | grep -qE '@users\.noreply\.github\.com$'; then
  echo "À faire : l'adresse de git n'est pas masquée. Prenez la vôtre dans GitHub, Settings > Emails :"
  echo '  git config user.email "<id>+<compte>@users.noreply.github.com"'
fi
