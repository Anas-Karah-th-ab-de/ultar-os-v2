#!/usr/bin/env bash
# A program from another system the way a person gets it, on the Ultar kernel (QEMU): foreignapp brings up
# the bus with the shipped policy, the launcher, the system dialog (authorized), the compositor on the screen
# and ultar-foreign; Files installs mousepad.deb through foreign.install, the launcher starts the app as from
# the app grid (app.foreign: own user, the Linux area read-only, behind ultar-wayland, its own title bar),
# a screenshot is taken, the stop ends the cell and removal leaves nothing behind. Before it, componenttest
# installs a small signed component „Linux-Programme“ as the service does (unpacking cell, owners, swap).
# AREA=<out dir of make-linux-runtime.sh with TEST_PACKAGE=mousepad> (default out/foreign-linux), or AREA_TAR=<dir>
# with the same as linux.tar and mousepad.deb (vorbau.sh fremdbereich); IMG=<esp image>; SHOT=<png> (default
# out/foreign-app-kern.png); APP_BIN=<dir> with the static binaries (else built).
# Last line: "FOREIGN-APP-KERN: ALLES OK" (and the screenshot to look at) or "FAIL  FOREIGN-APP-KERN".
# HAND=1: the app is used at the screen as a person uses it (foreign-fenster.py: typed into, a menu, made larger,
# closed by its own button), FILE=<.deb | .msi | .exe> (default mousepad.deb of the area; Windows programs need an
# area with the component "windows"), SHOT is then the beginning of the pictures' names. Last line then:
# "ok    FOREIGN-FENSTER: ALLES OK (…)" or "FAIL  FOREIGN-FENSTER".
# X11=1 (with HAND=1): the app is an editor that knows only X11 (OFFEN-PLAN 3.21; nedit of an area built with
# TEST_EXTRA="nedit"), started by a package of its own.
# QT=1 (with HAND=1): the same with an editor that draws with Qt 6 (OFFEN-PLAN 2.20; featherpad, TEST_EXTRA="featherpad").
# WINDOWS=1 (with HAND=1; an area with the component "windows"): a Windows program as a plain .exe – Wine's own editor out of
# the area, so that nothing is loaded (OFFEN-PLAN 2.19).
# ATTACK=1: the app is the attacking program of the launcher's test in a package of its own (OFFEN-PLAN 7.22 a;
# tools/angriffstest compares its lines "FREMD: ATTACK …" with those of a native app and of Ubuntu). Last line then:
# "ok    FOREIGN-ANGRIFF: ALLES OK (…)" or "FAIL  FOREIGN-ANGRIFF".
# OVERLAY=<dir>: files laid over the copy of the area (android-kern.sh STELLVERTRETER=1).
# The area's files belong to root (make-linux-runtime.sh builds it with mmdebstrap as root): building it and
# copying it onto the data disk with its owners (foreign-platte.sh) runs through `sudo -n` when this script is not
# root (CI runner).
set -euo pipefail
cd "$(dirname "$0")/../.."
AS_ROOT=()
[ "$(id -u)" = 0 ] || AS_ROOT=(sudo -n)
AREA="${AREA:-out/foreign-linux}"
FILE="${FILE:-${AREA_TAR:-$AREA}/mousepad.deb}"
[ -n "${AREA_TAR:-}" ] || { [ -f "$AREA/linux/etc/ultar-runtime" ] && { [ -f "$FILE" ] || [ "${ATTACK:-0}${X11:-0}${QT:-0}${WINDOWS:-0}" != 0000 ]; }; } \
  || "${AS_ROOT[@]}" env TEST_PACKAGE=mousepad tools/foreign/make-linux-runtime.sh "$AREA"
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if [ -z "${APP_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --target x86_64-unknown-linux-gnu \
    -p ultar-compositor --bin ultar-compositor -p ultar-wayland --bin ultar-wayland \
    -p ultar-foreign --bin ultar-foreign --example componenttest \
    -p ultar-launcher --bin ultar-launcher --bin ultar-launcher-testapp --example foreignapp
  APP_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
WORK=$(mktemp -d); trap '"${AS_ROOT[@]}" rm -rf "$WORK"' EXIT
truncate -s 512M "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mkdir -p "$WORK/content"; mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"
# LANG_APP: every language beside Arabic and English is a pack, as in the system's image
case "${LANG_APP:-en}" in ar | en) ;; *) sh scripts/locale-packs.sh "$WORK/content/usr/share/ultar/locales" >/dev/null ;; esac
mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
PROGRAMS="ultar-compositor ultar-wayland ultar-foreign ultar-launcher examples/foreignapp examples/componenttest"
# a small package of its own: packed <name> <what its entry starts> [program to put at /usr/bin/<name>]
packed() {
  local P="$WORK/paket"
  mkdir -p "$P/DEBIAN" "$P/usr/bin" "$P/usr/share/applications"
  if [ -n "${3:-}" ]; then install -m 755 "$3" "$P/usr/bin/$1"; strip "$P/usr/bin/$1" 2>/dev/null || true; fi
  printf 'Package: %s\nVersion: 1\nArchitecture: amd64\nMaintainer: Test <test@example.org>\nDescription: test\n' "$1" \
    >"$P/DEBIAN/control"
  printf '[Desktop Entry]\nType=Application\nName=%s\nExec=%s\n' "$1" "$2" >"$P/usr/share/applications/$1.desktop"
  FILE="$WORK/$1.deb"; dpkg-deb --root-owner-group --build "$P" "$FILE" >/dev/null; rm -rf "$P"
}
if [ "${X11:-0}" = 1 ]; then
  [ -n "${AREA_TAR:-}" ] || [ -x "$AREA/linux/usr/bin/nedit" ] || { echo "FAIL  the area has no nedit (TEST_EXTRA)"; exit 1; }
  # before it starts it says what programs of Linux find in /dev beside the nodes (foreign-fenster.py reads it)
  cat >"$WORK/x11editor.sh" <<'EOS'
