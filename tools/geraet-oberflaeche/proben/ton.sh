#!/bin/sh
# ton.sh <datei.wav> [hz] [sekunden]: ein Dauerton (Rechteck, 8 kHz, 8 bit, ein Kanal), nur mit busybox. An seiner Höhe erkennt das Prüfgerät als
# Headset (`esp TON STAND`) die Musik des Laufs wieder.
f=$1; hz=${2:-523}; s=${3:-60}; n=$((8000 * s)); t=${TMPDIR:-/tmp}/ton.$$
le() { i=0; v=$1; while [ $i -lt "$2" ]; do printf "\\$(printf %03o $((v % 256)))"; v=$((v / 256)); i=$((i + 1)); done; }
# eine Sekunde hat ganze Schwingungen: verdoppelt klingt sie ohne Knacken weiter, und es braucht nur wenige Prozesse
LC_ALL=C awk -v hz="$hz" 'BEGIN { for (i = 0; i < 8000; i++) printf "%c", int(i * hz / 4000) % 2 ? 188 : 68 }' > "$t"
k=1; while [ $k -lt "$s" ]; do cat "$t" "$t" > "$t.2"; mv "$t.2" "$t"; k=$((k * 2)); done
{ printf RIFF; le $((n + 36)) 4; printf 'WAVEfmt '; le 16 4; le 1 2; le 1 2; le 8000 4; le 8000 4; le 1 2; le 8 2; printf data; le $n 4
  head -c $n "$t"; } > "$f"
rm -f "$t"
