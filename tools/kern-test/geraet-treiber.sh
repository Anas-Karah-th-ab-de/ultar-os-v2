#!/bin/sh
# What the drivers still owe on the installed device, in one run without a hand (OFFEN-PLAN 4.21, 4.1a, 4.7d, 4.2b, 4.7b, 4.5a):
# counters before and after, five seconds of tone, three of the microphone, a picture copied by the graphics unit. Run as root in
# a shell of the device (developer access) five minutes after the start, nobody playing or recording; about 2 minutes. Copy the static
# programs over first (RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --target x86_64-unknown-linux-gnu):
#   -p ultar-call --example pcmtest   and   -p ultar-hal-gfx --example xeblit
#   sh geraet-treiber.sh [directory of the programs, default .] [number ...]      default: all six, the harmless ones first
# Every line is on the disk (geraet-treiber.log beside the programs) before the next step begins: a computer that stops costs only the step
# it stopped in; go on with the numbers that are missing. 4.7b says something only when a USB keyboard or mouse was used since the start,
# under a kernel with the feature xhci-irq. Expected last line: GERAET-TREIBER: ALLES OK ("--": nothing to judge here).
P=${1:-.}; [ $# -gt 0 ] && shift
[ $# -gt 0 ] || set -- 4.21 4.1a 4.7d 4.2b 4.7b 4.5a
G=/proc/ultar/geraet A=/proc/ultar/anzeige Z=/proc/ultar/gruppen R=/proc/ultar/rechenzeit L=$P/geraet-treiber.log
[ -r $G ] && [ "$(id -u)" = 0 ] || { echo "kein Ultar-Kern oder nicht root"; exit 1; }
bad=0
sage() { echo "$*" | tee -a "$L"; sync; }
pruefe() { if [ "$1" = 0 ]; then sage "ok    $2"; else sage "FAIL  $2"; bad=1; fi; }
ereignis() { sed -n "s/^ereignisse.* $1:\([0-9]*\).*/\1/p" $Z; }
wecken() { awk -v n="$1" '$8 == n {s += $5} END {print s + 0}' $R; } # wake-ups of all threads of the program
laeuft() { [ -x "$P/$1" ] || { sage "FAIL  $2: das Programm $P/$1 fehlt"; bad=1; return 1; }; }

firmware() {
  t=$(sed -n 's/^intel-gt-start=//p' $A)
  case "$t" in
    ready,*) sage "--    4.21 Grafikkern: noch kein Programm hat ihn benutzt (nach 4.5a noch einmal: 4.21)" ;;
    running:*GuC*) pruefe 0 "4.21 Grafikkern: $t" ;;
    *) pruefe 1 "4.21 Grafikkern: ${t:-keine Zeile intel-gt-start}" ;;
  esac
  w=$(cat /proc/ultar/wlan)
  case "$w" in ''|none*|*'firmware none'*) r=1 ;; *) r=0 ;; esac
  pruefe $r "4.21 WLAN: $(echo "$w" | grep -E "^(driver|device|firmware|none)" | tr '\n' ' ')"
}
mikrofon() {
  # nobody records: no card may deliver (until 25.12.2026 the USB microphone ran from the start on)
  e0=$(ereignis ton); sleep 10; e1=$(ereignis ton)
  [ $((${e1:-0} - ${e0:-0})) -lt 50 ]; pruefe $? "4.1a in Ruhe: $((${e1:-0} - ${e0:-0})) Tonereignisse in 10 s (erwartet: unter 50)"
  laeuft pcmtest 4.1a || return
  n=$(ls /dev/ultar/mic-usb* /dev/ultar/pcm-usb* 2> /dev/null | head -1)
  [ -n "$n" ] || { sage "--    4.1a: kein USB-Mikrofon"; return; }
  o=$("$P/pcmtest" "$n" --nur-aufnehmen --sekunden=3); r=$?
  pruefe $r "4.1a $n: $(echo "$o" | tr '\n' ' ')"
}
ton() {
  a=$(sed -n 's/^ton-irq=0x[0-9a-f]* \([0-9]*\)$/\1/p' $G)
  [ -n "$a" ] || { sage "--    4.7d: $(grep '^ton-irq' $G) ($(grep -c 'ton.*karte\|snd' /proc/ultar/pci-griffe) am Treiberprozess)"; return; }
  laeuft pcmtest 4.7d || return
  o=$("$P/pcmtest" /dev/ultar/pcm --output-only --sekunden=5 | tail -1)
  b=$(sed -n 's/^ton-irq=0x[0-9a-f]* \([0-9]*\)$/\1/p' $G)
  [ "$o" = "PCM: ALLES OK" ] && [ $((b - a)) -ge 100 ]; pruefe $? "4.7d fünf Sekunden Ton: $((b - a)) Unterbrechungen (erwartet: ab 100), $o"
}
bluetooth() {
  [ "$(wecken ultar-btd)" != 0 ] || { sage "--    4.2b: ultar-btd laeuft nicht"; return; }
  a=$(wecken ultar-btd); sleep 60; b=$(wecken ultar-btd)
  [ $((b - a)) -le 60 ]; pruefe $? "4.2b ultar-btd in Ruhe: $((b - a)) Weckungen in 60 s (erwartet: höchstens 60)"
}
xhci() {
  z=$(sed -n 's/^xhci-irq=//p' $G)
  case "$z" in *' '*) ;; *) sage "--    4.7b: xhci-irq=$z"; return ;; esac
  # shellcheck disable=SC2086
  set -- $z
  [ $(($2 + $4)) -gt 0 ] || { sage "--    4.7b: $1 Unterbrechungen, noch kein Bericht (Tastatur oder Maus benutzen)"; return; }
  [ "$3" = 0 ]; pruefe $? "4.7b $1 Unterbrechungen: $2 Berichte angekuendigt, $4 kurz davor gelesen, $3 verpasst (erwartet: 0)"
}
kopie() {
  laeuft xeblit 4.5a || return
  "$P/xeblit" /dev/fb0 60 > "$L.xeblit" 2>&1; cat "$L.xeblit" | tee -a "$L"; sync
  grep -q "^XEBLIT: OK" "$L.xeblit"; r=$?
  # (where the kernel found the screen for the GPU, and what went wrong on the way; it has no dmesg)
  sage "$(grep -aE '\[intel-gt\] (screen|.*(hang|reset|fault|lost))|\[iommu\] (fault|DMA)' /proc/ultar/protokoll | tail -6)"
  pruefe $r "4.5a Bildkopie durch die Grafikeinheit"
}
sage "== $(date -u +%FT%TZ) $(uname -r) nach $(cut -d. -f1 /proc/uptime) s"
for n in "$@"; do
  sage "-- $n"
  case $n in
    4.21) firmware ;; 4.1a) mikrofon ;; 4.7d) ton ;; 4.2b) bluetooth ;; 4.7b) xhci ;; 4.5a) kopie ;;
    *) sage "FAIL  $n: keine solche Nummer"; bad=1 ;;
  esac
done
if [ $bad = 0 ]; then sage "GERAET-TREIBER: ALLES OK"; else sage "GERAET-TREIBER: FEHLER"; exit 1; fi
