#!/bin/sh
# The runtime components of the Ultar Store on an installed device (OFFEN-PLAN 2.21a): run in a shell of the device
# itself (developer access, root), nothing attached, nobody typing:
#   sh geraet-bausteine.sh              what the store server offers („Linux-Programme“, „Windows-Programme“,
#                                       „Android-Apps“), what the device has, and whether what it has is whole
#   sh geraet-bausteine.sh <entry>      also installs one, e.g. foreign.linux-programs, exactly as the Store's window
#                                       does (`ultar-store --component-check`). The one thing no script can do: an
#                                       administrator's password in the system dialog, asked for once on the screen.
#                                       Without it the run ends there after a minute and says so.
# The Store's program runs as the Store's own user, so the bus and the service see the app `store`, not root.
# Last line: "GERAET-BAUSTEINE: ALLES OK", "GERAET-BAUSTEINE: ANGEBOT OK" (nothing to install was named) or
# "GERAET-BAUSTEINE: FEHLER (…)".
E="${1:-}"
STORE=/usr/bin/ultar-store
MAP=/run/ultar/launcher/bus-apps.toml
AREA=/data/ultar/foreign/linux
fail() { echo "GERAET-BAUSTEINE: FEHLER ($*)"; exit 1; }
[ "$(id -u)" = 0 ] || fail "nicht als root"
[ -x "$STORE" ] || fail "kein $STORE"
uid=$(sed -n 's/^\([0-9][0-9]*\) *= *"app\.store".*/\1/p' "$MAP" 2>/dev/null | head -n 1)
[ -n "$uid" ] || fail "der Store ist beim Starter nicht angemeldet ($MAP)"
echo "Kern: $(uname -r), Store als Benutzer $uid, frei auf /data: $(df -m /data | awk 'END { print $(NF - 2) }') MiB"
# as in its cell: the apps' bus, the person's areas (group userfiles, 836) and the Store's own data
export ULTAR_BUS_SOCKET=/run/ultar/appbus/bus.sock ULTAR_AREAS=/data/ultar/areas HOME=/data/ultar/appdata/store
"$STORE" --component-check --as "$uid:836" ${E:+"$E"}
rc=$?
if [ -f "$AREA/etc/ultar-runtime" ]; then
  echo "BEREICH auf der Platte: $(tr '\n' ' ' <"$AREA/etc/ultar-runtime")"
  # whole: the programs every area has, and nothing with set-id bits
  for p in usr/bin/dpkg-deb usr/bin/apt-get usr/lib/x86_64-linux-gnu/libc.so.6; do
    [ -e "$AREA/$p" ] || fail "im Bereich fehlt $p"
  done
  [ -z "$(find "$AREA/usr" -xdev -perm /6000 -type f 2>/dev/null | head -n 1)" ] || fail "Setuid-Datei im Bereich"
  case "$E" in
    *windows*) [ -f "$AREA/usr/lib/ultar/wine/prefix/system.reg" ] || fail "kein Wine im Bereich" ;;
    *android*) [ -x "$AREA/opt/ultar-android/bin/ultar-apk-run" ] || fail "keine Android-Laufzeit im Bereich" ;;
  esac
elif [ -n "$E" ] && [ $rc = 0 ]; then
  fail "eingebaut gemeldet, aber $AREA fehlt"
fi
[ $rc = 0 ] || fail "siehe oben"
if [ -n "$E" ]; then echo "GERAET-BAUSTEINE: ALLES OK"; else echo "GERAET-BAUSTEINE: ANGEBOT OK"; fi
