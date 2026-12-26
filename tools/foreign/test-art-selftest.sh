#!/bin/sh
# Test of the ART self-test verdict (tools/foreign/art-selftest.sh, OFFEN-PLAN 2.18) and of its use
# in make-android-runtime.sh: only a self-test that ran, printed `ultar-art-ok 42` and used the
# component's start image lets the component be packed; a red or missing test stops the script
# before the image, the component and any signature. And of the start program that script writes
# (ultar-apk-run): what it hands to the Android layer. Runs in the CI (job gate).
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
printf 'ultar-art-ok 42\nultar-art-image component\n' >"$T/green.log"
printf 'ultar-art-ok 42\n' >"$T/silent.log"
printf 'ultar-art-ok 42\nultar-art-image none\n' >"$T/own.log"
printf 'dalvikvm: Segmentation fault\n' >"$T/red.log"
printf 'ultar-art-ok 41\nultar-art-image component\n' >"$T/wrong.log"
printf 'warning: x\nultar-art-ok 42 trailing\nultar-art-image component\n' >"$T/near.log"
check 0 "green test passes" "$T/green.log" "$T/hello.dex"
check 1 "red test (ART crashed) stops" "$T/red.log" "$T/hello.dex"
check 1 "wrong answer stops" "$T/wrong.log" "$T/hello.dex"
check 1 "a line that only looks alike stops" "$T/near.log" "$T/hello.dex"
check 1 "a start image made by ART itself stops" "$T/own.log" "$T/hello.dex"
check 1 "a test that says nothing about it stops" "$T/silent.log" "$T/hello.dex"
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
# the start program, with a stand-in for the Android layer that says what it was given
mkdir -p "$T/apps/org.x" "$T/bin" "$T/home"
printf 'x' >"$T/apps/org.x/base.apk"
printf '#!/bin/sh\necho "$*"\n' >"$T/bin/atl"
printf '#!/bin/sh\necho 7.0-ultar-kern\n' >"$T/bin/uname"
sed -n "/ultar-apk-run\" <<'RUN'\$/,/^RUN\$/p" "$M" | sed -e '1d;$d' -e "s|/usr/bin/android-translation-layer|$T/bin/atl|" \
  -e "s|/opt/ultar-android/apps|$T/apps|" >"$T/run"
chmod 755 "$T/bin/atl" "$T/bin/uname"
given() { # given <what> <LANG> <PATH> WANTED
  got=$(env -i HOME="$T/home" LANG="$2" PATH="$3" sh "$T/run" org.x org/x/Main 2>/dev/null) || got="status $?"
  if [ "$got" = "$4" ]; then echo "  ok   start program: $1"; else echo "  FAIL start program: $1: $got"; FAILS=$((FAILS + 1)); fi
}
app="$T/apps/org.x/base.apk -l org/x/Main" none="-X -Xcompiler:/usr/bin/false"
given "nothing is compiled, the language of the device" de_DE.UTF-8 /usr/bin:/bin "$none -X -Duser.locale=de-DE $app"
given "a language without a country" fa /usr/bin:/bin "$none -X -Duser.locale=fa $app"
given "no language set" C.UTF-8 /usr/bin:/bin "$none $app"
given "a language that is none" 'de_DE x' /usr/bin:/bin "$none $app"
given "on the Ultar kernel the heap fits the room" ar_SY.UTF-8 "$T/bin:/usr/bin:/bin" "$none -X -Duser.locale=ar-SY -X -Xmx64m $app"
# ART ends without its folder in the app's cache, which the launcher names and nobody has made yet (OFFEN-PLAN 2.23)
printf '#!/bin/sh\nls -d "$XDG_CACHE_HOME"/art/*\n' >"$T/bin/atl"
got=$(env -i HOME="$T/home" XDG_CACHE_HOME="$T/home/new/.cache" PATH=/usr/bin:/bin sh "$T/run" org.x org/x/Main 2>&1) || got="status $?: $got"
case "$got" in
  "$T/home/new/.cache/art/x86_64" | "$T/home/new/.cache/art/arm64") echo "  ok   start program: ART's folder in an empty cache" ;;
  *) echo "  FAIL start program: ART's folder in an empty cache: $got"; FAILS=$((FAILS + 1)) ;;
esac
[ "$FAILS" = 0 ] && echo "ART-SELBSTTEST: ALLES OK" || { echo "ART-SELBSTTEST: $FAILS FEHLER"; exit 1; }
