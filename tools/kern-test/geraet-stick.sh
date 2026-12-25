#!/bin/sh
# A USB stick or memory card at the installed device (OFFEN-PLAN 9.9d, 9.10d): run in a shell of the device itself (developer
# access, root). EVERYTHING ON THE DRIVE IS DELETED: taken is only a drive that carries the file `ultar-probestick` in its top
# folder, and only when there is exactly one. The drive service's own code writes FAT32, exFAT and ext4 on it, each is mounted
# again and gets a file; at the end it is FAT32 with the marker again, so that the script can run once more. About a minute.
#   sh geraet-stick.sh [directory of the test programs] [voll] [ziehen]
#   voll     also "Erase completely" (the drive lets go of its blocks, then all of it is written: 32 GB take about half an hour)
#   ziehen   at the end somebody pulls the drive when asked (60 s): its folder goes, nothing is written into memory
# Programs: wechseltest (kernel/ultar-kern/user, `make`) and formatieren (static: cargo build -p ultar-volumed --example
# formatieren). Expected: every line begins with "OK", the last one is "GERAET-STICK: ALLES OK".
P=${1:-.} rot=0 W=/data/geraet-stick
[ -r /proc/ultar/geraet ] || { echo "kein Ultar-Kern (oder ohne Rechte)"; exit 1; }
ok() { echo "OK      $*"; }
nein() { echo "FEHLER  $*"; rot=1; }
n=; k=0
for d in /media/*; do [ -f "$d/ultar-probestick" ] && { n=${d#/media/}; k=$((k + 1)); }; done
[ $k = 1 ] || { echo "$k Laufwerke mit der Datei ultar-probestick, gebraucht wird genau eines"; exit 1; }
# (the program that writes runs as the user of the drive service: it has to reach it)
rm -rf $W; mkdir $W && chmod 755 $W && cp "$P/wechseltest" "$P/formatieren" $W/ && chmod 755 $W/* || { nein "Programme fehlen in $P"; exit 1; }
schreiben() { # <file system> <schnell|voll>
  t=$(cut -d. -f1 /proc/uptime)
  $W/wechseltest --geraet "$n" $W/formatieren "$1" PROBE "$2" > $W/log 2>&1
  a=$(grep '^FORMATIERT' $W/log)
  if grep -q "^WECHSELTEST: ALLES OK" $W/log; then ok "9.9d $1 $2 in $(($(cut -d. -f1 /proc/uptime) - t)) s, wieder eingehaengt, beschrieben ($a)"
  else nein "9.9d $1 $2"; grep -E "FEHLER|Schritt" $W/log; fi
}
echo "Laufwerk: $(grep " /media/$n " /proc/mounts)"
for f in fat32 exfat ext4; do schreiben $f schnell; done
case " $* " in *" voll "*) schreiben ext4 voll ;; esac
schreiben fat32 schnell
: > "/media/$n/ultar-probestick" && sync
case " $* " in *" ziehen "*)
  echo ">>> Bitte das Laufwerk jetzt abziehen (60 s)"
  i=0; while grep -q " /media/$n " /proc/mounts && [ $i -lt 60 ]; do sleep 1; i=$((i + 1)); done
  if grep -q " /media/$n " /proc/mounts; then nein "9.10d nach 60 s noch eingehaengt (nicht abgezogen?)"
  elif (echo x > "/media/$n/danach.txt") 2>/dev/null; then nein "9.10d nach dem Abziehen nimmt der Ort noch Dateien"
  else ok "9.10d abgezogen: ausgehaengt, der Ort nimmt nichts mehr"; fi ;;
esac
rm -rf $W
[ $rot = 0 ] && echo "GERAET-STICK: ALLES OK" || { echo "GERAET-STICK: FEHLER"; exit 1; }
