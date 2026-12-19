#!/usr/bin/env bash
# Imprime une clé de tri d'une version X.Y.Z ou X.Y.Z-(alpha|beta|rc).N : comparer les clés comme
# des chaînes (même longueur) donne l'ordre semver, une pré-version étant avant sa version finale.
#   tools/cle-version.sh 1.3.0-beta.1   ->  000010000300000 1 00001
set -euo pipefail
v=${1:-}
re='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(alpha|beta|rc)\.([0-9]+))?$'
[[ "$v" =~ $re ]] || { echo "cle-version : version invalide : '$v'" >&2; exit 1; }
rang=3 n=0
case "${BASH_REMATCH[5]}" in
  alpha) rang=0 ;;
  beta) rang=1 ;;
  rc) rang=2 ;;
esac
[ "$rang" = 3 ] || n=${BASH_REMATCH[6]}
printf '%05d%05d%05d%d%05d\n' "$((10#${BASH_REMATCH[1]}))" "$((10#${BASH_REMATCH[2]}))" "$((10#${BASH_REMATCH[3]}))" "$rang" "$((10#$n))"
