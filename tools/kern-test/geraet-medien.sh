#!/bin/sh
# Bilder, Medien, Drucken und Ultar Office am Gerät (OFFEN-PLAN 9.7a, 9.12, 11.4, 11.20): legt Prüfdateien in die Ordner der
# Person, öffnet sie und liest danach ab, was die Apps daraus gemacht haben. Läuft in Ultar als root, nur busybox, jemand ist
# angemeldet; daneben liegt der Ordner `proben` (tools/kern-test/geraet-medien-proben.py):
#   sh geraet-medien.sh vor             Prüfdateien hinlegen (Ultar-…, sonst nichts)
#   sh geraet-medien.sh auf <probe>     text | film | drucken | word | excel | powerpoint | ablehnen: öffnet die App damit
#   sh geraet-medien.sh zeit            misst Dokument und Tabelle gegen die Vorgaben (9.14): 112 Seiten, 100 000 Zeilen
#   sh geraet-medien.sh nach            je Nummer eine Zeile „OK“, „FEHLT“ (Handgriff noch nicht getan) oder „FEHLER“
#   sh geraet-medien.sh weg             die Prüfdateien und was aus ihnen entstand wieder entfernen
# Letzte Zeile von `nach`: „GERAET-MEDIEN: ALLES OK“, sonst wie viele Zeilen fehlen. Die Handgriffe dazwischen stehen in
# docs/technik/apps.md („Dateien, Bilder, Medien und Drucken am Gerät prüfen“).
A="${WURZEL:-}/data/ultar/areas"; H="${WURZEL:-}/data/ultar/desktop"; D="${WURZEL:-}/data/ultar/print"
B=/run/ultar/bus/system.sock; Q=$(cd "$(dirname "$0")" && pwd)/proben; M=$A/documents/.ultar-medien-anfang
sag() { echo "geraet-medien: $*"; }
ende() { echo "GERAET-MEDIEN: FEHLER ($*)"; exit 1; }
[ -d "$A/documents" ] || ende "kein Ultar OS oder niemand angemeldet ($A/documents fehlt)"
ort() { case $1 in *.png) echo media-pictures ;; *.mp4 | *.sup) echo media-videos ;; *) echo documents ;; esac; }
# <Dienst>: was die App seit `vor` ins Protokoll schrieb
log() { ulog query --service "$1" --since "$(cat "$M" 2> /dev/null || echo 0)" --limit 1000 2> /dev/null; }
probe() { # <Datei>: der Weg der Prüfdatei in den Ordnern der Person
  echo "$A/$(ort "$1")/$1"
}

vor() {
  [ -d "$Q" ] || ende "der Ordner proben fehlt neben dem Skript"
  for f in "$Q"/Ultar-*; do
    n=${f##*/}; o=$A/$(ort "$n")
    [ -d "$o" ] || ende "$o fehlt"
    cp "$f" "$o/$n" && chown "$(stat -c %u:%g "$o")" "$o/$n" && chmod 660 "$o/$n" || ende "$n nicht abgelegt"
    sag "$n liegt in $(ort "$n")"
  done
  echo "$(date +%s)000" > "$M"; chmod 600 "$M"
  sag "bereit"
}

auf() {
  case $1 in
    text) set -- images media-pictures/Ultar-Textprobe.png ;;
    film) set -- media media-videos/Ultar-Filmprobe.mp4 ;;
    drucken) set -- editor documents/Ultar-Druckprobe.txt ;;
    word) set -- office-suite documents/Ultar-Wordprobe.docx ;;
    excel) set -- office-suite documents/Ultar-Excelprobe.xlsx ;;
    powerpoint) set -- office-suite documents/Ultar-Powerpointprobe.pptx ;;
    ablehnen) set -- office-suite documents ;;  # (keine Datei: der Start muss es sagen)
    *) ende "auf: text, film, drucken, word, excel, powerpoint oder ablehnen" ;;
  esac
  ulaunch --lang de start "$1" "files://$2" || ende "$1 startet nicht (ulaunch ohne Adresse? dann in „Dateien“ doppelt klicken)"
}

fehlt=0
urteil() { # <0: belegt> <Text, wenn belegt> <Text sonst>
  if [ "$1" = 0 ]; then echo "OK      $2"; else echo "FEHLT   $3"; fehlt=$((fehlt + 1)); fi
}
kante() { od -An -tu1 -j"$2" -N4 "$1" | awk '{ print (($1 * 256 + $2) * 256 + $3) * 256 + $4 }'; }  # <png> <Stelle>
gross() { echo "$(kante "$1" 16)x$(kante "$1" 20)"; }
im_paket() { unzip -p "$1" "$2" 2> /dev/null | grep -c "$3"; }

