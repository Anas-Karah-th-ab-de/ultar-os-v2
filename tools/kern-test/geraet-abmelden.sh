#!/bin/sh
# Takes the kernel's drivers off their devices and gives them back while the system runs, on the installed device
# (OFFEN-PLAN 3.20, docs/archiv/integration/kernel-device-interfaces.md, „Teardown“): for the devices QEMU has no model of. Run as root in a shell of
# the device (developer access); no hand needed, about 5 s a round. The network card this shell came over is left alone.
#   sh geraet-abmelden.sh [rounds] [driver ...]      default: 10 rounds, intel-npu usb4 gen-iwl gen-ixgbe
# `intel-display` only when named, and only while no program draws (else: belegt). Expected last line: GERAET-ABMELDEN: ALLES OK
R=10; case "${1:-}" in [0-9]*) R=$1; shift;; esac
[ $# -gt 0 ] || set -- intel-npu usb4 gen-iwl gen-ixgbe
B=/sys/bus/pci; I=/proc/ultar/iommu
[ -r $B/drivers/intel-npu/ultar_unbind ] && [ -w /proc/ultar ] 2> /dev/null || [ "$(id -u)" = 0 ] || { echo "kein Ultar-Kern oder nicht root"; exit 1; }
mine=
if [ -n "${SSH_CONNECTION:-}" ]; then
  ip=$(echo "$SSH_CONNECTION" | cut -d ' ' -f 3)
  for n in /sys/class/net/*; do grep -qF "$ip" "$n/ultar_ipv4" 2> /dev/null && mine=$(cat "$n/ultar_pci"); done
fi
puffer() { sed -n 's/^dma-puffer: \([0-9]*\) .*/\1/p' $I; }
fehler() { sed -n 's/^dma-fehler: \([0-9]*\) .*/\1/p' $I; }
frei() { sed -n 's/^MemFree: *\([0-9]*\) kB/\1/p' /proc/meminfo; }
bad=0
meldung() { echo "FAIL  $1"; bad=1; }
runde() { # <driver> <device>: once off and on again
  echo "$2" 2> /dev/null > "$B/drivers/$1/unbind" || { meldung "$1 $2: abmelden abgelehnt ($(cat "$B/devices/$2/ultar_probe"))"; return 1; }
  [ "$(cat "$B/devices/$2/ultar_state")" = unbound ] || { meldung "$1 $2: nicht abgemeldet"; return 1; }
  grep -q '^bus_master=off' "$B/devices/$2/ultar_health" || { meldung "$1 $2: Bus-Master noch an"; return 1; }
  echo "$2" 2> /dev/null > "$B/drivers/$1/bind" || { meldung "$1 $2: binden scheitert ($(cat "$B/devices/$2/ultar_probe"))"; return 1; }
  [ "$(cat "$B/devices/$2/ultar_state")" = bound ] || { meldung "$1 $2: nicht wieder gebunden"; return 1; }
}
for t in "$@"; do
  seen=0
  for d in "$B/drivers/$t"/0000:*; do
    [ -e "$d" ] || continue
    dev=${d##*/}; seen=1
    if [ "$dev" = "$mine" ] || [ "0000:$mine" = "$dev" ]; then echo "--    $t $dev: ueber diese Karte kommt diese Sitzung, ausgelassen"; continue; fi
    # the first round makes what stays for good (the page behind unused graphics addresses, a table of the domain)
    runde "$t" "$dev" || continue
    sleep 1; p0=$(puffer); f0=$(fehler); m0=$(frei); n=0
    while [ $n -lt "$R" ] && runde "$t" "$dev"; do n=$((n + 1)); done
    sleep 1; p1=$(puffer); f1=$(fehler); m1=$(frei)
    [ $n = "$R" ] || continue
    [ "$p1" -le "$p0" ] || meldung "$t $dev: $p0 -> $p1 DMA-Puffer"
    [ "$f1" = "$f0" ] || meldung "$t $dev: $((f1 - f0)) DMA-Fehler"
    [ $((m0 - m1)) -le 8192 ] || meldung "$t $dev: $((m0 - m1)) KiB weniger frei"
    echo "ok    $t $dev: $n Runden, DMA-Puffer $p0 -> $p1, frei $m0 -> $m1 KiB, $(grep -E '^(link|probe)=' "$d/ultar_health" | tr '\n' ' ')"
  done
  [ $seen = 1 ] || echo "--    $t: kein Geraet (oder ein Treiberprozess haelt es: /proc/ultar/pci-griffe)"
done
grep -h "nicht bestaetigt\|zurueckgehalten" $I
if [ $bad = 0 ]; then echo "GERAET-ABMELDEN: ALLES OK"; else echo "GERAET-ABMELDEN: FEHLER"; exit 1; fi
