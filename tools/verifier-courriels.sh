#!/usr/bin/env bash
# Refuse toute adresse courriel personnelle dans l'historique git et dans les fichiers suivis.
#
#   tools/verifier-courriels.sh [révision…]      # historique (défaut : HEAD) et fichiers suivis
#   tools/verifier-courriels.sh --commit         # identité du commit en cours et fichiers indexés
#   tools/verifier-courriels.sh --message FICHIER  # message de commit
#
# Les adresses trouvées ne sont JAMAIS affichées (les logs de la CI peuvent être publics) :
# seulement le commit, ou le fichier et la ligne.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

MOTIF='[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}'
# Adresses sans lien avec une personne. support@github.com : signature de Dependabot.
# git@… : URL SSH. example.* : domaines réservés aux exemples.
# information@clubphotoal.com : adresse générique du club (lien « Nous écrire » de l'application).
ADMIS='^([A-Za-z0-9._+-]+(\[bot\])?@users\.noreply\.github\.com|noreply@github\.com|noreply@anthropic\.com|support@github\.com|git@github\.com|information@clubphotoal\.com|[^@]+@example\.(com|org|net))$'
# Faux positifs : noms d'images comme 128x128@2x.png.
IMAGES='@[0-9]+x\.(png|jpe?g|webp)$'

echec=0
signaler() { echo "REFUSÉ : adresse courriel non masquée : $*" >&2; echec=1; }

# Vrai si le texte lu sur l'entrée standard contient une adresse non admise.
contient_adresse() {
  local trouvees
  trouvees=$(grep -aoE "$MOTIF" | grep -vE "$IMAGES" | grep -vE "$ADMIS" || true)
  [ -n "$trouvees" ]
}

verifier_identite() { # <adresse> <description>
  printf '%s\n' "$1" | grep -qE "$ADMIS" || signaler "$2"
}

# Fichiers suivis, ou version indexée avec --cached. Les fichiers de verrou sont générés.
verifier_fichiers() {
  local ligne fichier reste numero
  while IFS= read -r ligne; do
    fichier=${ligne%%:*}
    reste=${ligne#*:}
    numero=${reste%%:*}
    if printf '%s\n' "${reste#*:}" | contient_adresse; then signaler "$fichier, ligne $numero"; fi
  done < <(git grep "$@" -nIE "$MOTIF" -- ':!app/package-lock.json' ':!Cargo.lock' || true)
}

case "${1:-}" in
  --commit)
    ident=$(git var GIT_AUTHOR_IDENT);    ident=${ident##*<}; verifier_identite "${ident%%>*}" "auteur du commit"
    ident=$(git var GIT_COMMITTER_IDENT); ident=${ident##*<}; verifier_identite "${ident%%>*}" "committer"
    verifier_fichiers --cached
    ;;
  --message)
    # Les lignes de commentaire de git ne font pas partie du message.
    if grep -v '^#' "$2" | contient_adresse; then signaler "message de commit"; fi
    ;;
  *)
    [ $# -gt 0 ] || set -- HEAD
    if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
      echo "Historique incomplet (clone superficiel) : contrôle impossible." >&2
      exit 2
    fi
    commits=$(git rev-list "$@")
    for c in $commits; do
      verifier_identite "$(git show -s --format=%ae "$c")" "auteur du commit ${c:0:10}"
      verifier_identite "$(git show -s --format=%ce "$c")" "committer du commit ${c:0:10}"
      if git show -s --format=%B "$c" | contient_adresse; then signaler "message du commit ${c:0:10}"; fi
    done
    verifier_fichiers
    ;;
esac

if [ "$echec" = 1 ]; then
  cat >&2 <<'AIDE'

Utilisez votre adresse masquée GitHub (Settings > Emails), dans ce dépôt :
  git config user.email "<id>+<compte>@users.noreply.github.com"
Dernier commit non poussé à corriger :  git commit --amend --reset-author --no-edit
AIDE
  exit 1
fi
