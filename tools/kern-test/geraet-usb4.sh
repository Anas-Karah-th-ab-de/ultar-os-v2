#!/bin/sh
# USB4 on the installed device with a dock or a drive at a USB-C port (OFFEN-PLAN 4.10, B5; docs/archiv/integration/usb4.md): the
# manager starts, finds the device, its PCIe parts wait for a yes, come after it and leave after a no. Run as root in a
# shell of the device (developer access); no hand needed once the dock is plugged in, about 1 min.
#   sh geraet-usb4.sh [seconds to wait for the dock, default 20]
# Expected last line: GERAET-USB4: ALLES OK - or GERAET-USB4: KEIN DOCK (the host routers run, nothing is plugged in).
# A drive mounted from the dock is written out and let go of by the no at the end; close its files before.
N=${1:-20}; C=/sys/kernel/ultar/usb4; P=/proc/ultar/usb4; I=/proc/ultar/iommu
[ -r $C ] && [ "$(id -u)" = 0 ] || { echo "kein Ultar-Kern oder nicht root"; exit 1; }
bad=0
pruefe() { if [ "$1" = 0 ]; then echo "ok    $2"; else echo "FAIL  $2"; bad=1; fi; }
fehler() { sed -n 's/^dma-fehler: \([0-9]*\) .*/\1/p' $I; }
geraete() { ls /sys/bus/pci/devices | sort; }
warte() { # <seconds> <command...>: until it succeeds
  n=$1; shift
  while [ "$n" -gt 0 ]; do "$@" > /dev/null 2>&1 && return 0; sleep 1; n=$((n - 1)); done
  return 1
}
f0=$(fehler)
echo start > $C; pruefe $? "Verwalter gestartet"
! grep -q "state=failed\|state=stopped" $P; pruefe $? "alle Host-Router laufen: $(grep -c state=running $P)"
echo "pcie ask" > $C
warte "$N" grep -q "^device " $C || { grep "^domain\|^  port" $P; [ $bad = 0 ] && echo "GERAET-USB4: KEIN DOCK" || echo "GERAET-USB4: FEHLER"; exit $bad; }
sleep 2; grep "^device " $C
id=$(sed -n 's/^device \([0-9a-f]*\) .*/\1/p' $C | head -1)
grep -q "^tunnel usb3 .* on" $P; pruefe $? "USB3-Tunnel: $(grep -c '^tunnel usb3 .* on' $P)"
grep "^tunnel dp" $P || echo "--    kein DP-Tunnel (kein Bildschirm am Dock)"
if ! grep -q "^device $id waits" $C; then echo "forbid $id" > $C; warte 15 grep -q "^device $id waits" $C; fi
grep -q "^device $id waits" $C && ! grep -q "^tunnel pcie .* on" $P; pruefe $? "ohne Ja kein PCIe-Tunnel"
vorher=$(geraete)
echo "allow $id" > $C; pruefe $? "Ja zu $id"
warte 15 grep -q "^device $id on" $C; pruefe $? "PCIe-Tunnel steht"
warte 15 grep -q "steckplatz .* belegt" /proc/ultar/pcie; sleep 3
neu=$(geraete | grep -vxF "$vorher")
[ -n "$neu" ]; pruefe $? "Geraete hinter dem Tunnel: $(echo $neu)"
for d in $neu; do echo "--    $d $(cat /sys/bus/pci/devices/$d/vendor):$(cat /sys/bus/pci/devices/$d/device) $(cat /sys/bus/pci/devices/$d/ultar_state)"; done
echo "forbid $id" > $C; pruefe $? "Nein zu $id"
warte 20 sh -c '! grep -q "^tunnel pcie .* on" /proc/ultar/usb4'; pruefe $? "PCIe-Tunnel weg"
sleep 2; [ "$(geraete)" = "$vorher" ]; pruefe $? "die Geraete dahinter sind abgemeldet"
[ "$(fehler)" = "$f0" ]; pruefe $? "keine DMA-Fehler"
grep "^log " $P | tail -12
if [ $bad = 0 ]; then echo "GERAET-USB4: ALLES OK"; else echo "GERAET-USB4: FEHLER"; exit 1; fi
