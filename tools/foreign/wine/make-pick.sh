#!/bin/sh
# Builds the file dialog of Windows programs (pick/comdlg32.c: the Files window instead of Wine's own
# dialog, OFFEN-PLAN 9.6d) for 64 and 32 bit and the renamed copy of Wine's own library beside it.
#
#   make-pick.sh <Wine's library directory> <out>
#
# Runs inside the Linux area while it is built (make-linux-runtime.sh; needs gcc-mingw-w64), or anywhere for
# a test build. Result: <out>/x86_64/{comdlg32,cdlgwine}.dll and <out>/i386/{comdlg32,cdlgwine}.dll; with
# PICKTEST set also picktest.exe beside them (never in an area that is shipped).
#
# comdlg32.dll exports exactly the names Wine's exports: what is not made here is forwarded to
# cdlgwine.dll. That is Wine's comdlg32.dll without the mark by which Wine knows its own
# libraries – with it Wine would look for a library of that name in its own directory and find none.
set -eu
WINE=$1 OUT=$2
SOURCE=$(cd "$(dirname "$0")" && pwd)/pick/comdlg32.c
OWN=" GetOpenFileNameA GetOpenFileNameW GetSaveFileNameA GetSaveFileNameW CommDlgExtendedError DllGetClassObject "
fail() { echo "make-pick: $*" >&2; exit 1; }

for arch in x86_64 i386; do
  case $arch in
    x86_64) tool=x86_64-w64-mingw32 entry=DllMain ;;
    i386) tool=i686-w64-mingw32 entry=_DllMain@12 ;;
  esac
  theirs="$WINE/$arch-windows/comdlg32.dll"
  [ -f "$theirs" ] || fail "no $theirs"
  dir="$OUT/$arch"
  mkdir -p "$dir"
  { echo "LIBRARY comdlg32.dll"; echo EXPORTS; } >"$dir/exports.def"
  # the table of the names, one a line, the name at its end
  "$tool-objdump" -p "$theirs" | sed '1,/Name Pointer\] Table/d; /^$/,$d' \
    | sed -n 's/^[ \t]*\[.*[^A-Za-z0-9_]\([A-Za-z0-9_]*\)$/\1/p' >"$dir/exports.txt"
  while read -r name; do
    case "$OWN" in
      *" $name "*) echo "  $name" ;;
      *) echo "  $name=cdlgwine.$name" ;;
    esac
  done <"$dir/exports.txt" >>"$dir/exports.def"
  for name in $OWN; do
    grep -qx "$name" "$dir/exports.txt" || fail "$theirs does not export $name"
  done
  "$tool-gcc" -shared -nostartfiles -nostdlib -Os -Wall -Wextra -Werror -Wno-cast-function-type \
    -o "$dir/comdlg32.dll" "$SOURCE" "$dir/exports.def" -Wl,-e,"$entry" -Wl,--enable-stdcall-fixup -Wl,--kill-at \
    -Wl,--no-insert-timestamp -lgcc -lmsvcrt -lshell32 -lole32 -luser32 -lkernel32 -luuid
  "$tool-strip" "$dir/comdlg32.dll"
  # tests only: a program that asks in every way there is (platform/ultar-wayland/tests/wine.rs)
  [ -z "${PICKTEST:-}" ] || "$tool-gcc" -Os -Wall -Wextra -Werror -Wno-cast-function-type -mwindows -o "$dir/picktest.exe" \
    "${SOURCE%/*}/picktest.c" -lcomdlg32 -lole32 -lshell32 -luuid
  LC_ALL=C sed 's/Wine builtin DLL/Ultar copy of it/g' "$theirs" >"$dir/cdlgwine.dll"
  [ "$(wc -c <"$dir/cdlgwine.dll")" = "$(wc -c <"$theirs")" ] || fail "cdlgwine.dll is not as long as Wine's library"
  cmp -s "$dir/cdlgwine.dll" "$theirs" && fail "$theirs has no mark of Wine"
  rm "$dir/exports.def" "$dir/exports.txt"
done
echo "make-pick: the file dialog for 64 and 32 bit is in $OUT"
