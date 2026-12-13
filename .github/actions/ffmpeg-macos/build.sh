#!/usr/bin/env bash
# Compile ffmpeg + ffprobe statiques et minimalistes (GPL : libx264, AAC natif) pour macOS,
# en arm64 et en x86_64 (compilation croisée depuis un runner arm64), puis les fusionne avec
# `lipo`. Le ffmpeg n'est jamais lié à CPAL Diaporama : processus séparé.
#
# Usage : build.sh <dossier-de-sortie>
# Sortie : <dossier>/bin/{ffmpeg,ffprobe}-{aarch64-apple-darwin,x86_64-apple-darwin,universal-apple-darwin}
#          <dossier>/sources/ (archives sources exactes + script + licences : à joindre à la release)
#          <dossier>/FFMPEG-LICENSE.txt
# Compatible bash 3.2 (celui de macOS).
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=versions.env
. "$HERE/versions.env"
export MACOSX_DEPLOYMENT_TARGET

OUT=$(mkdir -p "$1" && cd "$1" && pwd)
WORK=${RUNNER_TEMP:-/tmp}/ffmpeg-macos-build
JOBS=$(sysctl -n hw.ncpu)
rm -rf "$WORK" && mkdir -p "$WORK" "$OUT/bin" "$OUT/sources"

fetch() { # url sha256 destination
  curl -fsSL --retry 3 -o "$3" "$1"
  echo "$2  $3" | shasum -a 256 -c -
}

FF_TAR="$OUT/sources/ffmpeg-$FFMPEG_VERSION.tar.xz"
X264_TAR="$OUT/sources/x264-$X264_COMMIT.tar.bz2"
fetch "$FFMPEG_URL" "$FFMPEG_SHA256" "$FF_TAR"
fetch "$X264_URL" "$X264_SHA256" "$X264_TAR"
cp "$HERE/build.sh" "$OUT/sources/ffmpeg-macos-build.sh"
cp "$HERE/versions.env" "$OUT/sources/ffmpeg-macos-versions.env"

build_arch() { # arch (arm64|x86_64)
  local arch=$1 host ffarch cross=""
  case "$arch" in
    arm64) host=aarch64-apple-darwin; ffarch=aarch64 ;;
    x86_64) host=x86_64-apple-darwin; ffarch=x86_64; cross="--enable-cross-compile" ;;
  esac
  local prefix="$WORK/prefix-$arch" cc="clang -arch $arch"
  local flags="-mmacosx-version-min=$MACOSX_DEPLOYMENT_TARGET"
  mkdir -p "$prefix" "$WORK/src-x264-$arch" "$WORK/src-ffmpeg-$arch"

  echo "::group::x264 ($arch)"
  tar -xjf "$X264_TAR" -C "$WORK/src-x264-$arch" --strip-components=1
  (
    cd "$WORK/src-x264-$arch"
    CC="$cc" ./configure --prefix="$prefix" --host="$host" \
      --enable-static --enable-pic --disable-cli --disable-opencl \
      --disable-avs --disable-swscale --disable-lavf --disable-ffms --disable-gpac --disable-lsmash \
      --extra-cflags="$flags" --extra-ldflags="$flags"
    make -j"$JOBS"
    make install
  )
  echo "::endgroup::"

  echo "::group::ffmpeg ($arch)"
  tar -xJf "$FF_TAR" -C "$WORK/src-ffmpeg-$arch" --strip-components=1
  (
    cd "$WORK/src-ffmpeg-$arch"
    export PKG_CONFIG_PATH="$prefix/lib/pkgconfig"
    # Tout est désactivé, puis seul ce que le moteur utilise est réactivé :
    #  - entrée : trames RGB24 brutes sur stdin, musique mp3 / aac(m4a) / flac / wav / ogg-vorbis ;
    #  - filtres de rendu.rs (scale, format, silenceremove, atrim, asetpts, volume, adelay, apad) ;
    #    `volume` : gain statique du niveau sonore du club (D-40) ;
    #  - sortie : libx264 + AAC natif dans un MP4 ; ffprobe relit ce MP4 ;
    #  - vérification du MP4 (render.rs, max_volume_db) : filtre volumedetect vers la sortie
    #    « -f null », dont l'encodeur audio par défaut est pcm_s16le ;
    #  - contrôle du son (D-40, repli si symphonia ne lit pas une vidéo) : PCM f32le sur stdout.
    # Pas de --enable-nonfree ni --enable-version3 : l'ensemble reste sous GPL v2 ou ultérieure.
    ./configure --prefix="$prefix" \
      --cc="$cc" --arch="$ffarch" --target-os=darwin $cross \
      --extra-cflags="$flags -I$prefix/include" --extra-ldflags="$flags -L$prefix/lib" \
      --pkg-config-flags=--static \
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
    make -j"$JOBS" ffmpeg ffprobe
  )
  echo "::endgroup::"

  for tool in ffmpeg ffprobe; do
    cp "$WORK/src-ffmpeg-$arch/$tool" "$WORK/$tool-$arch"
    strip -x "$WORK/$tool-$arch"
    # Pas de bibliothèque hors système (Homebrew, etc.) : seulement /usr/lib et /System.
    if otool -L "$WORK/$tool-$arch" | tail -n +2 | awk '{print $1}' | grep -Ev '^(/usr/lib/|/System/)'; then
      echo "::error::$tool ($arch) dépend de bibliothèques hors système" >&2
      exit 1
    fi
  done
}

build_arch arm64
build_arch x86_64

for tool in ffmpeg ffprobe; do
  cp "$WORK/$tool-arm64" "$OUT/bin/$tool-aarch64-apple-darwin"
  cp "$WORK/$tool-x86_64" "$OUT/bin/$tool-x86_64-apple-darwin"
  lipo -create "$WORK/$tool-arm64" "$WORK/$tool-x86_64" -output "$OUT/bin/$tool-universal-apple-darwin"
done
# Signature ad hoc (D-37 : ni identité Apple ni notarisation). Nécessaire : `strip` et `lipo`
# invalident la signature de l'éditeur de liens, et un binaire arm64 non signé est refusé.
for f in "$OUT"/bin/*; do
  codesign --force --sign - "$f"
  codesign --verify "$f"
done

# Licences : GPL v2 de ffmpeg (la configuration exclut version3), x264 (GPL v2+), notice ffmpeg.
{
  echo "ffmpeg $FFMPEG_VERSION et x264 ($X264_COMMIT), compilés par CPAL Diaporama."
  echo "Sources exactes : voir NOTICE.md et les fichiers ffmpeg-*.tar.xz / x264-*.tar.bz2 de la release."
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
