# Contribuer à CPAL Diaporama

## Masquer son adresse courriel (obligatoire)

Chaque commit porte l'adresse de son auteur, visible par tout le monde et impossible à effacer une
fois publiée. Ce dépôt n'accepte que les adresses masquées de GitHub.

1. Sur GitHub, **Settings › Emails** : cochez **Keep my email addresses private** et **Block command
   line pushes that expose my email**. Votre adresse masquée y est affichée
   (`<id>+<compte>@users.noreply.github.com`).
2. Dans votre clone, une seule fois :

   ```
   git config user.email "<id>+<compte>@users.noreply.github.com"
   tools/installer-hooks.sh
   ```

Les hooks refusent ensuite tout commit ou envoi qui contient une autre adresse (auteur, message ou
fichier). `tools/verifier-courriels.sh` fait le même contrôle à la main, et la CI le refait.

Même prudence pour les captures d'écran et les exemples : ni adresse, ni nom d'utilisateur, ni photo
de personne reconnaissable.

## Avant d'envoyer

`tools/precheck.sh` fait en local tout ce que vérifie la CI sous Linux (`--rapide` : sans les tests
Rust).

## Licence des contributions

Le projet est sous `GPL-3.0-only`. En proposant une contribution, vous acceptez qu'elle soit
distribuée sous cette licence et confirmez avoir le droit de la fournir.
