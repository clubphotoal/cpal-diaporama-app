# CPAL Diaporama

Application de création de diaporamas vidéo synchronisés sur une musique, à partir d'un dossier
de JPEG exportés par Lightroom Classic. Moteur Rust sans interface (`diaporama-core`), CLI et
application Tauri (`app/`), avec installateurs macOS et Windows. Version courante : `Cargo.toml`
(`workspace.package.version`). Prototype HTML de l'interface : `prototype/`. Aucun accès réseau, sauf les mises à jour automatiques acceptées par l'usager (voir `updates.rs`).

Les codes D-xx, V-xx, E-x, F-x, M-x et les mentions « audit », ici et dans le code, renvoient à des
notes de conception non publiées.

## Organisation

- `crates/diaporama-core/` : moteur (`audio`, `photos`, `tags`, `timeline`, `compose`, `text`,
  `render`, `loudness` (niveau sonore du club, D-40 : copie du module de CPAL Video, tests identiques), `settings`, et pour le dossier Lightroom `source`, `metadata`, `project`, `suggest` (titres suggérés, D-41)), tests dans
  `tests/` ; `tests/common/lightroom_export.rs` génère des dossiers d'export synthétiques.
- `crates/diaporama-cli/` : binaire `diaporama-cli` (dossier d'export + musique → MP4), tests de
  bout en bout dans `tests/cli.rs` (ffmpeg/ffprobe requis).
- `app/` : application Tauri 2 + Svelte 5 + TypeScript (Vite, port 1422).
  - `app/src/lib/api.ts` : **toute** requête au backend passe par l'interface `Api` ; deux
    implémentations, `api.tauri.ts` (`invoke`, commandes Rust en snake_case) et `api.mock.ts`
    (données fictives du prototype, choisie quand `window.__TAURI_INTERNALS__` est absent, donc
    `npm run dev` dans un navigateur fonctionne). Types miroirs des types `serde` : `types.ts`.
  - `app/src/lib/logic.ts` : fonctions pures testées (filtre « Sans titre », éléments bloquants
    et avertissements D-33, minimum 4 s par photo et message E4, durée = 10 s + audible + clôture de 9 s avec page de fin, sinon 2 s ; D-38, D-39).
  - `app/src/lib/store.svelte.ts` : état (runes), actions, annonces `aria-live` ; composants dans
    `cards/` (cinq cartes), `side/` (« Votre diaporama »), `components/`, `popups/`.
    `popups/MockDialogs.svelte` (fenêtres simulées) n'est monté que hors Tauri.
  - `app/src-tauri/` : crate `cpal-diaporama-app` (lib + binaire `cpal-diaporama`), plugins
    `dialog` et `opener` (D-03), plus `updater` (côté Rust seulement, aucune permission), CSP stricte. `src/state.rs` (`Backend` : projet courant,
    musique de la session, réglages, ffmpeg, un seul rendu à la fois) contient toute la logique,
    sans Tauri, donc testable sans fenêtre ; `commands.rs` n'en est qu'une enveloppe
    (`spawn_blocking`) ; `views.rs` (modèle de vue = `types.ts`), `images.rs` (vignettes et
    aperçus du moteur en data-URL), `render_job.rs` (travail du moteur, erreurs en français),
    `preset.rs` (paramètre Lightroom embarqué, installation atomique), `recent.rs`, `updates.rs` (mises à jour, ci-dessous), `paths.rs`
    (chemins, validation), `logging.rs` (`<données>/logs`, quotidien, 7 fichiers).
  - D-41 : commandes `suggest_missing_titles`, `accept_suggested_titles` (marqueur
    `title_suggested` du projet, jamais écrit dans les fichiers) et `forget_project` (« Retirer » un
    projet récent : supprime seulement `projects/<id>`, vignettes et aperçus composés ; `<id>`
    recalculé depuis le dossier, refus du projet ouvert) ; `recents` relu par `goHome()`.
  - Fichiers : réglages, projets, journaux dans `data_root()` (`<données>/CPAL Diaporama/`) ;
    cache (vignettes `thumbs/<projet>/`, aperçus composés `stage/<projet>/`, aperçus vidéo
    `previews/`, copie de la musique `music/`) dans le dossier de cache de Tauri (`$APPCACHE`),
    exposé au protocole d'asset **seulement pour `previews/` et `music/`** (portée
    `$APPCACHE/previews/**` et `$APPCACHE/music/**` ; vignettes et aperçus composés passent en
    data-URL) ; `previews/` et `music/` sont vidés au lancement.
    Dernier dossier source / de sortie : clés `last_source_folder`, `last_output_dir` de
    `settings.json`. Auteur par défaut (« Paramètres ») : clé `default_author`, commande
    `set_default_author` ; l'emporte sur l'auteur des photos pour un nouveau projet. Tout nom de photo ou chemin venu de l'interface est revalidé côté Rust ;
    `open_file`/`reveal_file` n'ouvrent que les fichiers produits par l'application ou du cache.
  - Audit (v1.1) : instance unique par verrou de fichier `instance.lock` dans `data_root` (sans
    plugin) ; `active-render.json` journalise le chemin exact du `<sortie>.mp4.cpal-part` en cours
    (seul fichier supprimé au lancement) ; sauvegarde d'un paramètre Lightroom personnalisé dans
    `data_root/preset-backup/` (jamais dans `User Presets`) ; journaux sans répertoire personnel
    (remplacé par `~`) ; ouvertures de projet en file (M-8) ; `render-progress.stale` pour un
    aperçu périmé (M-9) ; réglages jamais écrits si leur lecture a échoué (F-5).
  - CSP : `media-src 'self' blob: asset: http://asset.localhost` (lecture de l'aperçu MP4 et de la
    musique par l'interface via le protocole d'asset) ; `img-src` autorise `data:` (vignettes).
  - Niveau sonore du club (D-40) : le rendu mesure la musique (`audio::measure_range`), applique un
    gain statique `volume=` et pose l'étiquette `cpal-loudness` ; le bilan arrive dans
    `ProgressEvent.sound`. Commandes `measure_music` (prévention, carte Musique) et
    `check_videos_sound` / `cancel_sound_check` (« Vérifier le son de vidéos… » dans « Paramètres » :
    la boîte native est ouverte côté Rust, événement `sound://progress`). Jamais bloquant.
  - Dépôt d'un dossier sur la fenêtre : filtré en Rust (événement `folder-dropped`, dossiers
    seulement) ; progression du rendu : événement `render-progress`.
