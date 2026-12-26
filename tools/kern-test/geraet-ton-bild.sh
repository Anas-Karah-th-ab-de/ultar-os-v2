#!/bin/sh
# Sound over HDMI or DisplayPort on the installed device (OFFEN-PLAN 4.12; docs/archiv/integration/intel-display.md): switches
# the sound of the Intel display engine on for this session, plays 2 s through the monitor's speakers and switches it off
# again; the picture stays. Run as root in a shell of the device (developer access); no hand needed, about 15 s. The sound
# service gives the monitor up while this runs only if the monitor is not its output. Copy the static program over first:
#   cargo build --release --target x86_64-unknown-linux-gnu -p ultar-call --example pcmtest   (RUSTFLAGS="-C target-feature=+crt-static")
#   sh geraet-ton-bild.sh [path of the program, default ./pcmtest]
# Expected last line: GERAET-TON-BILD: ALLES OK - or GERAET-TON-BILD: KEINER (no monitor here says it plays sound).
# Whether the tone (440 Hz) is heard, only an ear at the monitor knows: the script asks for it in one line.
P="${1:-./pcmtest}"; A=/proc/ultar/anzeige; S=/sys/bus/pci/drivers/intel-display/ultar_start; N=/dev/ultar/pcm-bild
[ -x "$P" ] && [ -w "$S" ] && [ "$(id -u)" = 0 ] || { echo "kein Ultar-Kern, keine Intel-Anzeige, nicht root, oder $P fehlt"; exit 1; }
bad=0
pruefe() { if [ "$1" = 0 ]; then echo "ok    $2"; else echo "FAIL  $2"; bad=1; fi; }
bilder() { sed -n 's/^bildschirm-an=//p' $A; }
warte() { # <seconds> <command...>: until it succeeds
  n=$1; shift
  while [ "$n" -gt 0 ]; do "$@" 2> /dev/null && return 0; sleep 1; n=$((n - 1)); done
  return 1
}
vorher=$(cat "$S"); b0=$(bilder); f0=$(sed -n 's/^dma-fehler: \([0-9]*\) .*/\1/p' /proc/ultar/iommu)
echo "-- vorher: $vorher"
echo +ton > "$S" || { echo "GERAET-TON-BILD: FEHLER der Schalter nimmt das Wort nicht"; exit 1; }
if ! warte 8 grep -q "^ton-bild=" $A; then
  echo -ton > "$S"; dmesg 2> /dev/null | grep -E "intel-display.*(sound|eld)|hda.*bild" | tail -5
  echo "GERAET-TON-BILD: KEINER"; exit 0
fi
grep "^ton-bild=" $A
warte 5 test -c $N; pruefe $? "Tonknoten $N"
# the way there in the kernel's words: the picture that takes sound along, the codec's plugs, the one the monitor is at
dmesg 2> /dev/null | grep -E "\[hda\] (codec|no codec)|\[intel-display\].*sound" | tail -4 | sed 's/^/      /'
echo "-- jetzt 2 s Ton (440 Hz) am Bildschirm"
"$P" $N --output-only; pruefe $? "Ton im Takt des Bildschirms"
[ "$(bilder)" = "$b0" ]; pruefe $? "das Bild blieb"
echo -ton > "$S"; pruefe $? "wieder aus"
warte 5 sh -c "! test -c $N"; pruefe $? "Tonknoten weg"
[ "$(cat "$S")" = "$vorher" ]; pruefe $? "Schalter wie vorher"
[ "$(sed -n 's/^dma-fehler: \([0-9]*\) .*/\1/p' /proc/ultar/iommu)" = "$f0" ]; pruefe $? "keine DMA-Fehler"
if [ $bad = 0 ]; then echo "GERAET-TON-BILD: ALLES OK"; else echo "GERAET-TON-BILD: FEHLER"; exit 1; fi
