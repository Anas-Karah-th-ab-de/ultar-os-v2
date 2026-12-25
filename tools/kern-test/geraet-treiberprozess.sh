#!/bin/sh
# Drivers as processes on the installed device, class by class (OFFEN-PLAN 7.24; docs/archiv/integration/treiber-sicherheit.md, „Umstellweg“).
# Run as root in a shell of the device (developer access). The switch holds from the next start on, so it takes three calls:
#   sh geraet-treiberprozess.sh an "ton wlan npu"     writes the classes into \ultar\treiberprozess (netz wlan ton usb usb4 npu); then restart
#   sh geraet-treiberprozess.sh pruefen               two minutes after the start: every device given away has its process; each process is
#                                                     killed once and holds its device again within 40 s (`usb`: keyboard and mouse are gone
#                                                     that long; the network card this shell came over is left alone)
#   sh geraet-treiberprozess.sh aus                   takes the file away; then restart
# A device no process gets along with is back with the kernel 60 s after the services started, so nobody is locked out.
# Expected last line of `pruefen`: GERAET-TREIBERPROZESS: ALLES OK
G=/proc/ultar/pci-griffe; [ -r $G ] && [ "$(id -u)" = 0 ] || { echo "kein Ultar-Kern oder nicht root"; exit 1; }
E=/boot/efi; [ -d $E/ultar ] || E=
F=$E/ultar/treiberprozess
case "${1:-}" in
  an) [ -n "${2:-}" ] || { echo "welche Klassen?"; exit 1; }
    for w in $2; do case $w in netz|wlan|ton|usb|usb4|npu) ;; *) echo "keine Klasse: $w"; exit 1 ;; esac; done
    echo "$2" > "$F" && sync && echo "geschrieben: $(cat "$F") - jetzt neu starten"; exit $? ;;
  aus) rm -f "$F" && sync && echo "Datei weg - jetzt neu starten"; exit $? ;;
  pruefen) ;;
  *) sed -n '2,12p' "$0"; exit 1 ;;
esac
bad=0
pruefe() { if [ "$1" = 0 ]; then echo "ok    $2"; else echo "FAIL  $2"; bad=1; fi; }
stand() { sed -n "s/^treiberprozess $1 \([a-z]*\) ab .*/\1/p" $G; }
halter() { sed -n "s/^treiberprozess $1 .* prozess \([1-9][0-9]*\)$/\1/p" $G; }
mine=
if [ -n "${SSH_CONNECTION:-}" ]; then
  ip=$(echo "$SSH_CONNECTION" | cut -d ' ' -f 3)
  for n in /sys/class/net/*; do grep -qF "$ip" "$n/ultar_ipv4" 2> /dev/null && mine=$(cat "$n/ultar_pci"); done
fi
echo "-- Schalter: $(cat "$F" 2> /dev/null || echo keiner); $(grep '^dienste ab' $G)"
f0=$(sed -n 's/^dma-fehler: \([0-9]*\) .*/\1/p' /proc/ultar/iommu)
all=$(sed -n 's/^treiberprozess \([^ ]*\) .*/\1/p' $G)
[ -n "$all" ]; pruefe $? "Geräte bei Treiberprozessen: $(echo "$all" | grep -c .)"
grep "^treiberprozess" $G
for d in $all; do
  [ "$(stand "$d")" = arbeitet ]; pruefe $? "$d: sein Prozess arbeitet" || continue
  [ "$d" = "$mine" ] && { echo "--    $d: trägt diese Sitzung, wird nicht beendet"; continue; }
  p=$(halter "$d"); [ -n "$p" ] || { pruefe 1 "$d: Prozess nicht gefunden"; continue; }
  kill -9 "$p"; i=0
  while [ $i -lt 40 ]; do sleep 1; i=$((i + 1)); q=$(halter "$d"); [ -n "$q" ] && [ "$q" != "$p" ] && break; q=; done
  [ -n "$q" ]; pruefe $? "$d: nach dem Ende von $p wieder da, Prozess ${q:-keiner}, nach $i s"
done
[ "$(sed -n 's/^dma-fehler: \([0-9]*\) .*/\1/p' /proc/ultar/iommu)" = "$f0" ]; pruefe $? "keine DMA-Fehler dabei"
if [ $bad = 0 ]; then echo "GERAET-TREIBERPROZESS: ALLES OK"; else echo "GERAET-TREIBERPROZESS: FEHLER"; exit 1; fi