#!/bin/sh
said="$(echo eins | cat /dev/stdin) $(echo zwei | tail -n 1) $(sh -c 'echo drei >/dev/stdout')"
echo x >/dev/shm/probe && [ -s /tmp/probe ] && said="$said vier"
echo "DEV $said"
exec /usr/bin/nedit "$@"
EOS
  packed x11editor /usr/bin/x11editor "$WORK/x11editor.sh"
fi
if [ "${QT:-0}" = 1 ]; then
  [ -n "${AREA_TAR:-}" ] || [ -x "$AREA/linux/usr/bin/featherpad" ] || { echo "FAIL  the area has no featherpad (TEST_EXTRA)"; exit 1; }
  packed qteditor /usr/bin/featherpad
fi
if [ "${WINDOWS:-0}" = 1 ]; then
  exe=usr/lib/x86_64-linux-gnu/wine/x86_64-windows/notepad.exe FILE="$WORK/notepad.exe"
  if [ -n "${AREA_TAR:-}" ]; then tar -xOf "$AREA_TAR/linux.tar" "linux/$exe" >"$FILE"; else cp "$AREA/linux/$exe" "$FILE"; fi \
    || { echo "FAIL  the area has no Wine (COMPONENTS=windows)"; exit 1; }
fi
if [ "${ATTACK:-0}" = 1 ]; then
  # the attacking program as a package like any other: what it is to do and what it says lie in its own home
  PROGRAMS="$PROGRAMS ultar-launcher-testapp"
  packed ultar-angriff "/usr/bin/ultar-angriff attack --args /data/attack.args --report /data/attack.txt" \
    "$APP_BIN/ultar-launcher-testapp"
fi
for b in $PROGRAMS; do
  cp "$APP_BIN/$b" "$WORK/$(basename "$b")"; strip "$WORK/$(basename "$b")" 2>/dev/null || true
  mcopy -o -i "$WORK/esp.img" "$WORK/$(basename "$b")" ::/bin/
