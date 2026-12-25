#!/bin/sh
# Programs from other systems on an installed device (OFFEN-PLAN 2.19, 3.1, 3.21, 9.6d): run as root in a shell of the
# device itself (developer access), somebody signed in, nobody typing:
#   sh geraet-fremd.sh [app …]     default: every installed one (foreign.deb-…, foreign.exe-…, foreign.msi-…, foreign.apk-…)
# Each is started by the launcher as from the app grid and must have a window within WARTE seconds (600: a Windows
# program installs itself at its first start), must still run 15 s later without a restart, and is stopped again; one
# that runs already is only looked at. That it has a window says the bridge of its cell in the log
# ("ultar-wayland: window 640x480"). Nothing is installed, removed or typed.
# A line per app: what runs in its cell, its memory, its window. Last line "GERAET-FREMD: ALLES OK (…)" or
# "GERAET-FREMD: FEHLER (…)". Tried in QEMU by apps-funktion.sh, part "fremd".
A=/sys/fs/cgroup/apps
ende() { echo "GERAET-FREMD: FEHLER ($*)"; exit 1; }
[ "$(id -u)" = 0 ] || ende "nicht als root"
[ -d "$A" ] || ende "kein Ultar OS ($A fehlt)"
APPS="$*"
[ -n "$APPS" ] || APPS=$(ulaunch list | sed -n 's/^\(foreign\.[^[:space:]]*\).*/\1/p' | sort -u)
[ -n "$APPS" ] || ende "kein Programm aus einem anderen System eingebaut"

# <app> [since, in ms]: the window its bridge told of last
fenster() {
  ulog query --service "app-$(echo "$1" | tr . _)" ${2:+--since "$2"} --limit 1000 2> /dev/null |
    sed -n 's/.*ultar-wayland: window \([0-9]*x[0-9]*\).*/\1/p' | tail -n 1
}
zelle() { for p in $(cat "$A/$1/ui/cgroup.procs" 2> /dev/null); do echo "$p $(cat "/proc/$p/comm" 2> /dev/null)"; done; }
wort() { ulaunch list | awk -v app="$1" -v n="$2" '$1 == app { print $n; exit }'; }

fehler="" gut=0
for app in $APPS; do
  lief=0 bild="" t=0 seit="$(date +%s)000"
  [ "$(wort "$app" 6)" = running ] && lief=1 seit=""
  if [ $lief = 0 ] && ! ulaunch start "$app" > /dev/null; then fehler="$fehler $app:start"; continue; fi
  while [ $t -lt "${WARTE:-600}" ]; do
    bild=$(fenster "$app" "$seit")
    [ -z "$bild" ] || break
    sleep 2; t=$((t + 2))
  done
  sleep "${RUHE:-15}"
  stand="$(wort "$app" 6) Neustarts $(wort "$app" 8)"
  drin=$(zelle "$app" | cut -d ' ' -f 2- | sort | uniq -c | awk '{ n = $1; $1 = ""; printf "%s%s", $0, n > 1 ? " x" n "," : "," }' | sed 's/,$//')
  mib=$(($(cat "$A/$app/ui/memory.current" 2> /dev/null || echo 0) / 1048576))
  echo "PROGRAMM $app: $stand, Fenster ${bild:-keins} nach $t s, Speicher $mib MiB, in der Zelle:$drin"
  if [ "$stand" = "running Neustarts 0" ] && [ -n "$bild" ]; then gut=$((gut + 1)); else fehler="$fehler $app"; fi
  [ $lief = 1 ] || ulaunch stop "$app" > /dev/null || fehler="$fehler $app:stop"
done
[ -z "$fehler" ] || ende "$fehler"
echo "GERAET-FREMD: ALLES OK ($gut Programme mit Fenster)"
