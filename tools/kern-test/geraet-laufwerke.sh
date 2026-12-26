#!/bin/sh
# Partitions, encrypted drives and the health of the disks at the installed device (OFFEN-PLAN 9.6a, 9.9b, 9.9c, 9.13): run in a
# shell of the device itself (developer access, root), nobody has to touch anything. THE WHOLE STICK IS DELETED, with all of its
# partitions: taken is only a USB drive that carries the file `ultar-probestick-ganz` in the top folder of one of them, only when
# there is exactly one, and never the disk the system runs from. The drive service's own code does the work, as its own user; at
# the end the stick is one exFAT drive with the marker again, so that the script can run once more. About two minutes.
#   sh geraet-laufwerke.sh [directory of the programs]
# In it: platten (static: cargo build -p ultar-volumed --example platten) and fremd.img (fremd-luks.sh fremd.img Fremdes-Wort-1).
# Expected: every line begins with "OK", the last one is "GERAET-LAUFWERKE: ALLES OK".
P=${1:-.} rot=0 W=/data/geraet-laufwerke PL=/sys/kernel/ultar/platten
WORT=Probe-Wort-2026 FREMD=Fremdes-Wort-1
# (nothing may be open on the stick: neither this script nor the shell's folder)
P=$(cd "$P" && pwd) || exit 1
cd /; case "$0" in /media/*|[!/]*) cp "$P/geraet-laufwerke.sh" /data/geraet-laufwerke.sh && exec sh /data/geraet-laufwerke.sh "$P";; esac
[ -r $PL ] || { echo "kein Ultar-Kern mit $PL (oder ohne Rechte)"; exit 1; }
ok() { echo "OK      $*"; }
nein() { echo "FEHLER  $*"; rot=1; }
p() { $W/platten "$@" 2>&1; }
soll() { # <what> <expected answer> <words of platten …>
  was=$1 an=$2; shift 2
  a=$(p "$@" | sed -n 's/^PLATTEN: //p'); a=${a#"$* "}
  case "$a" in $an) ok "$was";; *) nein "$was: $a"; return 1;; esac
}
da() { grep -q " /media/$1 " /proc/mounts; }
steht() { # <what> <file> <content>
  [ "$(cat "$2" 2> /dev/null)" = "$3" ] && ok "$1" || nein "$1: $(cat "$2" 2>&1 | head -c 80)"
}
m=; k=0
for d in /media/*; do [ -f "$d/ultar-probestick-ganz" ] && { m=${d#/media/}; k=$((k + 1)); }; done
[ $k = 1 ] || { echo "$k Laufwerke mit der Datei ultar-probestick-ganz, gebraucht wird genau eines"; exit 1; }
u=$(sed -n "s/^ort $m \([^ ]*\)$/\1/p" $PL)
groesse=$(sed -n "s/^platte $u \([0-9]*\) [0-9]* wechsel frei$/\1/p" $PL)
case "$u" in usb*) ;; *) u=;; esac
[ -n "$u" ] && [ -n "$groesse" ] || { echo "$m liegt auf keinem freien USB-Laufwerk, nichts geschehen"; grep "^platte" $PL; exit 1; }
mib=$((groesse / 1048576)); [ $mib -ge 480 ] || { echo "$u ist zu klein ($mib MiB), nichts geschehen"; exit 1; }
rm -rf $W; mkdir $W && chmod 755 $W && cp "$P/platten" $W/ && chmod 755 $W/platten || { nein "platten fehlt in $P"; exit 1; }
[ -f "$P/fremd.img" ] && cp "$P/fremd.img" $W/ && chmod 644 $W/fremd.img
echo "Stick: $u, $mib MiB"

# 9.9c: what the built-in disks say about themselves; the one the system runs from is never changed
p liste > $W/liste
s=$(sed -n 's/^platte \([^ ]*\) .* system$/\1/p' $PL | head -n 1)
name=$(sed -n "s/^PLATTE $s .* \(\[.*\]\)$/\1/p" $W/liste)
wie=$(sed -n "/^PLATTE $s /,/^PLATTE /p" $W/liste | sed -n 's/^  zustand //p' | head -n 1)
case "$wie" in Good*Some*) ok "9.9c Startplatte $name: $wie";; *) nein "9.9c Startplatte $s $name: ${wie:-kein Zustand}";; esac
sed -n "/^PLATTE $s /,/^PLATTE /p" $W/liste | grep -q '^  loeschen \[\]' && ok "9.9c, 9.9a die Startplatte bietet kein Loeschen an" \
  || nein "9.9c die Startplatte bietet Loeschen an"
# (a start no partition has: were the disk not refused, nothing could be found to rename)
soll "9.9c die Startplatte wird abgelehnt" "Err(System)" umbenennen "$s" 3 X

# 9.13: a new table, partitions with files, one larger, one renamed, one deleted
soll "9.13 neue Tabelle" "Ok(Done)" tabelle "$u"
soll "9.13 Partition mit ext4" "Ok(Done)" anlegen "$u" 1 64 ext4 Bilder
soll "9.13 eine Person schreibt darauf" 'Ok("eins")' person "/media/$u-2048" eins
soll "9.13 Partition mit exFAT" "Ok(Done)" anlegen "$u" 140 64 exfat Reise
soll "9.13 eine Person schreibt darauf" 'Ok("zwei")' person "/media/$u-286720" zwei
soll "9.13 die erste wird groesser" "Ok(Done)" wachsen "$u" 1 128
steht "9.13 mit ihren Dateien" "/media/$u-2048/person.txt" eins
g=$(df -m "/media/$u-2048" | awk 'END { print $(NF-4) }')
[ "${g:-0}" -gt 90 ] && ok "9.13 und hat den Platz ($g MiB)" || nein "9.13 ihr Platz: ${g:-?} MiB"
soll "9.13 umbenannt" "Ok(Done)" umbenennen "$u" 1 Urlaub
soll "9.13 eine geloescht" "Ok(Done)" weg "$u" 140
da "$u-286720" && nein "9.13 die geloeschte ist noch eingehaengt" || ok "9.13 die geloeschte ist fort"

# 9.9b: an encrypted partition: open at once, closed, a wrong and the right password, its keys destroyed
soll "9.9b verschluesselte Partition" "Ok(Done)" anlegen "$u" 256 64 ext4 Geheim "$WORT"
soll "9.9b sie ist gleich offen" 'Ok("drei")' person "/media/$u-524288" drei
soll "9.9b geschlossen" "Ok(())" zu "$u-524288"
da "$u-524288" && nein "9.9b noch offen" || ok "9.9b ihre Dateien sind nicht mehr da"
soll "9.9b ein falsches Kennwort oeffnet nichts" "Err(Password)" entsperren "$u-524288" falsch
t=$(cut -d. -f1 /proc/uptime)
soll "9.9b das richtige oeffnet, und es hat seinen Namen" 'Ok("Geheim")' entsperren "$u-524288" "$WORT"
steht "9.9b die Datei ist da ($(($(cut -d. -f1 /proc/uptime) - t)) s)" "/media/$u-524288/person.txt" drei
soll "9.9b auf der Platte beginnt sie als LUKS" 'Ok("LUKS")' kopf "$u" 256
soll "9.9b geloescht" "Ok(Done)" weg "$u" 256
case "$(p kopf "$u" 256)" in *LUKS*) nein "9.9b ihre Schluessel stehen noch auf der Platte";; *) ok "9.9b ihre Schluessel sind vernichtet";; esac

# 9.6a: a partition another system encrypted (cryptsetup with its own defaults)
if [ -f $W/fremd.img ]; then
  soll "9.6a Platz fuer die fremde" "Ok(Done)" anlegen "$u" 340 64 fat32 FREMD
  for d in $(sed -n "s/^ort \([^ ]*\) $u$/\1/p" $PL); do p zu "$d" > /dev/null; done
  soll "9.6a die fremde liegt auf der Platte" "Ok(*)" abbild "$u" 340 $W/fremd.img
  soll "9.6a ein falsches Kennwort oeffnet nichts" "Err(Password)" entsperren "$u-696320" falsch
  t=$(cut -d. -f1 /proc/uptime)
  soll "9.6a ihr Kennwort oeffnet sie, und sie hat ihren Namen" 'Ok("Fremd")' entsperren "$u-696320" "$FREMD"
  steht "9.6a ihre Datei ist lesbar ($(($(cut -d. -f1 /proc/uptime) - t)) s)" "/media/$u-696320/fremd.txt" "$FREMD"
else echo "--      9.6a ausgelassen: fremd.img fehlt in $P"; fi

# one drive again, with the marker
soll "Stick wieder leer" "Ok(Done)" tabelle "$u"
soll "Stick wieder ein Laufwerk" "Ok(Done)" anlegen "$u" 1 $((mib - 3)) exfat PROBE
: > "/media/$u-2048/ultar-probestick-ganz" && sync || nein "die Marke fehlt"
rm -rf $W /data/geraet-laufwerke.sh
[ $rot = 0 ] && echo "GERAET-LAUFWERKE: ALLES OK" || { echo "GERAET-LAUFWERKE: FEHLER"; exit 1; }
