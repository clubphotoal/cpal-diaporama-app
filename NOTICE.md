# Licences

CPAL Diaporama, © 2026 Club photo AL (CPAL), est distribué sous la licence publique générale GNU,
version 3 seulement (`GPL-3.0-only`) : voir `LICENSE` (`LICENSE.txt` dans l'application installée).
Code source : <https://github.com/clubphotoal/cpal-diaporama-app>.

Les composants tiers ci-dessous gardent leurs propres licences.

# Composants tiers

## ffmpeg, ffprobe et x264 — GPL

CPAL Diaporama utilise ffmpeg pour encoder la vidéo (libx264 et encodeur AAC natif) et ffprobe
pour vérifier le résultat. Ils sont toujours lancés comme **programmes séparés** et ne sont
jamais liés au binaire de CPAL Diaporama. Ils sont distribués **non modifiés**, avec leur licence (`FFMPEG-LICENSE.txt`, installée à côté de
l'application : `Contents/Resources` sous macOS, dossier d'installation sous Windows).

| Système | Binaire embarqué | Licence | Sources exactes |
|---|---|---|---|
| macOS (DMG universel arm64 + x86_64) | ffmpeg 8.1.3 et x264 (branche `stable`, commit `b35605ace3ddf7c1a5d67a2eb553f034aef41d55`), **compilés par le projet**, statiques, sans `--enable-nonfree` ni `--enable-version3` | GPL version 2 ou ultérieure | `ffmpeg-8.1.3.tar.xz`, `x264-b35605ace3ddf7c1a5d67a2eb553f034aef41d55.tar.bz2` et le script `ffmpeg-macos-build.sh` (options de configuration comprises), **joints à chaque release** |
| Windows (x64) | ffmpeg 8.1.3 et x264 (mêmes versions et mêmes archives que macOS), **compilés par le projet** en compilation croisée (mingw-w64), statiques, sans `--enable-nonfree` ni `--enable-version3` ; le runtime mingw-w64 et libgcc sont liés statiquement | GPL version 2 ou ultérieure | mêmes `ffmpeg-8.1.3.tar.xz` et `x264-b35605ace3ddf7c1a5d67a2eb553f034aef41d55.tar.bz2` que macOS, script `ffmpeg-windows-build.sh` et `SOURCES-WINDOWS.txt`, **joints à chaque release** |

Les versions exactes, les mêmes pour les deux systèmes, sont fixées dans
`ffmpeg-macos-versions.env` (`.github/actions/ffmpeg-macos/versions.env` dans le dépôt). Chaque version
publiée contient ces archives sources, accompagnées des sommes SHA-256 (`SHA256SUMS`). Sites des projets :

- ffmpeg : <https://ffmpeg.org/download.html> (licences : <https://ffmpeg.org/legal.html>) ;
- x264 : <https://www.videolan.org/developers/x264.html> ;
- mingw-w64 : <https://www.mingw-w64.org/>.

Texte des licences : GPL v2 <https://www.gnu.org/licenses/old-licenses/gpl-2.0.html>, GPL v3
<https://www.gnu.org/licenses/gpl-3.0.html>. Le code de CPAL Diaporama et ces programmes
communiquent seulement par la ligne de commande et les tubes d'entrée/sortie standard.

Toute personne qui reçoit CPAL Diaporama peut obtenir les sources correspondantes des programmes
GPL en les téléchargeant sur la page de la release dont provient son installateur ; en cas de
difficulté, le club les fournit sur demande.

## Police Open Sans Semibold — Apache License 2.0

Police embarquée dans l'application, © 2011 Google Corporation, sous licence
Apache 2.0 (<http://www.apache.org/licenses/LICENSE-2.0>). Open Sans est une marque de Google.

## Bibliothèques Rust

La plupart des dépendances Rust sont sous licences permissives (MIT, Apache-2.0, BSD, Zlib…).
Quelques-unes sont sous **MPL-2.0** (<https://www.mozilla.org/MPL/2.0/>), notamment **Symphonia**
(décodage de la musique). Elles sont utilisées non modifiées ; `Cargo.lock` donne leurs versions
exactes, et leur code source est publié sur <https://crates.io>. `deny.toml` liste les licences
admises, que `cargo deny` contrôle.

## Interface (bibliothèques JavaScript embarquées)

L'interface est compilée dans l'application ; aucune ressource n'est chargée depuis Internet.

- **Poppins** (`@fontsource/poppins`) : police © 2020 The Poppins Project Authors, sous **SIL Open Font
  License 1.1** (<https://openfontlicense.org>), embarquée telle quelle ;
- **Lucide** (`@lucide/svelte`) : icônes, licence ISC ; certaines viennent de Feather, © Cole Bemis, licence MIT ;
- **Svelte**, **Tauri** (`@tauri-apps/*`) : licences MIT ou Apache-2.0.
