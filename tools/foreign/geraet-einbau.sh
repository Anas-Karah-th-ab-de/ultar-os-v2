#!/bin/sh
# Programs from other systems put on an installed device without Files' window (OFFEN-PLAN 2.19, 2.20, 3.1, 3.21, 9.6d): as
# root in a shell of the device itself (developer access), an administrator signed in at the screen:
#   sh geraet-einbau.sh bereich <linux.tar>   the Linux area of a build (make-linux-runtime.sh, packed with its owners) in
#                                             place of the installed one; refused while programs of the person live in it.
#                                             The area before lies beside it (linux.old) until the service starts
#                                             the next time and clears it away.
#   sh geraet-einbau.sh zeit                  what making, writing and closing a small file costs on this disk: such an area
#                                             has 15 000 of them, and each is on the disk when its `close` returns.
#   sh geraet-einbau.sh <file …>              each file into the person's Downloads, then installed as Files does it, nothing
#                                             allowed (`foreigninstall`, beside this script). The one thing no script can do:
#                                             the administrator's password in the system dialog, once per file.
# Then: sh geraet-fremd.sh (each starts and has a window). Last line "GERAET-EINBAU: ALLES OK (…)" or
# "GERAET-EINBAU: FEHLER (…)". Tried in QEMU by apps-funktion.sh, part "fremd" (FOREIGN_ROOT: the service's folder there).
ende() { echo "GERAET-EINBAU: FEHLER ($*)"; exit 1; }
hier=$(cd "$(dirname "$0")" && pwd)
W="${FOREIGN_ROOT:-/data/ultar/foreign}"
D="${AREAS:-/data/ultar/areas}/downloads"
MAP=/run/ultar/launcher/bus-apps.toml
[ "$(id -u)" = 0 ] || ende "nicht als root"
[ -d "$W" ] || ende "kein Dienst fuer Programme aus anderen Systemen ($W fehlt)"

if [ "${1:-}" = bereich ]; then
  [ -f "${2:-}" ] || ende "kein Archiv ${2:-}"
  da=$(ulaunch list | sed -n 's/^\(foreign\.[^[:space:]]*\).*/\1/p' | sort -u | tr '\n' ' ')
  [ -z "$da" ] || ende "erst entfernen (Einstellungen, Apps aus anderen Systemen): $da"
  rm -rf "$W/linux.neu"; mkdir "$W/linux.neu" || ende "$W/linux.neu"
  # (links on a disk are made by a cell only, kernel/ultar-kern/src/isolation/links.rs: this one is a view of its own,
  # with the folder as a mount of root's)
  unshare -m sh -c 'mount --bind "$1" "$1" && tar -xpf "$2" -C "$1"' sh "$W/linux.neu" "$2" || ende "auspacken"
  n="$W/linux.neu/linux"
  [ -f "$n/etc/ultar-runtime" ] && [ -f "$n/var/lib/dpkg/status" ] || ende "kein Linux-Bereich im Archiv"
  [ "$(stat -c %u "$n/usr/bin/dpkg")" = 0 ] || ende "die Dateien des Bereichs gehoeren nicht root"
  rm -rf "$W/linux.old"
  [ ! -d "$W/linux" ] || mv "$W/linux" "$W/linux.old" || ende "der alte Bereich bleibt"
  mv "$n" "$W/linux" || ende "der neue Bereich"
  rmdir "$W/linux.neu"; sync
  echo "BEREICH: $(tr '\n' ' ' <"$W/linux/etc/ultar-runtime")"
  echo "GERAET-EINBAU: ALLES OK (Bereich)"
  exit 0
fi

if [ "${1:-}" = zeit ]; then
  T=/data/geraet-zeit; rm -rf $T; mkdir $T || ende "$T"
  uhr() { cut -d ' ' -f 1 /proc/uptime | tr -d .; } # (hundredths of a second: 5 us for each of 2000 files)
  mal() { # <what> <command, the number of the file in $i>
    a=$(uhr) i=0
    while [ $i -lt 2000 ]; do eval "$2" || ende "$1: Datei $i"; i=$((i + 1)); done
    echo "ZEIT $1: $((($(uhr) - a) * 5)) us je Datei"
  }
  kib=$(head -c 1023 /dev/zero | tr '\000' x)
  mal "leer anlegen" ': >$T/a$i'
  mal "anlegen, 1 KiB schreiben, schliessen" 'echo $kib >$T/b$i'
  mal "ueberschreiben mit 1 KiB, schliessen" 'echo $kib >$T/b$i'
  rm -rf $T
  echo "GERAET-EINBAU: ZEITEN OK (je 2000 Dateien)"
  exit 0
fi

[ $# -gt 0 ] || ende "keine Datei genannt"
[ -x "$hier/foreigninstall" ] || ende "kein $hier/foreigninstall"
uid=$(sed -n 's/^\([0-9][0-9]*\) *= *"app\.files".*/\1/p' "$MAP" 2>/dev/null | head -n 1)
[ -n "$uid" ] || ende "Dateien ist beim Starter nicht angemeldet ($MAP)"
[ -d "$D" ] || ende "niemand angemeldet ($D fehlt)"
wem=$(stat -c %u:%g "$D")
namen=""
for f in "$@"; do
  [ -f "$f" ] || ende "keine Datei $f"
  z="$D/$(basename "$f")"
  [ "$f" -ef "$z" ] || cp "$f" "$z" || ende "$z"
  chown "$wem" "$z" && chmod 0660 "$z" || ende "$z"
  namen="$namen $z"
done
# (the names of these files have no spaces)
# shellcheck disable=SC2086
"$hier/foreigninstall" --as "$uid:836" $namen || ende "siehe oben"
echo "GERAET-EINBAU: ALLES OK ($# Dateien)"