nach() {
  [ -f "$M" ] || ende "erst: sh geraet-medien.sh vor"
  n=$(log app-images | sed -n 's/.*ultar-images: text read: \([0-9]*\) lines.*/\1/p' | tail -n 1)
  [ "${n:-0}" -ge 3 ]; urteil $? "9.7a Text im Bild gelesen: $n Zeilen" "9.7a Text im Bild (${n:-nicht gelesen}): $(log app-images | grep -o 'text not read: .*' | tail -n 1)"
  # played to its end: 12.0 s, 300 pictures, 12.0 s of sound taken
  f=$(log app-media | sed -n 's/.*played to its end: \([0-9]*\)[.0-9]* s, \([0-9]*\) pictures, \([0-9]*\)[.0-9]* s of sound.*/\1 \2 \3/p' | tail -n 1)
  set -- $f; [ "${1:-0}" -ge 11 ] && [ "${2:-0}" -ge 200 ] && [ "${3:-0}" -ge 11 ]
  urteil $? "9.7a Film bis zum Ende: $1 s, $2 Bilder, $3 s Ton vom Tondienst angenommen" "9.7a Film nicht bis zum Ende oder ohne Ton (${f:-nichts im Protokoll})"
  p=$(probe Ultar-Textprobe.png); neu=
  for f in "${p%.png}"\ \(*.png; do [ -f "$f" ] && neu=$f; done
  [ -n "$neu" ] && [ "$(gross "$neu")" != "$(gross "$p")" ] && [ "$(gross "$p")" = 1200x800 ]
  urteil $? "9.12 Zuschnitt als neue Datei: ${neu##*/} $(gross "$neu" 2> /dev/null), das Original bleibt 1200x800" "9.12 kein Zuschnitt neben dem Original"
  w=$(find "$H" -name wallpaper.rgb -newer "$M" 2> /dev/null | head -n 1); a=$(usettings --socket "$B" get appearance.wallpaper.mode 2> /dev/null)
  [ -n "$w" ] && echo "$a" | grep -q custom
  urteil $? "9.12 eigenes Bild als Hintergrund (Einstellung $a)" "9.12 kein eigener Hintergrund (Einstellung ${a:-?})"
  [ "$(im_paket "$(probe Ultar-Wordprobe.docx)" word/document.xml 'Ultar war hier')" -ge 1 ]
  urteil $? "11.4 Word-Datei geändert und gespeichert" "11.4 „Ultar war hier“ steht nicht in Ultar-Wordprobe.docx"
  x=$(probe Ultar-Excelprobe.xlsx); [ "$(im_paket "$x" 'xl/worksheets/sheet1.xml' '>4711<')" -ge 1 ]
  urteil $? "11.4 Excel-Datei geändert und gespeichert" "11.4 4711 steht nicht in Ultar-Excelprobe.xlsx"
  [ "$(im_paket "$(probe Ultar-Powerpointprobe.pptx)" ppt/slides/slide1.xml 'Ultar war hier')" -ge 1 ]
  urteil $? "11.4 PowerPoint-Datei geändert und gespeichert" "11.4 „Ultar war hier“ steht nicht in Ultar-Powerpointprobe.pptx"
  log app-office-suite | grep -q 'desk.office-suite.error.address'
  urteil $? "11.4 Ablehnung gemeldet (die Mitteilung selbst: Bildschirmfoto)" "11.4 keine Ablehnung (sh geraet-medien.sh auf ablehnen)"
  grep -q 'ipps://' "$D"/printers2.state 2> /dev/null
  urteil $? "11.20 Drucker verschlüsselt eingerichtet (die Aufträge zeigt der Ersatzdrucker selbst)" "11.20 kein verschlüsselter Drucker eingerichtet"
  [ $fehlt = 0 ] || { echo "GERAET-MEDIEN: $fehlt Zeilen fehlen"; exit 1; }
  echo "GERAET-MEDIEN: ALLES OK"
}

# Die Prüfungen tests/latency.rs von Dokument und Tabelle als je ein Programm (tools/kern-test/buero-zeit.sh proben)
zeit() {
  w="${WURZEL:-}/data/geraet-buero-zeit"; rm -rf "$w"; mkdir "$w" && chmod 700 "$w" || ende "kein Platz unter /data"
  for p in dokument tabelle; do
    cp "$Q/zeit-$p" "$w/" 2> /dev/null && chmod 700 "$w/zeit-$p" || ende "proben/zeit-$p fehlt (tools/kern-test/buero-zeit.sh)"
    TMPDIR="$w" "$w/zeit-$p" --nocapture --test-threads=1 > "$w/aus" 2>&1; r=$?
    grep -E '^ZEIT|^typing|^cold|^PageDown|budget|panicked' "$w/aus"
    urteil $r "9.14 $p: alle Zeiten in der Vorgabe" "9.14 $p: eine Zeit liegt über der Vorgabe (Zeilen darüber)"
  done
  rm -rf "$w"
  [ $fehlt = 0 ] || { echo "GERAET-MEDIEN: $fehlt Zeiten zu lang"; exit 1; }
  echo "GERAET-MEDIEN: ZEITEN OK"
}

weg() {
  for f in "$A"/documents/Ultar-*probe* "$A"/media-pictures/Ultar-Textprobe* "$A"/media-videos/Ultar-Filmprobe* "$M"; do
    [ -f "$f" ] && rm "$f" && sag "entfernt: ${f##*/}"
  done
}

case "${1:-}" in
  vor | nach | zeit | weg) "$1" ;;
  auf) auf "${2:-}" ;;
  *) sed -n '2,12p' "$0"; exit 2 ;;
esac
