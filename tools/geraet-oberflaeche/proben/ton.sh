#!/bin/sh
# ton.sh <datei.wav> [hz] [sekunden]: ein Dauerton (Rechteck, 8 kHz, 8 bit, ein Kanal), nur mit busybox. An seiner Höhe erkennt das Prüfgerät als
# Headset (`esp TON STAND`) die Musik des Laufs wieder.
f=$1; hz=${2:-523}; s=${3:-60}; n=$((8000 * s))
le() { i=0; v=$1; while [ $i -lt "$2" ]; do printf "\\$(printf %03o $((v % 256)))"; v=$((v / 256)); i=$((i + 1)); done; }
# eine Sekunde hat ganze Schwingungen: aneinandergereiht klingt sie ohne Knacken weiter
LC_ALL=C awk -v hz="$hz" 'BEGIN { for (i = 0; i < 8000; i++) printf "%c", int(i * hz / 4000) % 2 ? 188 : 68 }' > "$f.1s"
{ printf RIFF; le $((n + 36)) 4; printf 'WAVEfmt '; le 16 4; le 1 2; le 1 2; le 8000 4; le 8000 4; le 1 2; le 8 2; printf data; le $n 4
  i=0; while [ $i -lt "$s" ]; do cat "$f.1s"; i=$((i + 1)); done; } > "$f"
rm -f "$f.1s"
