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
# Prints "ok" and ends 0 only when DEX exists and ART printed exactly the line `ultar-art-ok 42`;
# otherwise it prints why and ends 1.
set -eu
LOG=${1:?log}
DEX=${2:?dex}
if [ ! -s "$DEX" ]; then
  echo "not built (see $LOG)"
  exit 1
fi
if [ -f "$LOG" ] && grep -q '^ultar-art-ok 42$' "$LOG"; then
  echo ok
  exit 0
fi
echo "FAILED (see $LOG)"
exit 1
