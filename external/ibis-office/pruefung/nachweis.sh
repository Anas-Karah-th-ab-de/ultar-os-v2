#!/usr/bin/env bash
# Proof on a builder that the store package of Ultar Office works by itself:
#   bash external/ibis-office/pruefung/nachweis.sh <work dir>
# <work dir> holds: src/target/release/ibisOffice (build.sh), pkg/{grafik,buero}-laufzeit (ultar-paketbau) and
# pkg/lizenzen (the licence texts of the runtime's parts).
# It builds the store staging (tools/release/build-apps.sh), unpacks the package and runs, with nothing but the
# package's own loader and libraries: the window tests at a compositor (through the starter), the file window,
# the helper's door, the check that IMAGE() fetches nothing, then tools/release/check-staging.sh.
# Every step prints "NACHWEIS <step>: OK|FEHLER"; the last line is "NACHWEIS-ENDE <failures>".
set -u
W=$(realpath "${1:?work directory}")
cd "$(dirname "$0")/../../.."
[ -n "${RUST_TOOLCHAIN:-}" ] && export PATH="$(dirname "$(rustup which --toolchain "$RUST_TOOLCHAIN" cargo)"):$PATH"
export ULTAR_OFFICE_RUNTIME="$W/pkg/buero-laufzeit $W/pkg/grafik-laufzeit"
export ULTAR_OFFICE_BIN="$W/src/target/release/ibisOffice"
export CARGO_TARGET_DIR="$W/target-apps"
fails=0
step() { local name="$1"; shift; if "$@"; then echo "NACHWEIS $name: OK"; else echo "NACHWEIS $name: FEHLER"; fails=$((fails + 1)); fi; }

step staging bash tools/release/build-apps.sh "$W/staging"
stem=$(awk -F'\t' '$1=="office-suite"{print $4}' "$W/staging/apps.tsv" 2>/dev/null)
[ -n "$stem" ] || { echo "NACHWEIS paket: FEHLER (office-suite is not in the staging)"; echo "NACHWEIS-ENDE 1"; exit 1; }
rm -rf "$W/app" "$W/data" "$W/areas" "$W/shots-paket"; mkdir -p "$W/app" "$W/data" "$W/areas/documents"
tar -xzf "$W/staging/$stem.payload.tar.gz" -C "$W/app"
echo "package: $(stat -c %s "$W/staging/$stem.payload.tar.gz") bytes packed, $(du -sm "$W/app" | cut -f1) MB unpacked, $(ls "$W/app/assets/runtime/lib" | wc -l) libraries"
lib="$W/app/assets/runtime/lib"; loader="$lib/ld-linux-x86-64.so.2"

# Every library the program and the driver load comes from the package.
closed() {
  local out; out=$("$loader" --library-path "$lib" --list "$1" 2>&1) || { echo "$out"; return 1; }
  echo "$out" | grep "=>" | grep -v "=> $lib/" && return 1
  echo "$out" | grep -q "not found" && return 1
  return 0
}
step abgeschlossen-programm closed "$W/app/assets/libexec/ibisOffice"
step abgeschlossen-treiber closed "$lib/libvulkan_lvp.so"
step version sh -c "'$loader' --library-path '$lib' '$W/app/assets/libexec/ibisOffice' --mcp --call app_get_version --args '{}' | grep -q 0.8.10"

doc=$(find "$W/src/test/fixtures" -name '*.docx' | sort | head -1)
cp "$doc" "$W/areas/documents/a.docx"
export ULTAR_OFFICE_APP="$W/app" ULTAR_OFFICE_DATA="$W/data" ULTAR_AREAS="$W/areas" ULTAR_OFFICE_SHOTS="$W/shots-paket"
t() { cargo test -q --locked "$@" -- --nocapture ${TEST_ARGS:-} 2>&1 | tee "$W/last-test.log" | grep -E "real_office:|test result|panicked|assertion"; grep -q "test result: ok" "$W/last-test.log" && ! grep -q "FAILED\|nothing was checked" "$W/last-test.log"; }
# The window through the starter (the program of the package, as the launcher starts it), drawn by the package's driver.
fenster() { ULTAR_OFFICE_BIN="$W/app/ultar-office-suite" ULTAR_OFFICE_DOC=files://documents/a.docx t -p ultar-compositor --test office_suite; }
dateifenster() { ULTAR_OFFICE_PICK_BIN="$W/app/ultar-office-pick" t -p ultar-compositor --test office_pick; }
# The test is ignored in a plain run (no program there); here it is run on purpose and must really pass.
helfer() { TEST_ARGS=--include-ignored ULTAR_OFFICE_BIN="$W/app/assets/libexec/ibisOffice" ULTAR_OFFICE_RUNTIME_LIB="$lib" ULTAR_OFFICE_DOC="$doc" t -p ultar-office-suite --test real_office && grep -q "test result: ok. 1 passed" "$W/last-test.log"; }
step fenster fenster
# The same on a machine without any font of its own (as a device may be): the package's fonts are enough.
ohne_schriften() {
  command -v unshare >/dev/null || { echo "no unshare: not checked"; return 1; }
  ULTAR_OFFICE_SHOTS="$W/shots-ohne-schriften" unshare -m bash -c "for d in /usr/share/fonts /usr/local/share/fonts; do [ -d \$d ] && mount -t tmpfs none \$d; done; $(declare -f t fenster); W='$W'; fenster"
}
step fenster-ohne-systemschriften ohne_schriften
step dateifenster dateifenster
step helfer helfer
step bild-gesperrt python3 external/ibis-office/pruefung/image-gesperrt.py "$W"
step zellenstart bash tools/release/check-staging.sh "$W/staging"
echo "NACHWEIS-ENDE $fails"
