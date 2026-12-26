#!/bin/sh
# Sound over HDMI or DisplayPort on the installed device (OFFEN-PLAN 4.12; docs/technik/treiber.md): it is on from the start,
# unless `-ton` stands in \ultar\intel-display-mehr. Switches it off and on again, plays 2 s through the monitor's speakers
# and leaves it as it was; the picture stays. Run as root in a shell of the device (developer access); no hand needed, about
# 25 s, in which nothing else should play. (Off means that the sound service lets the monitor go; it takes it again with the
# next sound.) Copy the static program over first:
#   cargo build --release --target x86_64-unknown-linux-gnu -p ultar-call --example pcmtest   (RUSTFLAGS="-C target-feature=+crt-static")
#   sh geraet-ton-bild.sh [path of the program, default ./pcmtest]
# Expected last line: GERAET-TON-BILD: ALLES OK - or GERAET-TON-BILD: KEINER (no monitor here says it plays sound).
# Whether the tone (440 Hz) is heard, only an ear at the monitor knows: the script asks for it in one line.
P="${1:-./pcmtest}"; A=/proc/ultar/anzeige; S=/sys/bus/pci/drivers/intel-display/ultar_start; N=/dev/ultar/pcm-bild
[ -x "$P" ] && [ -w "$S" ] && [ "$(id -u)" = 0 ] || { echo "kein Ultar-Kern, keine Intel-Anzeige, nicht root, oder $P fehlt"; exit 1; }
bad=0
pruefe() { if [ "$1" = 0 ]; then echo "ok    $2"; else echo "FAIL  $2"; bad=1; fi; }
bilder() { sed -n 's/^bildschirm-an=//p' $A; }
# whether the switch is on, in the kernel's words ("..., also ton grafik")
ton() { sed -n 's/^intel-display-start=.*, also //p' $A | tr ' ' '\n' | grep -qx ton && echo an || echo aus; }
warte() { # <seconds> <command...>: until it succeeds
  n=$1; shift
  while [ "$n" -gt 0 ]; do "$@" 2> /dev/null && return 0; sleep 1; n=$((n - 1)); done
  return 1
}
weg() { ! test -c $N; }
# the way there in the kernel's words: the picture that takes sound along, the codec's plugs, the one the monitor is at
worte() { grep -aE "\[hda\] (codec|no codec)|\[intel-display\].*sound" /proc/ultar/protokoll | tail -4 | sed 's/^/      /'; }
vorher=$(ton); wort=$(cat "$S"); b0=$(bilder); f0=$(sed -n 's/^dma-fehler: \([0-9]*\) .*/\1/p' /proc/ultar/iommu)
echo "-- vorher: Treiber $wort, Ton $vorher"
[ "$vorher" = an ] && grep -q "^ton-bild=" $A && { test -c $N; pruefe $? "Tonknoten ab dem Start, ohne dass jemand schaltet"; }
echo -ton > "$S" || { echo "GERAET-TON-BILD: FEHLER der Schalter nimmt das Wort nicht"; exit 1; }
warte 5 weg; pruefe $? "aus: kein Tonknoten"
# (the sound service looks every five seconds what is there)
sleep 6
echo +ton > "$S"
if ! warte 8 grep -q "^ton-bild=" $A; then
  [ "$vorher" = an ] || echo -ton > "$S"
  worte
  echo "GERAET-TON-BILD: KEINER"; exit 0
fi
grep "^ton-bild=" $A
warte 5 test -c $N; pruefe $? "Tonknoten $N"
worte
echo "-- jetzt 2 s Ton (440 Hz) am Bildschirm"
"$P" $N --output-only; pruefe $? "Ton im Takt des Bildschirms"
[ "$(bilder)" = "$b0" ]; pruefe $? "das Bild blieb"
if [ "$vorher" = aus ]; then
  echo -ton > "$S"; warte 5 weg; pruefe $? "wieder aus, kein Tonknoten"
fi
[ "$(ton) $(cat "$S")" = "$vorher $wort" ]; pruefe $? "Schalter wie vorher: Ton $vorher"
[ "$(sed -n 's/^dma-fehler: \([0-9]*\) .*/\1/p' /proc/ultar/iommu)" = "$f0" ]; pruefe $? "keine DMA-Fehler"
if [ $bad = 0 ]; then echo "GERAET-TON-BILD: ALLES OK"; else echo "GERAET-TON-BILD: FEHLER"; exit 1; fi
