#!/usr/bin/env bash
# An Android app on the Ultar kernel in QEMU, everything in one command (OFFEN-PLAN 3.1, docs/archiv/integration/ultar-foreign.md
# "Android apps on the Ultar kernel"):
#   tools/kern-test/android-kern.sh [OUT]       (OUT: default out/foreign-android)
# Builds what is missing: the Linux area with Wine (tools/foreign/make-linux-runtime.sh), the Android runtime from its
# pinned sources (tools/foreign/make-android-runtime.sh; gitlab.com, github.com, about an hour, 25 GB), the test app
# (tools/foreign/android-testapp.sh, or APK=<file>), the kernel. Then, one after the other:
#   1. foreign-e2e.sh: ART runs a program of its own (hello.dex) in the cell on this kernel – "android-art ok";
#   2. foreign-app-kern.sh HAND=1: the APK is read, confirmed and installed by the service, started by the launcher, its
#      window appears with the app's name in its title, answers the pointer, is pulled larger and closed
#      (foreign-fenster.py), the app removed again; nothing is compiled at its start (OFFEN-PLAN 2.23). With ANDROID_SDK
#      then the same with an app of ours whose name stands in its resources, on a machine that speaks German.
# STELLVERTRETER=1: everything but Android itself, on a machine that does not reach the sources: a real APK (our own test
# app, tools/foreign/android-ultar/testapp; ANDROID_SDK) is read, confirmed, installed and started as above in the Linux
# area LINUX_AREA, but in place of the runtime a script asks the system for a permission as ATL does and starts the
# area's GTK 4 editor. Last line then: "ANDROID-KERN: ALLES OK (Stellvertreter statt ART)".
# NUR=art|app runs one of the two. Pictures: OUT/kern/app-*.png. Root's parts run through `sudo -n` when the caller is not
# root. Last line: "ANDROID-KERN: ALLES OK" or "FAIL  ANDROID-KERN (<step>)".
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT="${1:-out/foreign-android}"
AS_ROOT=()
[ "$(id -u)" = 0 ] || AS_ROOT=(sudo -n env "PATH=$PATH")
fail() { echo "FAIL  ANDROID-KERN ($*)"; exit 1; }
area() { sed -n "s/^$1=//p" "$OUT/linux/etc/ultar-runtime" 2>/dev/null; }

if [ "${STELLVERTRETER:-0}" = 1 ]; then
  LINUX="${LINUX_AREA:?a Linux area with gnome-text-editor (TEST_EXTRA)}"
  [ -x "$LINUX/usr/bin/gnome-text-editor" ] || fail "no gnome-text-editor in $LINUX"
  W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
  APK="$W/asktest.apk"
  sh tools/foreign/android-ultar/testapp/build.sh "${ANDROID_SDK:?an Android SDK}" "$APK" || fail "test app"
  mkdir -p "$W/area/etc" "$W/area/opt/ultar-android/bin" "$OUT/kern"
  { grep -v "^android=" "$LINUX/etc/ultar-runtime"; echo "android=0"; } >"$W/area/etc/ultar-runtime"
  cat >"$W/area/opt/ultar-android/bin/ultar-apk-run" <<'EOF'
#!/bin/sh
# In place of the Android runtime (tests only): a question to the system as ATL writes it, then a window.
[ -f "/opt/ultar-android/apps/$1/base.apk" ] || exit 3
echo "@ultar ask android.permission.CAMERA"
read -r answer
echo "$1 $2: $answer" >"$HOME/answer"
exec /usr/bin/gnome-text-editor
EOF
  chmod 0755 "$W/area/opt/ultar-android/bin/ultar-apk-run"
  if [ -z "${IMG:-}" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null || fail "kernel"; IMG=out/ultar-kern-esp.img; fi
  IMG="$IMG" AREA="$(dirname "$LINUX")" OVERLAY="$W/area" FILE="$APK" HAND=1 MEM="${MEM:-4096}" SHOT="$OUT/kern/stellvertreter" \
    LOG="$OUT/kern/stellvertreter.txt" bash tools/kern-test/foreign-app-kern.sh || fail "the app's window"
  echo "ANDROID-KERN: ALLES OK (Stellvertreter statt ART)"
  exit 0
fi
if [ -z "$(area android)" ]; then
  LINUX="${LINUX_AREA:-out/foreign-windows/linux}"
  if [ ! -f "$LINUX/etc/ultar-runtime" ]; then
    "${AS_ROOT[@]}" env COMPONENTS=windows sh tools/foreign/make-linux-runtime.sh "$(dirname "$LINUX")" || fail "Linux area"
  fi
  "${AS_ROOT[@]}" sh tools/foreign/make-android-runtime.sh "$LINUX" "$OUT" || fail "Android runtime"
fi
echo "ANDROID-KERN: area suite=$(area suite) android=$(area android)"
if [ -z "${APK:-}" ] && [ "${NUR:-app}" = app ]; then
  APK=$("${AS_ROOT[@]}" sh tools/foreign/android-testapp.sh "$OUT/src/atl_test_apks" | tail -1) || fail "test app"
fi
if [ -z "${IMG:-}" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null || fail "kernel"; IMG=out/ultar-kern-esp.img; fi
export IMG AREA="$OUT"
mkdir -p "$OUT/kern" 2>/dev/null || "${AS_ROOT[@]}" install -d -o "$(id -u)" "$OUT/kern"

if [ "${NUR:-art}" = art ]; then
  # DEB= : no package of the Linux part, only what needs the runtime
  DEB="" MEM="${MEM:-4096}" LOG="$OUT/kern/art.log" bash tools/kern-test/foreign-e2e.sh >"$OUT/kern/art.out" 2>&1 || true
  grep -aE "android-art" "$OUT/kern/art.out" "$OUT/kern/art.log" 2>/dev/null | tr -d '\r' | sort -u | tail -3 || true
  grep -aqE "android-art ok" "$OUT/kern/art.log" || { tail -30 "$OUT/kern/art.out"; fail "ART on this kernel"; }
fi
if [ "${NUR:-app}" = app ]; then
  FILE="$APK" HAND=1 MEM="${MEM:-6144}" LIMIT="${LIMIT:-7200}" SHOT="$OUT/kern/app" LOG="$OUT/kern/app.txt" \
    bash tools/kern-test/foreign-app-kern.sh || fail "the app's window"
  if [ -n "${ANDROID_SDK:-}" ]; then
    S="$OUT/kern/sprachprobe.apk"
    sh tools/foreign/android-ultar/testapp/build.sh "$ANDROID_SDK" "$S" "$PWD/tools/foreign/android-ultar/sprachprobe" || fail "app with names"
    FILE="$S" LANG_APP=de HAND=1 MEM="${MEM:-6144}" LIMIT="${LIMIT:-7200}" SHOT="$OUT/kern/name" LOG="$OUT/kern/name.txt" \
      bash tools/kern-test/foreign-app-kern.sh || fail "the name in the language of the machine"
  else
    echo "skip  the name in the language of the machine (no ANDROID_SDK)"
  fi
fi
echo "ANDROID-KERN: ALLES OK"
