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

## Clé de signature des mises à jour

Les mises à jour automatiques exigent une signature minisign. La paire de clés est créée une seule
fois, par la personne qui publie les versions :

```
cd app && npm run tauri signer generate -- -w ~/cle-maj-cpal.key
```

- **Clé publique** : le contenu du fichier `.pub` tel quel (en base64, sans le décoder), à coller
  dans `app/src-tauri/tauri.conf.json` (`plugins.updater.pubkey`) ET dans la constante
  `UPDATER_PUBKEY` de `app/src-tauri/src/updates.rs` (un test vérifie qu'elles concordent et que
  la valeur est bien une clé minisign).
  Tant qu'elle est vide, l'application ne cherche aucune mise à jour et `release.yml` échoue tôt
  avec un message clair.
- **Clé privée et mot de passe** : secrets GitHub `TAURI_SIGNING_PRIVATE_KEY` et
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Ne jamais les mettre dans le dépôt.
- **Copie hors ligne** : conserver la clé privée et son mot de passe dans un endroit sûr, hors
  ligne (gestionnaire de mots de passe, clé USB rangée).
- **Perte** : plus aucune mise à jour ne peut être signée. Il faut créer une nouvelle paire et
  faire réinstaller l'application à la main par tous les membres.
- **Vol** : un tiers pourrait publier une fausse mise à jour. Retirer le secret, créer une nouvelle
  paire, et faire réinstaller l'application à la main (même procédure), en prévenant les membres.
- `release.yml` fait, dans le job « Vérifier les versions », une signature à blanc : mot de passe
  manquant ou faux, ou clé privée qui ne correspond pas à la clé publique, font échouer la release
  avant tout build macOS/Windows.
- La première version contenant l'updater s'installe à la main une dernière fois.

## Retirer une bêta défectueuse du canal bêta

`beta.json` (release technique `canal-beta`) ne fait que monter. Pour retirer une bêta défectueuse :
lancer à la main le workflow « Canaux de mise à jour » avec l'étiquette d'une release saine (la
dernière stable, par exemple) et la case « forcer » cochée : `beta.json` est remplacé sans
comparaison. Les copies déjà installées de la bêta défectueuse ne reculent pas (jamais de retour en
arrière) : publier une version corrective plus récente.

## Essais des mises à jour en local

La variable `CPAL_UPDATE_ENDPOINT` (build de développement seulement) remplace l'adresse du canal ;
le greffon accepte `http://` en build de développement. Les mises à jour restent désactivées sous
Linux et tant que la clé publique est vide : l'essai complet se fait sous macOS ou Windows.

## Licence des contributions

Le projet est sous `GPL-3.0-only`. En proposant une contribution, vous acceptez qu'elle soit
distribuée sous cette licence et confirmez avoir le droit de la fournir.
