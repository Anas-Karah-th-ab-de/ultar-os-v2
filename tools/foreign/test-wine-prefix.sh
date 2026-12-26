#!/bin/sh
# Test of the Wine prefix template (tools/foreign/wine/make-prefix.sh --link and ultar-wine-app,
# OFFEN-PLAN 2.19) without Wine: stand-ins for wine, wineboot and wineserver. The real run is
# tools/foreign/windows-e2e.sh (root, an area with Wine). Runs in the CI (job gate).
#   sh tools/foreign/test-wine-prefix.sh
set -eu
cd "$(dirname "$0")/wine"
HERE=$(pwd)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
FAILS=0
ok() { # ok <what> <command…>
  what=$1; shift
  if "$@"; then echo "  ok   $what"; else echo "  FAIL $what"; FAILS=$((FAILS + 1)); fi
}
no() { ! "$@"; }

# --- Wine's libraries and a prefix as Wine makes it
L="$T/lib/wine" P="$T/template" S=drive_c/windows/system32 W=drive_c/windows/syswow64
mkdir -p "$L/x86_64-windows" "$L/i386-windows" "$P/$S" "$P/$W" "$P/dosdevices"
for f in kernel32.dll msvcp140.dll d3dx9_43.dll own.dll; do
  echo "64 $f" >"$L/x86_64-windows/$f"; echo "32 $f" >"$L/i386-windows/$f"
  cp "$L/x86_64-windows/$f" "$P/$S/"; cp "$L/i386-windows/$f" "$P/$W/"
done
X=drive_c/windows/winsxs/amd64_x
mkdir -p "$P/$X"; cp "$L/x86_64-windows/msvcp140.dll" "$P/$X/"
echo changed >"$P/$S/own.dll"
echo 'only here' >"$P/$S/made.ini"
ULTAR_WINE_LIBS="$L" sh "$HERE/make-prefix.sh" --link "$P" >"$T/out"
ok "a library Wine brings is a link (64 bit)" [ "$(readlink "$P/$S/kernel32.dll")" = "$L/x86_64-windows/kernel32.dll" ]
ok "a library Wine brings is a link (32 bit)" [ "$(readlink "$P/$W/kernel32.dll")" = "$L/i386-windows/kernel32.dll" ]
ok "a runtime library beside the system's is a link" [ -L "$P/$X/msvcp140.dll" ]
for f in "$S/msvcp140.dll" "$S/d3dx9_43.dll" "$S/own.dll" "$S/made.ini"; do
  ok "stays a file: ${f##*/}" [ -f "$P/$f" -a ! -L "$P/$f" ]
done

