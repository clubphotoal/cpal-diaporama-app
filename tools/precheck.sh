#!/usr/bin/env bash
# Vérification locale, gratuite, de tout ce que fait le job Linux de la CI (et un peu plus) :
# à lancer avant chaque `git push` pour ne pas payer une CI qui échouera.
#
#   tools/precheck.sh           # tout : frontend, fmt, clippy, tests Rust, shellcheck, cargo deny
#   tools/precheck.sh --rapide  # sans les tests Rust (fmt, clippy, frontend)
#
# Les outils shellcheck et cargo deny sont lancés seulement s'ils sont installés (sinon : avertissement).
set -euo pipefail

cd "$(dirname "$0")/.."

RAPIDE=0
case "${1:-}" in
  --rapide) RAPIDE=1 ;;
  "") ;;
  *) echo "usage : $0 [--rapide]" >&2; exit 2 ;;
esac

etape() { printf '\n\033[1m== %s\033[0m\n' "$*"; }
debut=$SECONDS

etape "Courriels (aucune adresse personnelle)"
tools/verifier-courriels.sh

etape "Frontend : npm ci (si besoin), check, test, build (app/dist exigé par cargo)"
(
  cd app
  [ -d node_modules ] || npm ci
  npm run check
  npm test
  npm run build
)

etape "cargo fmt --check"
cargo fmt --all -- --check

etape "cargo clippy -D warnings"
cargo clippy --locked --workspace --all-targets -- -D warnings

if [ "$RAPIDE" = 0 ]; then
  etape "cargo test --workspace"
  cargo test --locked --workspace
fi

etape "shellcheck"
if command -v shellcheck >/dev/null; then
  shellcheck -x -P SCRIPTDIR tools/*.sh .githooks/* .github/actions/*/*.sh
else
  echo "avertissement : shellcheck absent, étape sautée"
fi

etape "Test de tools/manifeste-maj.sh"
tools/test-manifeste-maj.sh

etape "cargo deny"
if command -v cargo-deny >/dev/null; then
  cargo deny --locked check
else
  echo "avertissement : cargo-deny absent, étape sautée"
fi

etape "OK en $((SECONDS - debut)) s"
echo "Rappel : macOS et Windows ne sont testés que par la CI lancée à la main (« systemes »)."
