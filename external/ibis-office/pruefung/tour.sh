#!/usr/bin/env bash
# Pictures of every window and menu of the packaged Ultar Office, for looking at the layout
# (platform/ultar-compositor/tests/office_tour.rs): bash external/ibis-office/pruefung/tour.sh <work dir>
# after nachweis.sh (it uses <work dir>/app and the test files of the source tree). Result: <work dir>/shots-tour.
set -eu
W=$(realpath "${1:?work directory}")
cd "$(dirname "$0")/../../.."
[ -n "${RUST_TOOLCHAIN:-}" ] && export PATH="$(dirname "$(rustup which --toolchain "$RUST_TOOLCHAIN" cargo)"):$PATH"
export CARGO_TARGET_DIR="$W/target-apps"
mkdir -p "$W/areas/documents"
cp "$(find "$W/src/test/fixtures" -name '*.docx' | sort | head -1)" "$W/areas/documents/a.docx"
cp "$(find "$W/src/test" -name '*.xlsx' | sort | head -1)" "$W/areas/documents/b.xlsx"
cp "$(find "$W/src/test" -name '*.pptx' | sort | head -1)" "$W/areas/documents/c.pptx"
rm -rf "$W/shots-tour"
export ULTAR_OFFICE_APP="$W/app" ULTAR_OFFICE_DATA="$W/data" ULTAR_AREAS="$W/areas" ULTAR_OFFICE_SHOTS="$W/shots-tour"
export ULTAR_OFFICE_BIN="$W/app/ultar-office-suite"
export ULTAR_OFFICE_TOUR=';files://documents/a.docx;files://documents/b.xlsx|1147,1083,1017,917,818,752,675,605,537,457;files://documents/c.pptx|1147,1083,1017,940,850,765,665,572,497,430,353'
cargo test -q --locked -p ultar-compositor --test office_tour 2>&1 | grep -E "test result|panicked|assert"
echo "TOUR: $(ls "$W/shots-tour" | wc -l) pictures in $W/shots-tour"
# The same windows with German words (laid out from the left): the start window and a text document with its menus.
rm -rf "$W/shots-tour-de"
ULTAR_OFFICE_TOUR_LANG=de ULTAR_LANG=de ULTAR_OFFICE_SHOTS="$W/shots-tour-de" \
  ULTAR_OFFICE_TOUR=';files://documents/a.docx|135,210,290,370,450,530,620,720,800,880,950' \
  cargo test -q --locked -p ultar-compositor --test office_tour 2>&1 | grep -E "test result|panicked|assert"
echo "TOUR: $(ls "$W/shots-tour-de" | wc -l) German pictures in $W/shots-tour-de"