# --- the app's first start
printf '"MachineGuid"="11111111-1111-1111-1111-111111111111"\n' >"$P/system.reg"
printf '"Graphics"="wayland"\n' >"$P/user.reg"
ln -s ../drive_c "$P/dosdevices/c:"
echo x >"$T/wine.inf"; touch -d @1700000000 "$T/wine.inf"
echo 1700000000 >"$P/.update-timestamp"
mkdir -p "$T/bin"
cat >"$T/bin/wineboot" <<'W'
#!/bin/sh
echo wineboot >>"$CALLS"
[ "${BOOT_MAKES:-1}" = 1 ] || exit 1
mkdir -p "$WINEPREFIX/drive_c/windows/system32" "$WINEPREFIX/dosdevices"
echo own >"$WINEPREFIX/drive_c/windows/system32/kernel32.dll"
echo '"MachineGuid"="own"' >"$WINEPREFIX/system.reg"; echo '"Graphics"="wayland"' >"$WINEPREFIX/user.reg"
exit "${BOOT_CODE:-0}"
W
cat >"$T/bin/wine" <<'W'
#!/bin/sh
echo "wine $*" >>"$CALLS"
W
printf '#!/bin/sh\nexit 0\n' >"$T/bin/wineserver"
chmod +x "$T"/bin/*
app() { # app <home> [VAR=value…]: a start whose program is already known – the prefix is what counts
  home=$1; shift
  mkdir -p "$home/.ultar-wine"
  : >"$T/calls"
  env PATH="$T/bin:$PATH" HOME="$home" CALLS="$T/calls" ULTAR_WINE_TEMPLATE="$P" ULTAR_WINE_INF="$T/wine.inf" \
    "$@" sh "$HERE/ultar-wine-app" portable none.exe Test >"$T/app.log" 2>&1 || true
}
guid() { sed -n 's/^"MachineGuid"="\(.*\)"/\1/p' "$1/.wine/system.reg"; }
app "$T/a"; app "$T/b"
ok "the prefix comes from the template, not from wineboot" no grep -q wineboot "$T/calls"
ok "the libraries are links in the app's prefix too" [ -L "$T/a/.wine/$S/kernel32.dll" ]
ok "the app's prefix is its own" [ -w "$T/a/.wine/system.reg" ]
ok "every app has a machine id of its own" [ "$(guid "$T/a")" != "$(guid "$T/b")" ]
ok "the machine id has the usual form" sh -c "echo '$(guid "$T/a")' | grep -Eqx '[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}'"
ok "only drive C:" [ "$(ls "$T/a/.wine/dosdevices")" = c: ]
ok "the template is unchanged" grep -q 11111111-1111 "$P/system.reg"
echo mine >"$T/a/.wine/drive_c/mine.txt"
app "$T/a"
ok "the next start keeps the prefix" grep -qx mine "$T/a/.wine/drive_c/mine.txt"

# the title bar: the colours of one not in use are those of one in use, in the person's part of the registry only
cat >>"$T/a/.wine/user.reg" <<'W'

[Control Panel\\Colors] 1798259224
"ActiveTitle"="50 150 250"
"GradientActiveTitle"="50 150 251"
"GradientInactiveTitle"="128 128 128"
"InactiveTitle"="128 128 128"
"InactiveTitleText"="200 200 200"
"TitleText"="0 0 0"

[Software\\Other\\Control Panel\\Colors] 1798259224
"InactiveTitle"="1 2 3"
W
app "$T/a"
ok "a title bar Wine leaves as not in use looks like one in use" [ "$(grep -c '^"InactiveTitle"="50 150 250"$\|^"GradientInactiveTitle"="50 150 251"$\|^"InactiveTitleText"="0 0 0"$' "$T/a/.wine/user.reg")" = 3 ]
ok "no other colours change" grep -qx '"InactiveTitle"="1 2 3"' "$T/a/.wine/user.reg"

# the file dialog: Ultar's library in the place of Wine's, Wine's own under another name
K="$T/pick"
mkdir -p "$K/x86_64" "$K/i386"
for a in x86_64 i386; do echo "ours $a" >"$K/$a/comdlg32.dll"; echo "wine $a" >"$K/$a/cdlgwine.dll"; done
app "$T/a" ULTAR_WINE_PICK="$K"
ok "the file dialog is Ultar's (64 bit)" grep -qx "ours x86_64" "$T/a/.wine/$S/comdlg32.dll"
ok "the file dialog is Ultar's (32 bit)" grep -qx "ours i386" "$T/a/.wine/$W/comdlg32.dll"
ok "Wine's own dialog is beside it" grep -qx "wine x86_64" "$T/a/.wine/$S/cdlgwine.dll"
ok "the chosen files lie at C:\\ultar" [ "$(readlink "$T/a/.wine/drive_c/ultar")" = "$T/a/.ultar-files" ]
rm "$T/a/.wine/$S/comdlg32.dll"; echo "of a new Wine" >"$T/a/.wine/$S/comdlg32.dll"
app "$T/a" ULTAR_WINE_PICK="$K"
ok "and is again after Wine put its own back" grep -qx "ours x86_64" "$T/a/.wine/$S/comdlg32.dll"
app "$T/b" ULTAR_WINE_PICK="$T/none"
ok "an area without it keeps Wine's dialog" [ ! -e "$T/b/.wine/$S/cdlgwine.dll" ]

# a Wine newer than the template, a template that is not whole, none at all: Wine makes its own
touch -d @1700000099 "$T/wine.inf"; app "$T/c"; touch -d @1700000000 "$T/wine.inf"
ok "another Wine than the template's: wineboot" grep -q wineboot "$T/calls"
app "$T/d" ULTAR_WINE_TEMPLATE="$T/none"
ok "no template: wineboot" grep -q wineboot "$T/calls"
app "$T/e" ULTAR_WINE_TEMPLATE="$T/none" BOOT_CODE=1
ok "wineboot ends with 1 but made a whole prefix: it is used" no grep -q "could not be made" "$T/app.log"
app "$T/f" ULTAR_WINE_TEMPLATE="$T/none" BOOT_MAKES=0
ok "wineboot made nothing: said" grep -q "could not be made" "$T/app.log"

# a template that cannot be copied (a cell without links, no room): the reason is said, and Wine makes one itself
mkdir -p "$T/refuses"
printf '#!/bin/sh\necho "cp: cannot create symbolic link: Operation not permitted" >&2\nexit 1\n' >"$T/refuses/cp"
chmod +x "$T/refuses/cp"
app "$T/i" PATH="$T/refuses:$T/bin:$PATH"
ok "a copy that failed: its reason is said" grep -q "could not be copied: .*not permitted" "$T/app.log"
ok "and Wine makes the prefix itself" grep -q wineboot "$T/calls"

# broken prefixes
mkdir -p "$T/g/.wine/drive_c"; app "$T/g"
ok "one that was broken off is made again" [ -L "$T/g/.wine/$S/kernel32.dll" ]
# (as Wine leaves it when its cell ends in the middle: both registries and the first libraries are there)
mkdir -p "$T/j/.wine/$S"; echo half | tee "$T/j/.wine/$S/kernel32.dll" "$T/j/.wine/system.reg" "$T/j/.wine/user.reg" >"$T/j/.wine/half"
app "$T/j"
ok "one that was broken off late looks whole and is made again too" [ -L "$T/j/.wine/$S/kernel32.dll" -a ! -e "$T/j/.wine/half" ]
echo kept >"$T/j/.wine/kept"; app "$T/j"
ok "a whole one stays when the installer has to run again" [ -e "$T/j/.wine/kept" ]
mkdir -p "$T/h/.wine/drive_c" "$T/h/.ultar-wine"; echo letter >"$T/h/.wine/drive_c/letter.txt"
echo x.exe >"$T/h/.ultar-wine/program"; app "$T/h"
ok "one with a program in it is never thrown away" grep -qx letter "$T/h/.wine/drive_c/letter.txt"
[ "$FAILS" = 0 ] && echo "WINE-PREFIX: ALLES OK" || { echo "WINE-PREFIX: $FAILS FEHLER"; exit 1; }
