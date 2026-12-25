#!/bin/sh
# Services that rest on the installed device (OFFEN-PLAN 3.6, 1.2b; docs/archiv/architecture/dienste-bei-bedarf.md): run in a shell of the
# device itself (developer access, root) five minutes after the start or later, nobody typing. Reads the state of the
# services and asks the update service for its own, which wakes it; changes nothing. About 4 minutes.
#   sh geraet-dienste.sh
# Expected: every line begins with "OK" ("--" names a reason to stay awake that somebody has to know), the last one is
# "GERAET-DIENSTE: ALLES OK".
rot=0
ok() { echo "OK      $*"; }
nein() { echo "FEHLER  $*"; rot=1; }
stand() { uinit --lang en status; }
zustand() { stand | awk -v n="$1" '$1 == n {print $2}'; }
rss() { sed -n 's/^VmRSS: *\([0-9]*\).*/\1/p' "/proc/$1/status" 2>/dev/null; }
stand > /dev/null || { echo "uinit antwortet nicht (kein root, kein Ultar?)"; exit 1; }
# (a service that something woke a moment ago needs its quiet time)
while [ "$(cut -d. -f1 /proc/uptime)" -lt 300 ]; do sleep 5; done
sleep 90
stand > /tmp/geraet-dienste
bedarf=$(grep -l '^wake' /etc/ultar/services/*.toml | sed 's|.*/||; s|\.toml$||')
ruht=0
for n in $bedarf; do
  z=$(awk -v n="$n" '$1 == n {print $2}' /tmp/geraet-dienste)
  case $z in
    resting) ruht=$((ruht + 1)) ;;
    '') ;; # (not for this edition)
    running) echo "--      $n laeuft ($(rss "$(awk -v n="$n" '$1 == n {print $3}' /tmp/geraet-dienste)") kB)" ;;
    *) nein "$n: $z" ;;
  esac
done
ok "3.6 $ruht Dienste ruhen"
# what each of them stays awake for, as far as it can be seen from here
z=$(zustand volumed); [ "$z" = resting ] || ls -d /media/* > /dev/null 2>&1 || nein "3.6 volumed wach ohne Datentraeger ($z)"
z=$(zustand btd); [ "$z" = resting ] || ls /dev/ultar/hci* > /dev/null 2>&1 || nein "3.6 btd wach ohne Bluetooth-Baustein ($z)"
for n in sysdialog mobile-dialog mediad screend; do
  z=$(zustand $n); [ -z "$z" ] || [ "$z" = resting ] || echo "--      $n ist wach: fragt, spielt oder zeigt gerade etwas?"
done
sum=0; for p in /proc/[0-9]*; do n=$(cat "$p/comm" 2>/dev/null); case $n in ultar-*) k=$(rss "${p#/proc/}"); sum=$((sum + ${k:-0})) ;; esac; done
echo "        Speicher aller Dienste und der Oberflaeche: $((sum / 1024)) MB (RSS)"
# waking: the call of a program is held until the service is there
if [ "$(zustand updated)" = resting ]; then
  t=$(cut -d. -f1 /proc/uptime)
  if uupdate status --socket /run/ultar/bus/system.sock --lang en 2>&1 | grep -q "Running version:"; then
    ok "3.6 updated geweckt, geantwortet nach $(($(cut -d. -f1 /proc/uptime) - t)) s"
  else nein "3.6 updated antwortet nicht"; fi
  i=0; while [ "$(zustand updated)" != resting ] && [ $i -lt 30 ]; do sleep 5; i=$((i + 1)); done
  z=$(zustand updated); [ "$z" = resting ] && ok "3.6 updated ruht wieder nach $((i * 5)) s" || nein "3.6 updated: $z nach 150 s"
else echo "--      updated laeuft: ein Vorgang, eine Fassung auf Probe oder das Fenster 02:00 bis 05:00 UTC steht an"; fi
n=$(awk 'NR > 1 && $4 > 0 {printf "%s (%s) ", $1, $4}' /tmp/geraet-dienste)
[ -z "$n" ] && ok "3.6 kein Dienst neu gestartet" || nein "3.6 neu gestartet: $n"
rm -f /tmp/geraet-dienste
[ $rot = 0 ] && echo "GERAET-DIENSTE: ALLES OK" || { echo "GERAET-DIENSTE: FEHLER"; exit 1; }
