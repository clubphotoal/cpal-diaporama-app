# CPAL Diaporama

CPAL Diaporama transforme un dossier de photos et une musique en **vidéo**, prête à projeter. Les
photos défilent pendant toute la durée du morceau, avec des fondus enchaînés.

L'application, en français, est faite pour les membres du Club photo AL (CPAL), qui préparent leurs
photos dans Adobe Lightroom Classic. Elle est gratuite et son code est libre (GPL-3.0).

![Fenêtre de CPAL Diaporama : les cinq étapes à gauche, « Votre vidéo est prête » ; l'aperçu d'une photo et la liste de contrôle à droite](docs/utilisateur/captures/app-carte-video-prete.png)

- **Page titre**, avec le titre du diaporama et le nom de l'auteur.
- **Titre de chaque photo**, lu dans les fichiers exportés de Lightroom ou saisi dans l'application.
- **Auteur par défaut**, à inscrire une seule fois dans les paramètres.
- **Page de fin** facultative, avec un texte et le crédit de la musique.
- **Volume ajusté** automatiquement, pour que toutes les vidéos du club sonnent aussi fort.
- **Vos originaux ne sont jamais modifiés**, ni les photos ni la musique.

La vidéo est un fichier MP4 en 1080p, à 30 images par seconde.

## Télécharger et installer

