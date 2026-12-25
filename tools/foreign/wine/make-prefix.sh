#!/bin/sh
# The Wine prefix every Windows program starts from (docs/archiv/integration/ultar-foreign.md, "The prefix
# template"; OFFEN-PLAN 2.19). A prefix Wine makes itself is about 1.2 GB: it copies all its Windows
# libraries into each one. Here one prefix is made while the area is built; what is the same as a
# file of Wine's own library directories becomes a link there. The area is read-only in the cells:
# no program can change what the others see.
#
#   make-prefix.sh TREE            (root; TREE/proc mounted, TREE/dev with null, zero, urandom)
#   make-prefix.sh --link PREFIX   (inside the area: the links alone; also for the test)
#
# Result: TREE/usr/lib/ultar/wine/prefix. ultar-wine-app copies it into the app's own data.
set -eu
fail() { echo "make-prefix: $*" >&2; exit 1; }

# Files in system32 and syswow64 an installer of another program replaces in place (Microsoft's
# runtime libraries, DirectX extras): they stay real files, writing through a link into the
# read-only area would fail. msvcrt.dll belongs to Windows itself, no installer brings it.
replaced() {
  case "$1" in
    msvcrt.dll) return 1 ;;
    msvc*|vcruntime*|vcomp*|concrt*|atl[0-9]*|mfc*|ucrtbase*|api-ms-win*) return 0 ;;
    d3dx*|d3dcompiler*|dxcompiler*|xinput*|x3daudio*|xaudio*|xapofx*|xactengine*|gdiplus*) return 0 ;;
  esac
  return 1
}

# link_same PREFIX: every file below C:\windows that is the same as one of Wine's libraries.
link_same() {
  libs=''
  for l in ${ULTAR_WINE_LIBS:-/usr/lib/*-linux-gnu/wine /usr/lib/wine}; do
    [ -d "$l/x86_64-windows" ] && { libs=$l; break; }
  done
  [ -n "$libs" ] || fail "Wine's library directory was not found"
  list="$1/files" links=0
  find "$1/drive_c/windows" -type f >"$list"
  while IFS= read -r f; do
    name=${f##*/}
    case "$f" in
      */windows/system32/"$name"|*/windows/syswow64/"$name") ! replaced "$name" || continue ;;
    esac
    for from in "$libs/x86_64-windows/$name" "$libs/i386-windows/$name"; do
      [ -f "$from" ] && cmp -s "$f" "$from" || continue
      ln -sf "$from" "$f"
      links=$((links + 1))
      break
    done
  done <"$list"
  rm -f "$list"
  echo "make-prefix: $links files are links into $libs"
}

if [ "${1:-}" = --link ]; then
  link_same "${2:?the prefix}"
  exit 0
fi

TREE=${1:?the area}
[ "$(id -u)" = 0 ] || fail "run as root"
[ -x "$TREE/usr/bin/wineboot" ] || [ -L "$TREE/usr/bin/wineboot" ] || fail "no Wine in $TREE"
DEST=/usr/lib/ultar/wine/prefix
# a user without a name, as the apps in their cells: the same place for the person's folders
# (C:\users\<name>) and never root
WHO=20000
rm -rf "$TREE$DEST" "$TREE/tmp/ultar-prefix"
mkdir -p "$TREE/tmp/ultar-prefix"
tr -d '\r' <"$0" >"$TREE/tmp/ultar-prefix/make-prefix.sh"
chown -R "$WHO:$WHO" "$TREE/tmp/ultar-prefix"
chroot --userspec="$WHO:$WHO" "$TREE" /usr/bin/env -i PATH=/usr/bin:/bin HOME=/tmp/ultar-prefix \
  WINEPREFIX=/tmp/ultar-prefix/wine WINEDEBUG=-all WINEDLLOVERRIDES='mscoree,mshtml=' LC_ALL=C.UTF-8 \
  sh -eu -c '
    for s in /usr/lib/*-linux-gnu/wine/wineserver /usr/lib/wine/wineserver /usr/bin/wineserver; do
      [ -x "$s" ] && break
    done
    export WINESERVER="$s"
    timeout 900 wineboot -i >/dev/null 2>&1
    wine reg add "HKCU\\Software\\Wine\\Drivers" /v Graphics /d wayland /f >/dev/null 2>&1
    timeout 120 "$s" -w || true
    sh /tmp/ultar-prefix/make-prefix.sh --link /tmp/ultar-prefix/wine' \
  || { rm -rf "$TREE/tmp/ultar-prefix"; fail "Wine did not make the prefix"; }
P="$TREE/tmp/ultar-prefix/wine"
for f in system.reg user.reg userdef.reg .update-timestamp; do
  [ -s "$P/$f" ] || fail "the prefix has no $f"
done
grep -q '"Graphics"="wayland"' "$P/user.reg" || fail "the display driver is not set"
# only C:; no other link leaves the prefix but those into Wine's own libraries
find "$P/dosdevices" -mindepth 1 ! -name c: -delete
find "$P/drive_c/users" -type l -delete
chown -R -h root:root "$P"
chmod -R u=rwX,go=rX "$P"
mv "$P" "$TREE$DEST"
rm -rf "$TREE/tmp/ultar-prefix"
echo "make-prefix: $DEST $(du -sm "$TREE$DEST" | cut -f1) MB"
