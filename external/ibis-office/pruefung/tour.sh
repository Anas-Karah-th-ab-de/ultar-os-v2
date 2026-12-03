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
export ULTAR_OFFICE_TOUR=';files://documents/a.docx;files://documents/b.xlsx|135,200,265,355,455,530,605,680,750,830;files://documents/c.pptx|135,200,265,340,430,515,610,700,775,845,920'
cargo test -q --locked -p ultar-compositor --test office_tour 2>&1 | grep -E "test result|panicked|assert"
echo "TOUR: $(ls "$W/shots-tour" | wc -l) pictures in $W/shots-tour"