- `fixtures/exports/` : futurs vrais exports LrC (V-13, V-14) ; `.github/workflows/ci.yml` : CI.
- **CI GitHub** : la CI automatique (push sur main, PR) ne teste que Linux et ignore les changements de documentation ;
  macOS et Windows seulement par lancement manuel (`gh workflow run ci.yml --ref <branche> -f
  systemes=tous`), **une fois**, sur le commit à étiqueter (version déjà changée) ; `-f
  systemes=windows` ou `macos` pour mettre au point un seul système ;
  `release.yml` ne relance pas la CI, il exige cette exécution réussie sur le même commit. Cache
  Rust écrit seulement par main et par un lancement manuel. Avant tout `git push` :
  `tools/precheck.sh` (~8 min ; `--rapide` sans tests Rust).
- `tools/gen-audio-fixtures.sh` : régénère les MP3 synthétiques de `tests/fixtures/audio/`.
- `deny.toml`, `LICENSE` (GPL-3.0-only, embarquée en `LICENSE.txt`), `NOTICE.md` : licences et chaîne d'approvisionnement ; `deny.toml` interdit aussi toute télémétrie et tout client HTTP/WebSocket autre que
  `reqwest` sous `tauri-plugin-updater` (`[bans] deny`, `wrappers`), sur les plateformes construites.
- Packaging : `app/src-tauri/tauri.macos.conf.json` (DMG universel, signature ad hoc `-`,
  D-37) et `tauri.windows.conf.json` (NSIS `currentUser`, français) déclarent les sidecars
  `binaries/ffmpeg|ffprobe-<triplet>` (dossier ignoré par git) ; `tauri.conf.json` n'en déclare pas,
  pour que Linux marche sans. `.github/actions/ffmpeg-macos` (compilation, cache, lipo) et
  `ffmpeg-windows` (compilation croisée mingw-w64, mêmes sources que macOS) les fournissent ; `release.yml` (tag `v*` ou dispatch) ;
  `tools/smoke-test.sh` (rendu réel par le CLI avec le sidecar), `tools/link-dev-sidecars.sh`.
  Guide membre : `docs/utilisateur/`.
