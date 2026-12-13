# CPAL Diaporama

Application de création de diaporamas vidéo synchronisés sur une musique, à partir d'un dossier
de JPEG exportés par Lightroom Classic avec le paramètre d'export prédéfini « CPAL Diaporama ».
La vidéo (MP4 1080p30) comprend une page titre, les photos avec leur titre, des fondus
enchaînés et un crédit musical. Aucun accès réseau.

**État : phase 4 (packaging et CI) écrite, non encore essayée sur les runners macOS et Windows ; phase 3, étape B.** Le moteur (`diaporama-core`) et l'outil en ligne de commande
(`diaporama-cli`) fonctionnent. L'application (`app/`, Tauri 2 + Svelte 5) a son interface
complète, fidèle au prototype validé, branchée sur le moteur par les commandes Rust (projet,
photos, musique, aperçus, rendu, installation du paramètre Lightroom) ; reste à l'essayer dans
une vraie fenêtre (phase 4 : packaging). Le prototype de
l'interface est dans `prototype/`.

## Télécharger et installer

- **Télécharger** : [page des versions](https://github.com/clubphotoal/cpal-diaporama-app/releases). Choisissez la version la plus récente
  (la première en haut de la page), puis ouvrez sa section **Assets** : `.dmg` pour Mac,
  `-setup.exe` pour Windows.
- **Installer et utiliser** : [guide du membre, pas à pas](docs/utilisateur/README.md).

## Construire et tester

Prérequis : Rust stable, `ffmpeg` et `ffprobe` (avec libx264) dans le `PATH`.

```
cargo build --release
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Interface (app/)

Prérequis : Node 20.19+ ; sous Linux, `libwebkit2gtk-4.1-dev libsoup-3.0-dev
libjavascriptcoregtk-4.1-dev librsvg2-dev libssl-dev`.

```
cd app
npm ci
npm run dev       # navigateur, http://localhost:1422 : interface avec données fictives
npm run check && npm test
npm run build     # app/dist, requis avant de compiler app/src-tauri
npm run tauri dev # application Tauri (moteur réel)
```

## Installateurs (phase 4)

`.github/workflows/release.yml` (étiquette `v*` ou lancement manuel) construit un DMG universel
(macOS, arm64 + x86_64) et un `setup.exe` NSIS (Windows), tous deux **sans signature** (décision
D-37), avec ffmpeg/ffprobe embarqués comme sidecars Tauri. `tauri.conf.json` ne déclare pas de
sidecar (Linux, `tauri dev` et `cargo test` fonctionnent sans) ; `tauri.macos.conf.json` et
`tauri.windows.conf.json` sont fusionnés par Tauri sur leur système et l'exigent dans
`app/src-tauri/binaries/` (ignoré par git). Pour développer sous macOS ou Windows :
`tools/link-dev-sidecars.sh` y copie le ffmpeg du `PATH`. Test de fumée des installateurs :
`tools/smoke-test.sh <triplet>`. Guide des membres : `docs/utilisateur/`.

## Utiliser le CLI

```
diaporama-cli <dossier-images> <musique> <sortie.mp4> [--preview]
              [--credits lightroom|none] [--title T] [--author A] [--subtitle S]
diaporama-cli --project <project.json> <sortie.mp4> [--preview]
```

- `--preview` : aperçu 960x540 rapide au lieu du rendu final 1080p30.
- `--credits lightroom` (défaut) : titres des photos et auteur lus dans les fichiers ;
  `none` : aucun titre de photo, auteur à donner avec `--author`.
- Le titre du diaporama est le nom du dossier, sauf avec `--title`.
- Code de sortie : 0 succès, 1 erreur (musique trop courte, titre ou auteur vide…), 2 usage.

La musique doit durer au moins 4 s par photo ; sinon le CLI refuse et indique combien de photos
retirer, sans jamais en retirer en silence.

## Contribuer

Voir `CONTRIBUTING.md`. Après avoir cloné le dépôt, lancez **une fois** `tools/installer-hooks.sh` :
aucune adresse courriel personnelle ne doit entrer dans l'historique.

## Licence

Copyright © 2026 Club photo AL (CPAL).

Ce programme est un logiciel libre : vous pouvez le redistribuer ou le modifier selon les termes de
la licence publique générale GNU, version 3, publiée par la Free Software Foundation
(`GPL-3.0-only`, texte complet dans `LICENSE`). Il est distribué **sans aucune garantie**.

ffmpeg est un processus séparé, jamais lié au programme. Les composants tiers gardent leurs
licences : voir `NOTICE.md` (et `deny.toml` pour les dépendances Rust).