done
# the data disk: the area as built (mousepad not installed; the service installs it) and the package
name=$(basename "$FILE")
OVERLAY="${OVERLAY:-}" bash tools/kern-test/foreign-platte.sh "$WORK/disk.img" foreign "$AREA" "$FILE"
LOG="${LOG:-$WORK/foreign-app-kern.log}"
if [ "${HAND:-0}" = 1 ]; then
  SHOT="${SHOT:-out/foreign-fenster/${name%%[-.]*}}"; mkdir -p "$(dirname "$SHOT")"
  # (Wine needs 0x7c000000-0x80000000, where QEMU's firmware lies from 2.75 GiB on: it has them there in a view of its own,
  # OFFEN-PLAN 2.22; with MEM=2700 the window is open to all, as in foreign-e2e.sh)
  timeout "${LIMIT:-5400}" python3 tools/kern-test/foreign-fenster.py "$WORK/esp.img" "$WORK/disk.img" "$SHOT" \
    "/data/$name" > "$LOG" 2>&1 || true
  grep -aE "^FENSTER " "$LOG" || true
  if grep -aqiE "kernel panic|PANIK" "$SHOT.log"; then echo "FAIL  FOREIGN-FENSTER (kernel panic)"; exit 1; fi
  if grep -aq "^FOREIGN-FENSTER: ALLES OK" "$LOG"; then echo "ok    $(grep -a '^FOREIGN-FENSTER: ALLES OK' "$LOG")"; exit 0; fi
  echo "FAIL  FOREIGN-FENSTER"; tail -20 "$LOG"; tr -d '\r' <"$SHOT.log" | grep -avE "^\s*$" | tail -30; exit 1
fi
if [ "${ATTACK:-0}" = 1 ]; then
  SMP="${SMP:-2}" MEM="${MEM:-3072}" WAIT="${WAIT:-2400}" timeout 3000 python3 tools/kern-test/foreign-app-qemu.py \
    "$WORK/esp.img" "$WORK/disk.img" "$WORK/none.png" "/bin/foreignapp --bin /bin --file /data/$name --groups --attack" \
    > "$LOG" 2>&1 || true
  grep -aE "^FREMD" "$LOG" | tr -d '\r' || true
  if grep -aiqE "kernel panic|PANIK" "$LOG"; then echo "FAIL  FOREIGN-ANGRIFF (kernel panic)"; exit 1; fi
  if grep -aq "^FOREIGN-ANGRIFF: ALLES OK" "$LOG" && grep -aq "FOREIGN-APP-KERN: ALLES OK" "$LOG"; then
    echo "ok    $(grep -a '^FOREIGN-ANGRIFF: ALLES OK' "$LOG" | tr -d '\r')"; exit 0
  fi
  echo "FAIL  FOREIGN-ANGRIFF"; tr -d '\r' <"$LOG" | grep -avE "^\s*$" | tail -40; exit 1
fi
SHOT="${SHOT:-out/foreign-app-kern.png}"
mkdir -p "$(dirname "$SHOT")"
timeout 5400 python3 tools/kern-test/foreign-app-qemu.py "$WORK/esp.img" "$WORK/disk.img" "$SHOT" \
  "/bin/foreignapp --bin /bin --deb /data/mousepad.deb --groups --draw ${DRAW:-60} --component /bin/componenttest" > "$LOG" 2>&1 || true
grep -aE "^(FOREIGN-APP|COMPONENT)" "$LOG" | tr -d '\r' || true
if grep -aiqE "kernel panic|PANIK" "$LOG"; then echo "FAIL  kernel panic"; grep -aiE -A5 "kernel panic|PANIK" "$LOG" | head -20; exit 1; fi
if grep -aq "FOREIGN-APP-KERN: ALLES OK" "$LOG" && grep -aq "FOREIGN-APP-SHOT:" "$LOG" && grep -aq "COMPONENT: ALLES OK" "$LOG"; then
  echo "ok    FOREIGN-APP-KERN: ALLES OK ($(grep -aoE 'FOREIGN-APP-SHOT:.*' "$LOG" | tr -d '\r'))"
else
  echo "FAIL  FOREIGN-APP-KERN"; tr -d '\r' <"$LOG" | grep -avE "^\s*$" | tail -40; exit 1
fi