- **Mises à jour** (`app/src-tauri/src/updates.rs`, greffon `tauri-plugin-updater` utilisé côté Rust
  seulement : aucune permission `updater:*`, URL figées dans le code). Aucune requête automatique tant que
  l'usager n'a pas choisi « stable » ou « bêta » (`update_mode` : `ask|off|stable|beta`, défaut
  `ask`). Pas d'appel à `api.github.com` : un JSON statique des releases, au plus une fois par 24 h
  (horodatage `update_last_check` écrit AVANT la requête), 60 s minimum pour le bouton manuel,
  délai réseau 10 s. Jamais de version <= courante (semver). Signature minisign obligatoire ;
  clé publique dans `tauri.conf.json` (`plugins.updater.pubkey`), vide = `supported=false`.
  Bouton manuel : vérifie dans tous les modes ; en `ask`/`off`, canal de la version installée
  (`check_channel`), réglage inchangé, jamais de page web ouverte d'office.
  Linux : `supported=false` (vérification manuelle pour information, installation refusée).
  Installation refusée pendant un rendu. Commandes : `update_status`,
  `set_update_mode`, `check_update`, `skip_update` (`update_skipped_version`), `install_update`
  (événement `update://progress`), `restart_app`. Points d'accès : stable
  `releases/latest/download/manifeste.json`, bêta `releases/download/canal-beta/beta.json`
  (maintenu par `.github/workflows/canaux.yml`) ; manifeste produit par `tools/manifeste-maj.sh`.
  En debug seulement, `CPAL_UPDATE_ENDPOINT` remplace l'URL. Clé de signature : `CONTRIBUTING.md`.
  Guide membre : `docs/utilisateur/mises-a-jour.md`.
- ffmpeg/ffprobe : processus séparés (GPL), jamais liés au binaire.

## Commandes

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace            # compiler app/src-tauri exige app/dist (voir ci-dessous) ;
                                  # tests de bout en bout de la couche des commandes : ffmpeg requis,
                                  # ~1 min (le test sur fixtures/exports/Diaporama est sauté s'il est absent)
```

Interface (dans `app/`, Node 20.19+ ; `.npmrc` active `legacy-peer-deps`) :

```
npm ci                # installation
npm run dev           # Vite sur http://localhost:1422 (mode démonstration, backend fictif)
npm run check         # svelte-check + tsc
npm test              # vitest (fonctions pures + parcours de l'état sur le backend fictif)
npm run build         # produit app/dist, requis par `cargo build/clippy/test` de app/src-tauri
npm run tauri dev     # application complète (moteur réel)
```

Dépendances Linux de l'application : `libwebkit2gtk-4.1-dev libsoup-3.0-dev
libjavascriptcoregtk-4.1-dev librsvg2-dev libssl-dev`.

## CLI

```
cargo run -p diaporama-cli -- <dossier-images> <musique> <sortie.mp4> [--preview] \
    [--force] [--skip-unreadable] \
    [--credits lightroom|none] [--title T] [--author A] [--subtitle S] \
    [--end-text T | --no-end-page] [--background white|black]
cargo run -p diaporama-cli -- --project <project.json> <sortie.mp4> [--preview] \
    [--force] [--skip-unreadable] \
    [--end-text T | --no-end-page] [--background white|black]
