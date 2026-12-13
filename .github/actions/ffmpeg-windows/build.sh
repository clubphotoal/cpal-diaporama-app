#!/usr/bin/env bash
# Compile ffmpeg + ffprobe statiques et minimalistes (GPL : libx264, AAC natif) pour Windows x64,
# en compilation croisée depuis Linux (Ubuntu 24.04, mingw-w64 : x86_64-w64-mingw32). Même
# configuration de ffmpeg que macOS (.github/actions/ffmpeg-macos/build.sh) et mêmes sources
# épinglées (versions.env du dossier ffmpeg-macos, joint à la release sous le nom
# ffmpeg-macos-versions.env). Le ffmpeg n'est jamais lié à CPAL Diaporama : processus séparé.
# Prérequis Debian/Ubuntu : gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64 nasm pkgconf make
#   curl xz-utils bzip2.
#
# Usage : build.sh <dossier-de-sortie>   (joint à la release sous le nom ffmpeg-windows-build.sh)
#   VERSIONS_ENV=<fichier> : fichier des versions (défaut : ../ffmpeg-macos/versions.env ; pour
#   rejouer depuis la release : VERSIONS_ENV=ffmpeg-macos-versions.env).
# Sortie : <dossier>/bin/{ffmpeg,ffprobe}-x86_64-pc-windows-msvc.exe
#          <dossier>/sources/ffmpeg-windows-build.sh (ce script : à joindre à la release)
#          <dossier>/FFMPEG-LICENSE.txt
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
VERSIONS_ENV=${VERSIONS_ENV:-$HERE/../ffmpeg-macos/versions.env}
# shellcheck source=../ffmpeg-macos/versions.env
. "$VERSIONS_ENV"

HOST=x86_64-w64-mingw32
OUT=$(mkdir -p "$1" && cd "$1" && pwd)
WORK=${RUNNER_TEMP:-/tmp}/ffmpeg-windows-build
JOBS=$(nproc)
rm -rf "$WORK" && mkdir -p "$WORK" "$OUT/bin" "$OUT/sources"

fetch() { # url sha256 destination
  curl -fsSL --retry 3 -o "$3" "$1"
  echo "$2  $3" | sha256sum -c -
}

FF_TAR="$WORK/ffmpeg-$FFMPEG_VERSION.tar.xz"
X264_TAR="$WORK/x264-$X264_COMMIT.tar.bz2"
fetch "$FFMPEG_URL" "$FFMPEG_SHA256" "$FF_TAR"
fetch "$X264_URL" "$X264_SHA256" "$X264_TAR"
cp "${BASH_SOURCE[0]}" "$OUT/sources/ffmpeg-windows-build.sh"

PREFIX="$WORK/prefix"
mkdir -p "$PREFIX" "$WORK/src-x264" "$WORK/src-ffmpeg"

echo "::group::x264"
tar -xjf "$X264_TAR" -C "$WORK/src-x264" --strip-components=1
(
  cd "$WORK/src-x264"
  ./configure --prefix="$PREFIX" --host="$HOST" --cross-prefix="$HOST-" \
    --enable-static --disable-cli --disable-opencl \
    --disable-avs --disable-swscale --disable-lavf --disable-ffms --disable-gpac --disable-lsmash
  make -j"$JOBS"
  make install
)
echo "::endgroup::"

