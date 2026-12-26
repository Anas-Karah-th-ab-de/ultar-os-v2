#!/bin/sh
# Text from pictures on the installed device (OFFEN-PLAN 5.2b, 5.7; docs/technik/helfer.md): run in a shell of the device
# itself (developer access). Reads the pages beside it with the models of the device, says how long a page takes and how
# much memory that needs, and compares what was read; changes nothing. Under a minute.
#   sh geraet-text.sh <folder with the program lesen and the pages *.png>      MODELS=<dir> (default /usr/lib/ultar/ocr)
# The program: cargo build --release -p ultar-ocr --example lesen --target x86_64-unknown-linux-gnu (static, as every program of
# the image); the pages: cargo test --release -p ocr-e2e with ULTAR_OCR_PAGES=<folder>.
# Expected: every line begins with "OK", the last one is "GERAET-TEXT: ALLES OK"; "OK, Speicher nicht gemessen": the kernel names
# no highest value of a process (VmHWM), so nothing is said about the memory (G1, 26.12.2026: "0 MB" passed as good until then).
D=${1:-.}; M=${MODELS:-/usr/lib/ultar/ocr}
rot=0 ende="ALLES OK"
ok() { echo "OK      $*"; }
nein() { echo "FEHLER  $*"; rot=1; }
[ -x "$D/lesen" ] || { echo "$D/lesen fehlt"; exit 1; }
[ -f "$M/find.onnx" ] || { echo "keine Modelle in $M"; exit 1; }
A=${TMPDIR:-/tmp}/geraet-text.$$
"$D/lesen" "$M" "$D"/*.png > "$A" 2>&1 || nein "lesen endete mit einem Fehler"
grep -a "^loaded in" "$A" | sed 's/^/        /'
n=$(ls "$D"/*.png | wc -l); z=$(sed -n 's/^LESEN: [0-9]* Bilder, \([0-9]*\) Zeilen.*/\1/p' "$A")
[ "${z:-0}" -ge $((n * 4)) ] && ok "5.7 $n Seiten, $z Zeilen gefunden" || nein "5.7 $n Seiten, nur ${z:-0} Zeilen"
# (the pages hold these lines; one of them is on its side, one upside down)
for w in "Rechnung Nr. 4711 vom 02.12.2026" "Ultar OS 2.0 runs on your own hardware"; do
  k=$(grep -acF "$w" "$A"); [ "$k" -ge 1 ] && ok "5.7 gelesen, $k-mal: $w" || nein "5.7 nicht gelesen: $w"
done
s=$(awk '/^LESEN:/ {for (i = 1; i < NF; i++) if ($i == "Bild") print $(i + 1)}' "$A"); m=$(sed -n 's/^LESEN:.* Speicher bis \([0-9]*\) MB.*/\1/p' "$A")
awk -v s="${s:-99}" 'BEGIN {exit !(s <= 10)}' && ok "5.7 je Seite $s s" || nein "5.7 je Seite ${s:-?} s (hoechstens 10)"
if [ "${m:-9999}" = 0 ]; then echo "--      5.7 Speicher nicht gemessen: der Kern nennt keinen Hoechstwert (VmHWM)"; ende="OK, Speicher nicht gemessen"
elif [ "${m:-9999}" -le 512 ]; then ok "5.7 Speicher bis $m MB"; else nein "5.7 Speicher ${m:-?} MB (hoechstens 512)"; fi
[ $rot = 0 ] && echo "GERAET-TEXT: $ende" || { sed 's/^/        /' "$A" | head -60; echo "GERAET-TEXT: FEHLER"; }
rm -f "$A"; exit $rot
