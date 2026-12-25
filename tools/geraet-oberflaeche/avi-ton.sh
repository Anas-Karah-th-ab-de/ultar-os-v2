#!/bin/sh
# Was in einem Video der Kamera-App steckt (AVI, Bilder als JPEG, Ton 16 bit, ein Kanal, 48 kHz): avi-ton.sh <datei>
# Eine Zeile: „bilder 41, ton 5.0 s, lauteste Stelle 7999, 440 Hz“. Läuft in Ultar, nur busybox.
od -An -v -tu1 "$1" | awk '
{ for (i = 1; i <= NF; i++) { b = $i + 0
    if (rest > 0) { rest--
      if (halb == "") { halb = b; continue }
      v = halb + 256 * b; halb = ""; if (v > 32767) v -= 65536
      n++; if (v > laut) laut = v; if (v > 200 && unten) { unten = 0; wellen++ } if (v < -200) unten = 1
      continue }
    if (feld) { groesse += b * mal; mal *= 256; if (!--feld) { rest = groesse; halb = "" } continue }
    w = w " " b; if (length(w) > 16) w = substr(w, index(substr(w, 2), " ") + 1)
    if (w ~ / 48 49 119 98$/ && !ende) { feld = 4; groesse = 0; mal = 1; w = "" }
    if (w ~ / 48 48 100 99$/ && !ende) bilder++
    if (w ~ / 105 100 120 49$/) ende = 1 } }
END { printf "bilder %d, ton %.1f s, lauteste Stelle %d, %d Hz\n", bilder, n / 48000, laut, n ? wellen * 48000 / n + 0.5 : 0 }'
