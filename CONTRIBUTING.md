# Contribuer à CPAL Diaporama

Le projet est en français : interface, documentation, commentaires et messages de commit.

- **Un problème ou une idée ?** Ouvrez un [signalement](https://github.com/clubphotoal/cpal-diaporama-app/issues).
- **Un changement à proposer ?** Ouvrez d'abord un signalement s'il est important, pour en discuter.
  Ensuite, créez une copie du dépôt (*fork*), faites le changement dans une branche et ouvrez une
  *pull request* vers `main`.

Les prérequis et les commandes pour compiler sont dans le [README](README.md#pour-les-développeurs).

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

`tools/precheck.sh` fait en local l'essentiel de ce que vérifie la CI (les contrôles automatiques de
GitHub) sous Linux : courriels, interface, format, clippy et tests Rust. `--rapide` saute les tests
Rust. `shellcheck` et `cargo deny` ne sont lancés que s'ils sont installés.

## Licence des contributions

Le projet est sous `GPL-3.0-only`. En proposant une contribution, vous acceptez qu'elle soit
distribuée sous cette licence et confirmez avoir le droit de la fournir.