1. Ouvrez la [page des versions](https://github.com/clubphotoal/cpal-diaporama-app/releases).
2. Repérez la version la plus récente, en haut de la page, et ouvrez sa section **Assets** (la liste
   des fichiers à télécharger).
3. Téléchargez le fichier qui se termine par `-macOS.dmg` (Mac) ou `-Windows-x64-setup.exe` (Windows).
4. Suivez le **[guide pas à pas](docs/utilisateur/README.md)** : il explique l'installation,
   l'avertissement affiché au premier lancement, puis la création d'une vidéo.

## Systèmes pris en charge

| Système | Version |
|---|---|
| Mac (puce Apple ou Intel) | macOS 11 ou plus récent |
| Windows (64 bits, x64) | Windows 10 ou 11 |

Il n'y a pas d'installateur pour Linux, mais l'application s'y compile pour le développement.

## Limites connues

- **Version d'essai.** La version actuelle est la 1.2.0-beta.1 : des défauts sont possibles.
- **Application non signée.** Le club n'a pas de budget pour les certificats d'Apple et de Windows.
  Les deux systèmes affichent donc un avertissement au premier lancement.
- **Photos JPEG seulement.** Le paramètre d'export fourni est fait pour Lightroom Classic ; d'autres
  JPEG fonctionnent, mais ils ne suivent pas toujours la numérotation attendue.
- **Musique assez longue.** Il faut au moins 4 secondes de musique par photo.

## Internet et vie privée

Vos photos, votre musique et vos vidéos restent sur votre ordinateur. L'application ne charge rien
depuis Internet et n'envoie aucune donnée vous concernant. Internet sert seulement dans trois cas :

- sous Windows, l'**installateur** télécharge WebView2, un composant d'affichage de Microsoft, s'il
  est absent de l'ordinateur ;
- les **mises à jour automatiques**, seulement si vous les acceptez (voir ci-dessous) ;
- le bouton **Vérifier les mises à jour** de la fenêtre « À propos » : à chaque clic, l'application
  fait une vérification, même si les mises à jour automatiques sont désactivées.

### Mises à jour automatiques

Au premier lancement, l'application vous pose la question une fois : « Vérifier les mises à jour
une fois par jour ? » Aucun choix n'est présélectionné : **Non**, **Oui, versions stables** ou
**Oui, y compris les bêtas**. Tant que vous n'avez pas répondu, aucune vérification automatique n'a
lieu.

Si vous acceptez, l'application télécharge, au plus une fois par jour, un petit fichier public
(une requête HTTPS vers github.com, sans identifiant ni compte). GitHub voit votre adresse IP et
l'en-tête standard du client. Rien d'autre n'est transmis. Aucune mise à jour n'est installée sans
votre confirmation, et l'installation redémarre l'application. Détails :
[mises à jour](docs/utilisateur/mises-a-jour.md).

## Signaler un problème

Ouvrez un [signalement](https://github.com/clubphotoal/cpal-diaporama-app/issues) (compte GitHub
requis). Indiquez votre système, la version de l'application (bouton **i** en haut à droite) et le
message affiché. Les signalements sont publics : n'y mettez ni photo personnelle ni adresse courriel.

---

## Pour les développeurs

Le moteur est en Rust ; l'interface utilise Tauri 2, Svelte 5 et TypeScript.

| Dossier | Contenu |
|---|---|
| `crates/diaporama-core/` | moteur : lecture des photos et de la musique, composition, rendu |
| `crates/diaporama-cli/` | outil en ligne de commande |
| `app/` | interface et application Tauri (`app/src-tauri/`) |
| `docs/utilisateur/` | guide des membres |
| `lightroom/` | paramètre d'export prédéfini pour Lightroom Classic |
| `prototype/` | maquette HTML de l'interface |
| `tools/` | scripts de vérification |

### Prérequis

- Rust, installé avec [rustup](https://rustup.rs) : la version exacte, fixée par
  `rust-toolchain.toml`, s'installe toute seule ;
- Node 22.12 ou plus récent (20.19 convient aussi) ;
- `ffmpeg` et `ffprobe` dans le `PATH`, avec l'encodeur libx264 ;
- sous Linux (Debian, Ubuntu) : `libwebkit2gtk-4.1-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev
  librsvg2-dev libssl-dev` ;
- sous macOS et Windows : lancez une fois `tools/link-dev-sidecars.sh` (Git Bash sous Windows), qui
  copie votre ffmpeg là où Tauri l'exige.

### Interface

```
cd app
npm ci
npm run dev       # dans un navigateur, http://localhost:1422, avec des données fictives
npm run check
npm test
npm run build     # produit app/dist, exigé pour compiler l'application
npm run tauri dev # application complète, avec le vrai moteur
```

### Compiler et tester

À la racine, **après** `npm run build` :

```
cargo build --release
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

`tools/precheck.sh` enchaîne ces vérifications.

### Outil en ligne de commande

`diaporama-cli` crée la même vidéo sans l'interface. Il ne dépend pas de `app/dist` :

```
cargo run --release -p diaporama-cli -- <dossier-images> <musique> <sortie.mp4> [options]
cargo run --release -p diaporama-cli -- --project <project.json> <sortie.mp4> [options]
```

La seconde forme reprend un projet enregistré par l'application (titres, ordre, photos retirées,
page de fin, fond).

| Option | Effet |
|---|---|
| `--preview` | aperçu rapide en 960 × 540 au lieu de la vidéo finale en 1080p |
| `--force` | remplace une vidéo MP4 existante ; sans cette option, une sortie qui existe est refusée |
| `--skip-unreadable` | ignore, avec un avertissement, les photos disparues ou illisibles ; sinon, la première arrête tout |
| `--end-text T` | texte de la page de fin, 3 lignes au plus, séparées par `\n` (défaut : « Merci de votre attention ») |
| `--no-end-page` | pas de page de fin ; incompatible avec `--end-text` |
| `--background white\|black` | fond blanc et texte noir (défaut), ou fond noir et texte blanc |
| `--credits lightroom\|none` | `lightroom` (défaut) : titres et auteur lus dans les photos ; `none` : aucun titre de photo, auteur à donner avec `--author` |
| `--title T` | titre du diaporama (défaut : nom du dossier) |
| `--author A` | auteur du diaporama (défaut : auteur des photos) |
| `--subtitle S` | sous-titre de la page titre |
| `-h`, `--help` | affiche l'aide |

`--credits`, `--title`, `--author` et `--subtitle` ne s'utilisent pas avec `--project`.

La sortie doit être un fichier `.mp4`, hors du dossier des photos. Si la musique est trop courte,
l'outil refuse et indique combien de photos retirer. Codes de sortie : 0 succès, 1 erreur, 2 mauvaise
utilisation.

### Installateurs

`.github/workflows/release.yml` construit le DMG (Mac) et le `setup.exe` (Windows), non signés, avec
ffmpeg et ffprobe embarqués. `tauri.macos.conf.json` et `tauri.windows.conf.json` déclarent ces deux
programmes ; `tauri.conf.json` n'en déclare pas, pour que Linux s'en passe. Chaque installateur est
essayé par un rendu réel (`tools/smoke-test.sh`).

### Contribuer

Lisez [CONTRIBUTING.md](CONTRIBUTING.md) avant votre premier commit : ce dépôt refuse les adresses
courriel personnelles.

## Licence

Copyright © 2026 Club photo AL (CPAL).

Ce programme est un logiciel libre : vous pouvez le redistribuer ou le modifier selon les termes de
la licence publique générale GNU, version 3, publiée par la Free Software Foundation
(`GPL-3.0-only`, texte complet dans [LICENSE](LICENSE)). Il est distribué **sans aucune garantie**.

ffmpeg est un programme séparé, jamais lié à l'application. Les composants tiers gardent leurs
licences : voir [NOTICE.md](NOTICE.md).
