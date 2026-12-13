#!/usr/bin/env bash
# Génère le corpus de test audio (plan §7.1) : des MP3 **synthétiques** (sinusoïdes), petits,
# couvrant CBR/VBR, avec/sans en-tête Xing/LAME, 44,1/48 kHz, mono/stéréo, durées variées (dont
# une non multiple d'une trame), tags complets/partiels/absents, un nom « Artiste - Titre.mp3 »,
# un MP3 tronqué et un faux MP3 (texte). Aucune musique réelle : uniquement des tons générés par
# ffmpeg (`lavfi`/`sine`).
#
# Usage : tools/gen-audio-fixtures.sh
# Écrit dans crates/diaporama-core/tests/fixtures/audio/ (relatif à la racine du dépôt) et régénère
# durations.json (durée de référence « connue par construction », en échantillons, à partir de
# `-t` × fréquence — avant tout effet d'arrondi d'encodeur, voir la note sur l'en-tête LAME dans
# tests/audio.rs).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
OUT_DIR="$REPO_ROOT/crates/diaporama-core/tests/fixtures/audio"

command -v ffmpeg >/dev/null || {
    echo "ffmpeg est requis (sudo apt install ffmpeg)." >&2
    exit 1
}

mkdir -p "$OUT_DIR"
rm -f "$OUT_DIR"/*.mp3

FFMPEG=(ffmpeg -y -hide_banner -loglevel error -nostdin)

# Accumule les entrées JSON de durations.json au fur et à mesure.
JSON_ENTRIES=()

# gen_sine <fichier> <durée_s> <fréquence_sr> <canaux> <mode:cbr|vbr> <xing:0|1> [metadata...]
#
# <metadata...> est passé tel quel à ffmpeg, typiquement `-metadata title=... -metadata
# artist=...` ou `-map_metadata -1` pour ne poser aucun tag.
gen_sine() {
    local name="$1" duration="$2" rate="$3" channels="$4" mode="$5" xing="$6"
    shift 6
    local metadata=("$@")
    local out="$OUT_DIR/$name"

    local codec_opts=()
    if [[ "$mode" == "cbr" ]]; then
        # Débit bas : fichiers petits (< 60 Ko visés) et suffisants pour un ton pur.
        codec_opts=(-c:a libmp3lame -b:a 48k)
    else
        codec_opts=(-c:a libmp3lame -q:a 6)
    fi

    "${FFMPEG[@]}" \
        -f lavfi -i "sine=frequency=440:sample_rate=$rate:duration=$duration" \
        -ac "$channels" -ar "$rate" \
        "${codec_opts[@]}" \
        -write_xing "$xing" \
        "${metadata[@]}" \
        "$out"

    local samples
    samples=$(awk -v d="$duration" -v r="$rate" 'BEGIN { printf "%d", (d * r) + 0.5 }')
    JSON_ENTRIES+=("  \"$name\": {\"sample_rate\": $rate, \"channels\": $channels, \"duration_s\": $duration, \"samples\": $samples, \"mode\": \"$mode\", \"xing\": $( [[ "$xing" == "1" ]] && echo true || echo false )}")
    echo "généré : $name ($(du -h "$out" | cut -f1))"
}

# --- A. Matrice d'encodage (CBR/VBR × Xing/non × fréquence × canaux × durée) -----------------
gen_sine "cbr_44100_mono_xing.mp3" 5.000 44100 1 cbr 1 \
    -metadata title="Trame 1" -metadata artist="Artiste 1"
gen_sine "cbr_44100_mono_noxing.mp3" 5.000 44100 1 cbr 0 \
    -metadata title="Trame 2" -metadata artist="Artiste 2"
gen_sine "cbr_48000_stereo_xing.mp3" 3.000 48000 2 cbr 1 \
    -metadata title="Trame 3" -metadata artist="Artiste 3"
gen_sine "vbr_44100_stereo_xing.mp3" 4.000 44100 2 vbr 1 \
    -metadata title="Trame 4" -metadata artist="Artiste 4"
gen_sine "vbr_44100_stereo_noxing.mp3" 4.000 44100 2 vbr 0 \
    -metadata title="Trame 5" -metadata artist="Artiste 5"
gen_sine "vbr_48000_mono_xing.mp3" 6.000 48000 1 vbr 1 \
    -metadata title="Trame 6" -metadata artist="Artiste 6"
# Durée volontairement non multiple d'une trame MP3 (1152 échantillons à 44,1 kHz ≈ 26,122 ms).
gen_sine "cbr_44100_stereo_nonframe_5123ms.mp3" 5.123 44100 2 cbr 1 \
    -metadata title="Trame non alignée" -metadata artist="Artiste 7"

# --- B. Cascade de tags (plan §5.1) : encodage CBR 44,1 kHz mono constant, seuls les tags varient --
gen_sine "tags_complets.mp3" 4.000 44100 1 cbr 1 \
    -metadata title="Titre Complet" -metadata artist="Artiste Complet"
gen_sine "tags_partiels_titre.mp3" 4.000 44100 1 cbr 1 \
    -map_metadata -1 -metadata title="Titre Seul"
gen_sine "tags_partiels_artiste.mp3" 4.000 44100 1 cbr 1 \
    -map_metadata -1 -metadata artist="Artiste Seul"
gen_sine "tags_absents.mp3" 4.000 44100 1 cbr 1 \
    -map_metadata -1

# --- C. Nom de fichier « Artiste - Titre » (aucun tag : la cascade retombe sur le nom) --------
gen_sine "Artiste Test - Titre Test.mp3" 4.000 44100 1 cbr 1 \
    -map_metadata -1

echo "---"

# --- D. MP3 tronqué : on génère un fichier valide puis on coupe les octets en cours de route ---
TRUNC_SRC="$OUT_DIR/.tronque_source.mp3"
"${FFMPEG[@]}" \
    -f lavfi -i "sine=frequency=440:sample_rate=44100:duration=8" \
    -ac 1 -ar 44100 -c:a libmp3lame -b:a 48k -write_xing 1 \
    -metadata title="Sera tronqué" -metadata artist="Artiste Tronqué" \
    "$TRUNC_SRC"
FULL_SIZE=$(stat -c%s "$TRUNC_SRC")
# Coupe à 40 % des octets : en-tête et quelques centaines de trames restent valides, la fin est
# perdue (cas « fichier tronqué », plan §7.1).
CUT_SIZE=$((FULL_SIZE * 40 / 100))
head -c "$CUT_SIZE" "$TRUNC_SRC" >"$OUT_DIR/tronque.mp3"
rm -f "$TRUNC_SRC"
echo "généré : tronque.mp3 (coupé à $CUT_SIZE/$FULL_SIZE octets, $(du -h "$OUT_DIR/tronque.mp3" | cut -f1))"

# --- E. Faux MP3 : du texte brut avec l'extension .mp3 (plan §7.1) -----------------------------
printf 'Ceci est un fichier texte, pas un flux audio MP3.\n' >"$OUT_DIR/faux.mp3"
echo "généré : faux.mp3 (texte)"

# --- durations.json ---------------------------------------------------------------------------
{
    echo "{"
    first_entry=1
    for entry in "${JSON_ENTRIES[@]}"; do
        if [[ $first_entry -eq 0 ]]; then
            echo ","
        fi
        first_entry=0
        printf '%s' "$entry"
    done
    echo
    echo "}"
} >"$OUT_DIR/durations.json"

echo "---"
echo "durations.json écrit avec ${#JSON_ENTRIES[@]} entrées."
echo "tronque.mp3 et faux.mp3 n'ont volontairement aucune entrée (durée non définie par construction)."
