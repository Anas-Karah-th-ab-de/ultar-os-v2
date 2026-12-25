#!/bin/sh
# The font packs of the system image: scripts/font-packs.sh <folder> writes <folder>/<Script>/ (ISO 15924) with the
# font files and their licence, as the toolkit reads them from /usr/share/ultar/fonts
# (platform/ultar-ui/src/text/font_packs.rs, docs/archiv/integration/sprachpakete.md "Schriftpakete"). The packs of
# assets/fonts/packs as they are, and the browser's faces for Han, Kana and Hangul (assets/fonts/web), which the
# interface uses for names and texts in those scripts too.
set -eu
[ $# = 1 ] || { echo "usage: scripts/font-packs.sh <folder>"; exit 2; }
SRC=$(cd "$(dirname "$0")/.." && pwd)/assets/fonts
mkdir -p "$1"
cp -r "$SRC"/packs/* "$1/"
mkdir -p "$1/Hans" "$1/Kore"
cp "$SRC/web/DroidSansFallbackFull.ttf" "$SRC/web/LICENSE-Apache-2.0.txt" "$1/Hans/"
cp "$SRC/web/NanumGothic.ttf" "$SRC/web/LICENSE-Nanum.txt" "$1/Kore/"
