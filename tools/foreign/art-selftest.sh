#!/bin/sh
# Verdict of the ART self-test of tools/foreign/make-android-runtime.sh (OFFEN-PLAN 2.18, the
# owner's decision of 21.12.2026: a red self-test of the Android runtime stops the packing of the
# component „Android-Apps“). A test that did not run is no pass.
#
#   tools/foreign/art-selftest.sh LOG DEX
#
#   LOG  the self-test's log (javac/dx output, then ART's output)
#   DEX  the test program the build tree made (missing: the test could not even be built)
#
# Prints "ok" and ends 0 only when DEX exists and ART printed exactly the lines `ultar-art-ok 42` and
# `ultar-art-image component` (it ran with the code the component brings; an app would otherwise
# compile for 24 to 27 s at every start, OFFEN-PLAN 2.23); otherwise it prints why and ends 1.
set -eu
LOG=${1:?log}
DEX=${2:?dex}
if [ ! -s "$DEX" ]; then
  echo "not built (see $LOG)"
  exit 1
fi
if [ ! -f "$LOG" ] || ! grep -q '^ultar-art-ok 42$' "$LOG"; then
  echo "FAILED (see $LOG)"
  exit 1
fi
if ! grep -q '^ultar-art-image component$' "$LOG"; then
  echo "FAILED: ART does not use the component's start image (see $LOG)"
  exit 1
fi
echo ok
