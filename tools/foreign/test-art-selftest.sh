#!/bin/sh
# Test of the ART self-test verdict (tools/foreign/art-selftest.sh, OFFEN-PLAN 2.18) and of its use
# in make-android-runtime.sh: only a self-test that ran and printed `ultar-art-ok 42` lets the
# component be packed; a red or missing test stops the script before the image, the component and
# any signature. Runs in the CI (job gate).
#   sh tools/foreign/test-art-selftest.sh
set -eu
cd "$(dirname "$0")/../.."
V=tools/foreign/art-selftest.sh
M=tools/foreign/make-android-runtime.sh
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
FAILS=0
check() { # check <0|1> <what> LOG DEX
  want=$1; what=$2; shift 2
  if sh "$V" "$@" >"$T/out" 2>&1; then got=0; else got=1; fi
  if [ "$got" = "$want" ]; then echo "  ok   $what ($(cat "$T/out"))"; else echo "  FAIL $what (status $got, wanted $want)"; FAILS=$((FAILS + 1)); fi
}
printf 'x' >"$T/hello.dex"
printf 'ultar-art-ok 42\n' >"$T/green.log"
printf 'dalvikvm: Segmentation fault\n' >"$T/red.log"
printf 'ultar-art-ok 41\n' >"$T/wrong.log"
printf 'warning: x\nultar-art-ok 42 trailing\n' >"$T/near.log"
check 0 "green test passes" "$T/green.log" "$T/hello.dex"
check 1 "red test (ART crashed) stops" "$T/red.log" "$T/hello.dex"
check 1 "wrong answer stops" "$T/wrong.log" "$T/hello.dex"
check 1 "a line that only looks alike stops" "$T/near.log" "$T/hello.dex"
check 1 "test not built stops (even with an old green log)" "$T/green.log" "$T/missing.dex"
check 1 "no log stops" "$T/none.log" "$T/hello.dex"
# the build script uses the verdict and stops before it packs: the call comes before the image,
# the component and the signing, and its failure ends the script
line_of() { grep -n "$1" "$M" | head -1 | cut -d: -f1; }
v=$(line_of 'selftest=$(sh .*art-selftest.sh')
for later in 'mke2fs ' 'STEM=$(sh ' 'ULTAR_PKG_KEY:-}" \]; then'; do
  l=$(line_of "$later")
  if [ -n "$v" ] && [ -n "$l" ] && [ "$v" -lt "$l" ]; then echo "  ok   verdict before $later"; else echo "  FAIL verdict not before $later"; FAILS=$((FAILS + 1)); fi
done
if grep -A1 'selftest=$(sh .*art-selftest.sh' "$M" | grep -q '|| fail'; then echo "  ok   a red verdict ends the build"; else echo "  FAIL make-android-runtime.sh does not stop on a red self-test"; FAILS=$((FAILS + 1)); fi
[ "$FAILS" = 0 ] && echo "ART-SELBSTTEST: ALLES OK" || { echo "ART-SELBSTTEST: $FAILS FEHLER"; exit 1; }
