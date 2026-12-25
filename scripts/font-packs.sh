#!/bin/sh
# The font packs of the system image: scripts/font-packs.sh <folder> writes <folder>/<Script>/ (ISO 15924) with the
# font files and their licence, as the toolkit reads them from /usr/share/ultar/fonts
# (platform/ultar-ui/src/text/font_packs.rs, docs/archiv/integration/sprachpakete.md "Schriftpakete"). The packs of
# assets/fonts/packs as they are, and the browser's faces for Han, Kana and Hangul (assets/fonts/web), which the
# interface uses for names and texts in those scripts too. And the emoji in colour (`Zsye`): Noto Color Emoji as published
# (OFL 1.1), from a fixed release checked by SHA-256, not in git (5 MB); kept in FONT_LAGER (default: out/lager), a second run
# needs no network. EMOJI=0 leaves it out: emoji then show as signs, where the pack `Zsym` has them.
set -eu
[ $# = 1 ] || { echo "usage: scripts/font-packs.sh <folder>"; exit 2; }
SRC=$(cd "$(dirname "$0")/.." && pwd)/assets/fonts
mkdir -p "$1"
cp -r "$SRC"/packs/* "$1/"
mkdir -p "$1/Hans" "$1/Kore"
cp "$SRC/web/DroidSansFallbackFull.ttf" "$SRC/web/LICENSE-Apache-2.0.txt" "$1/Hans/"
cp "$SRC/web/NanumGothic.ttf" "$SRC/web/LICENSE-Nanum.txt" "$1/Kore/"

[ "${EMOJI:-1}" != 0 ] || exit 0
LAGER=${FONT_LAGER:-$SRC/../../out/lager}
RELEASE=https://raw.githubusercontent.com/googlefonts/noto-emoji/v2.051/fonts
part() { # <name in the release> <SHA-256> <name in the pack>
  kept=$LAGER/noto-emoji-v2.051-$1
  if ! echo "$2  $kept" | sha256sum -c --status 2>/dev/null; then
    mkdir -p "$LAGER"
    curl -sSfL --retry 3 -o "$kept.$$" "$RELEASE/$1" || { echo "font-packs: $RELEASE/$1 cannot be fetched (EMOJI=0 leaves it out)" >&2; exit 1; }
    echo "$2  $kept.$$" | sha256sum -c --status || { echo "font-packs: $1: wrong SHA-256" >&2; exit 1; }
    mv "$kept.$$" "$kept"
  fi
  cp "$kept" "$OUT/$3"
}
OUT=$1/Zsye; mkdir -p "$OUT"
part Noto-COLRv1.ttf 0ae57fe58645638523ba35f388d93739d292539a9acb84df5700c81b1e1a28d2 NotoColorEmoji.ttf
part LICENSE 6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2 OFL.txt
