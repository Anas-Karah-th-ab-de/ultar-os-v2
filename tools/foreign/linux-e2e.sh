#!/bin/sh
# End to end of the apps from other systems on Linux (root, real cells):
# system/core/ultar-launcher/tests/foreign_e2e.rs with the Linux area of
# tools/foreign/make-linux-runtime.sh (built here when OUT has none), then real programs of the area
# on the real bridge and compositor (platform/ultar-wayland/tests/programs.rs, x11.rs): GTK 4 and Qt 6
# choose files of the person, programs that know only X11 are used like any window. Pictures: OUT/shots.
#
#   tools/foreign/linux-e2e.sh [OUT]       (as root; never on the VPS)
#
# Final line on success: FOREIGN-LINUX-E2E: ALLES OK
set -eu
fail() { echo "linux-e2e: $*" >&2; exit 1; }
[ "$(id -u)" = 0 ] || fail "run as root (real cells)"
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
OUT=${1:-$REPO/out/foreign-linux}
# programs of every kind: GTK 4, Qt 6, and Motif, Xt and Xlib, which know only X11
EXTRA="gnome-text-editor featherpad nedit xterm xclip"
complete() {
  [ -f "$OUT/linux/etc/ultar-runtime" ] && [ -f "$OUT/mousepad.deb" ] || return 1
  for p in $EXTRA; do [ -x "$OUT/linux/usr/bin/$p" ] || return 1; done
}
complete || TEST_PACKAGE=mousepad TEST_EXTRA="$EXTRA" "$HERE/make-linux-runtime.sh" "$OUT"
OUT=$(cd "$OUT" && pwd)   # the test runs in the crate's directory
cd "$REPO"
cargo build -q -p ultar-foreign --bin ultar-foreign
BIN=${CARGO_TARGET_DIR:-$REPO/target}/debug/ultar-foreign
[ -x "$BIN" ] || fail "no $BIN"
LOG=$(mktemp)
ULTAR_FOREIGN_RUNTIME="$OUT/linux" ULTAR_FOREIGN_DEB="$OUT/mousepad.deb" ULTAR_FOREIGN_BIN="$BIN" \
  cargo test -q -p ultar-launcher --test foreign_e2e -- --nocapture --test-threads 1 >"$LOG" 2>&1 \
  || { tail -60 "$LOG"; fail "test failed"; }
grep '^FOREIGN' "$LOG" | grep -v '^FOREIGN-LINUX-E2E'
grep -q '^FOREIGN-LINUX-E2E: ALLES OK$' "$LOG" || { tail -40 "$LOG"; fail "the test did not run (skipped?)"; }
rm -rf "$OUT/shots"; mkdir -p "$OUT/shots"
ULTAR_LINUX_AREA="$OUT/linux" ULTAR_WAYLAND_SHOTS="$OUT/shots" \
  cargo test -q -p ultar-wayland --test programs --test x11 -- --nocapture --test-threads 1 >"$LOG" 2>&1 \
  || { tail -60 "$LOG"; fail "programs on the real bridge"; }
for line in LINUX-GTK4 LINUX-QT6 X11-WINDOW X11-CLIPBOARD; do
  grep "^$line: ALLES OK" "$LOG" || { tail -40 "$LOG"; fail "$line did not run"; }
done
rm -f "$LOG"
echo "FOREIGN-LINUX-E2E: ALLES OK"
