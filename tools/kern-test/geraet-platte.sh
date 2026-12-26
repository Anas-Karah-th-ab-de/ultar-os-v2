#!/bin/sh
# Disk and files of the installed device (OFFEN-PLAN 3.9, 7.35 a, b, d, f, 11.22 b): run in a shell of the device itself
# (developer access, root), nothing attached, nobody typing. Works in /data/geraet-platte (up to 700 MiB, removed at the
# end) and changes nothing else; about 3 minutes, with a second argument as many minutes of constant load more (7.35 f: 30).
#   sh geraet-platte.sh [directory of the test programs] [minutes]
# Programs: fdtest, grossdatei, messtest, dauerlast (kernel/ultar-kern/user, `make`) and schreibtempo (static, from
# tools/kern-test/schreibtempo.c). Expected: every line begins with "OK", the last one is "GERAET-PLATTE: ALLES OK".
P=${1:-.} MINUTEN=${2:-0} D=/data/geraet-platte E=/proc/ultar/ext4 rot=0
[ -r $E ] || { echo "kein Ultar-Kern (oder ohne Rechte)"; exit 1; }
case $P in /*) ;; *) P=$PWD/$P ;; esac
rm -rf $D; mkdir $D && mkdir $D/d || exit 1
ok() { echo "OK      $*"; }
nein() { echo "FEHLER  $*"; rot=1; }
lauf() { # <name> <line it ends with> <program> [arguments]
  name=$1 want=$2; shift 2
  [ -x "$1" ] || { nein "$name: ungeprueft, ${1##*/} fehlt"; return; }
  "$@" > $D/log 2>&1
  if grep -q "^$want" $D/log; then ok "$name"; else nein "$name"; grep -h FEHLER $D/log | head -n 5; tail -n 2 $D/log; fi
}
wert() { sed -n "s/^TEMPO $1 \([0-9.]*\) .*/\1/p" $D/log; }
echo "Kern: $(uname -r), laeuft $(cut -d. -f1 /proc/uptime) s; $(grep ' /data ' /proc/mounts)"
echo "        Journal seit dem Start: $(grep -i journal $E | head -n 3 | tr '\n' ';')"
[ "$(grep -c '^cpu[0-9]' /proc/stat)" = "$(grep -c ^processor /proc/cpuinfo)" ] && ok "11.22 eine Zeile je Prozessor" || nein "11.22 /proc/stat"
[ -s /proc/diskstats ] && ok "11.22 Platten: $(awk '{printf "%s ", $3}' /proc/diskstats)" || nein "11.22 /proc/diskstats ist leer"
if [ -r /proc/ultar/gpu_bytes ]; then ok "11.22 Grafikpuffer: $(cat /proc/ultar/gpu_bytes) Bytes"
elif [ -d /dev/dri ]; then nein "11.22 /proc/ultar/gpu_bytes"; else ok "11.22 keine Grafikeinheit, also kein Grafikpuffer"; fi
lauf "11.22 Last, Platten, Prozess und Gruppe gezaehlt" "MESSTEST: ALLES OK" "$P/messtest" $D/d busy
lauf "3.9 Sperren, Abbildungen, Umbenennen, Deskriptoren" "FDTEST: ALLES OK" "$P/fdtest" datei $D/d
lauf "3.34 Namen nach Umbenennen, Loeschen und neuen Rechten, in zwei Sichten" "FDTEST: ALLES OK" "$P/fdtest" namen $D/d
t=$(cut -d. -f1 /proc/uptime)
lauf "3.9 Datei von 300 MiB geschrieben" "GROSSDATEI: GESCHRIEBEN" "$P/grossdatei" write $D/d
lauf "3.9 daran angehaengt" "GROSSDATEI: ANGEHAENGT" "$P/grossdatei" append $D/d
lauf "3.9 Byte fuer Byte gelesen" "GROSSDATEI: ALLES OK" "$P/grossdatei" verify-append $D/d
lauf "3.9 mit O_TRUNC neu" "GROSSDATEI: NEU OK" "$P/grossdatei" neu $D/d
echo "        (dafuer $(($(cut -d. -f1 /proc/uptime) - t)) s)"
lauf "7.35 b Schreiben" "TEMPO-FERTIG" "$P/schreibtempo" $D/d
sed 's/^TEMPO /        /' $D/log
f=$(wert flush4k)
[ -n "$f" ] && [ "${f%.*}" -le 2 ] && ok "7.35 b Flushes je neuer Datei: $f (hoechstens 2)" || nein "7.35 b Flushes je neuer Datei: ${f:-nicht gezaehlt} (hoechstens 2)"
if [ "$MINUTEN" -gt 0 ]; then
  m0=$(sed -n 's/^MemAvailable: *\([0-9]*\).*/\1/p' /proc/meminfo)
  s=$((MINUTEN * 6)); [ $s -gt 60 ] && s=60 # (it warms up for two steps at least: a short run takes short ones)
  lauf "7.35 d, f Dauerlast $MINUTEN min" "DAUERLAST: ALLES OK" "$P/dauerlast" "$MINUTEN" $s
  echo "        frei vorher $m0 kB, danach $(sed -n 's/^MemAvailable: *\([0-9]*\).*/\1/p' /proc/meminfo) kB; $(grep '^abgelehnt' /proc/ultar/gruppen)"
fi
rm -rf $D
[ $rot = 0 ] && echo "GERAET-PLATTE: ALLES OK" || { echo "GERAET-PLATTE: FEHLER"; exit 1; }