```

Codes de sortie : 0 succès, 1 erreur, 2 usage. Le CLI n'écrit jamais de projet. Il n'écrit rien
dans le dossier source, ni sur la musique ni sur une photo : le **moteur** refuse (audit du
2026-11-30, E1) toute sortie qui n'est pas un `.mp4`, qui porte une extension Lightroom/photo
(`.lrcat`, `.lrcat-data`, `.lrdata`, `.lrtemplate`, `.lrlibrary`, `.xmp`, `.dng`, `.jpg`), qui
existe sans être un MP4 (signature `ftyp`), ou qui est la musique, une photo ou sous le dossier
source (chemins canoniques). Le CLI refuse en plus une sortie qui existe déjà, sauf `--force`
(qui ne remplace qu'un MP4), et s'arrête sur la première photo disparue ou illisible, sauf
`--skip-unreadable`. Il ne nettoie aucun fichier : seul son propre `<sortie>.cpal-part` est
écrit (et supprimé en cas d'échec, d'annulation ou de Ctrl-C).

## Règles

- **Aucune adresse courriel personnelle, jamais** : ni dans un commit (auteur, committer, message,
  `Co-authored-by`), ni dans un fichier, une capture, une PR ou un log. Ce dépôt est destiné à
  être public et son historique ne s'efface pas.
  - Avant le premier commit dans un clone : `tools/installer-hooks.sh` (active `.githooks/`), puis
    `git config user.email "<id>+<compte>@users.noreply.github.com"` **dans ce dépôt**. Vérifier
    avec `git config user.email` ; ne pas se fier à la configuration globale.
  - Adresses admises : `…@users.noreply.github.com`, `noreply@github.com`,
    `noreply@anthropic.com` (et `support@github.com` dans la signature de Dependabot).
  - Contrôle : `tools/verifier-courriels.sh` (hooks, `tools/precheck.sh`, CI `courriels.yml`). Ne
    jamais le contourner (`--no-verify`) ni élargir sa liste sans l'accord de l'utilisateur.
  - Si une adresse est passée : ne pas pousser, corriger le commit, prévenir l'utilisateur.
- Pas de nom d'utilisateur réel ni de chemin personnel dans le code, les tests ou les captures
  (exemples fictifs : `marie`, `helene`).
- **Ne jamais modifier CPAL Video** : source en lecture
  seule, le code est copié puis diverge (D-07).
- **Essais d'abord en local, sous Linux ou dans le prototype web** : `tools/precheck.sh`,
  `cargo test`, `tools/smoke-test.sh` (avec un ffmpeg minimal compilé en local si besoin),
  `npm run dev` (backend fictif) ou `npm run tauri dev`.
- **Aucun build ni CI macOS ou Windows sans la confirmation explicite de l'utilisateur**, demandée
  à chaque fois, avec ce qui a déjà été vérifié en local ;
  un accord vaut pour un seul lancement. Sont concernés : `gh workflow run ci.yml -f
  systemes=windows|macos|tous`, la pose ou le déplacement d'une étiquette `v*` (lance
  `release.yml`), `gh workflow run release.yml`, la relance d'un run contenant des jobs macOS ou
  Windows. Seule la CI automatique (push sur main, PR : Linux seul) part sans demande.
- Invariants de synchronisation, à préserver et à garder testés :
  - n = ⌈échantillons × fps / fréquence⌉, exactement ;
  - jamais `-shortest` ;
  - écriture dans un `<sortie>.cpal-part`, vérification ffprobe, puis renommage (3 essais sur
    ~2 s) **sans suppression préalable** de l'ancienne vidéo ; si seul le renommage échoue, le
    `.cpal-part` vérifié est conservé et son chemin figure dans l'erreur ;
  - aucun nettoyage par motif (et l'extension `cpal-part`, jamais `part` : CPAL Video supprime les `*.part`) : `render::remove_part_file` ne supprime qu'un chemin
    précis portant le marqueur `.cpal-part` ;
  - jamais de photo retirée en silence : `timeline::plan` renvoie `TimelineError::MusicTooShort`
    (minimum 4,0 s par photo) ;
  - sortie MP4 1080p30 seulement ; mémoire bornée (fenêtre glissante de diapositives, `render.rs`) ;
  - ffmpeg cherché : sidecar à côté de l'exécutable, réglage, puis PATH ; libx264 exigé.
- Interface : fidèle au prototype validé `prototype/` (D-34) ; ne pas y ajouter le panneau
  « Scénarios ». Aucune requête réseau ni CDN depuis l'interface (polices embarquées par `@fontsource`). Les capacités
  Tauri restent minimales : pas de `fs`, `http`, `shell`, `store`, ni de permission `updater` (le greffon sert côté Rust seulement) ; ouvrir/révéler un
  fichier passe par des commandes Rust, jamais par une permission `opener` côté interface.