echo "::group::ffmpeg"
tar -xJf "$FF_TAR" -C "$WORK/src-ffmpeg" --strip-components=1
(
  cd "$WORK/src-ffmpeg"
  # Recherche des .pc limitée au préfixe (jamais de bibliothèque de l'hôte Linux).
  export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig" PKG_CONFIG_PATH=
  # Même jeu de composants que macOS (voir ffmpeg-macos/build.sh pour le détail). Pas de
  # --enable-nonfree ni --enable-version3 : GPL v2 ou ultérieure. -static : libgcc et
  # winpthreads sont liés dans l'exécutable (aucune DLL à embarquer).
  ./configure --prefix="$PREFIX" \
    --arch=x86_64 --target-os=mingw32 --cross-prefix="$HOST-" --enable-cross-compile \
    --pkg-config=pkg-config --pkg-config-flags=--static \
    --extra-cflags="-I$PREFIX/include" --extra-ldflags="-L$PREFIX/lib -static" \
    --extra-version=CPAL-Diaporama \
    --enable-gpl --enable-libx264 \
    --enable-static --disable-shared \
    --disable-everything --disable-autodetect --disable-network \
    --disable-doc --disable-debug --disable-ffplay \
    --enable-ffmpeg --enable-ffprobe \
    --enable-protocol=file,pipe,fd \
    --enable-demuxer=mp3,aac,mov,flac,wav,ogg,rawvideo \
    --enable-muxer=mp4,ipod,adts,flac,ogg,null,f32le \
    --enable-decoder=mp3,mp3float,aac,flac,vorbis,h264,rawvideo,pcm_u8,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_s32be,pcm_f32le,pcm_f64le \
    --enable-encoder=libx264,aac,flac,vorbis,pcm_s16le,pcm_f32le \
    --enable-parser=aac,aac_latm,mpegaudio,flac,vorbis,h264 \
    --enable-bsf=aac_adtstoasc \
    --enable-filter=scale,format,aformat,aresample,atrim,trim,asetpts,setpts,volume,adelay,apad,silenceremove,fps,null,anull,volumedetect
  # Cible mingw : les programmes s'appellent ffmpeg.exe / ffprobe.exe (EXESUF), aussi pour make.
  make -j"$JOBS" ffmpeg.exe ffprobe.exe
)
echo "::endgroup::"

for tool in ffmpeg ffprobe; do
  exe="$OUT/bin/$tool-x86_64-pc-windows-msvc.exe"
  cp "$WORK/src-ffmpeg/$tool.exe" "$exe"
  "$HOST-strip" "$exe"
  # Seules les DLL système de Windows sont admises : ni libgcc, ni winpthreads, ni x264 en DLL.
  dlls=$("$HOST-objdump" -p "$exe" | sed -n 's/^[[:space:]]*DLL Name: //p')
  echo "$tool : $(echo "$dlls" | tr '\n' ' ')"
  if echo "$dlls" | grep -Eiq '^(lib|msys)'; then
    echo "::error::$tool dépend d'une DLL hors système" >&2
    exit 1
  fi
done

# Licences : GPL v2 de ffmpeg (la configuration exclut version3), x264 (GPL v2+), notice ffmpeg.
# Le runtime mingw-w64 (CRT, winpthreads) lié statiquement est sous licences permissives
# (domaine public / ZPL / MIT) ; libgcc : GPL avec exception d'édition de liens.
{
  echo "ffmpeg $FFMPEG_VERSION et x264 ($X264_COMMIT), compilés par CPAL Diaporama (mingw-w64)."
  echo "Sources exactes : voir NOTICE.md et les fichiers ffmpeg-*.tar.xz / x264-*.tar.bz2 de la release."
  echo "Script de compilation : ffmpeg-windows-build.sh (versions : ffmpeg-macos-versions.env)."
  echo
  echo "=== ffmpeg : LICENSE.md ==="
  tar -xJOf "$FF_TAR" "ffmpeg-$FFMPEG_VERSION/LICENSE.md"
  echo
  echo "=== ffmpeg : COPYING.GPLv2 ==="
  tar -xJOf "$FF_TAR" "ffmpeg-$FFMPEG_VERSION/COPYING.GPLv2"
  echo
  echo "=== x264 : COPYING ==="
  tar -xjOf "$X264_TAR" "x264-$X264_COMMIT/COPYING"
} > "$OUT/FFMPEG-LICENSE.txt"

ls -l "$OUT/bin" "$OUT/sources"
