#!/bin/sh
# "Files", its picker, Ultar Office, the text recognition and the drives at the installed device (OFFEN-PLAN 5.2b, 9.1, 9.2a,
# 9.2d, 9.3, 9.4, 9.8a, 9.8b, 9.9c, 9.18): lays the files the steps need into the documents of the person who is signed in, and
# says afterwards whether the steps did what they should. The steps: tools/geraet-oberflaeche/ablaeufe/dateien.txt, or by hand as
# in docs/archiv/integration/ultar-files.md, "Am Gerät". Run in a shell of the device (root, busybox).
#   sh geraet-dateien.sh vorbereiten <directory with gross.rar, mega.rar, foto.jpg, scan.pdf, Ultar-Wordprobe.docx>
#                                      (tools/geraet-oberflaeche/proben/dateien; FILM_MB=120 for films of 360 MB, 40 by default)
#   sh geraet-dateien.sh pruefen [number …]   every line begins with "OK", the last one is "GERAET-DATEIEN: ALLES OK"; "--": not
#                                      done yet. With numbers only those
#   sh geraet-dateien.sh platten <directory of the program platten>   a fingerprint of how every disk is divided (reads only)
#   sh geraet-dateien.sh weg           takes the folder "Geraetepruefung" away again
A=/data/ultar/areas/documents D=/data/ultar/areas/documents/Geraetepruefung rot=0 offen=0
[ -r /proc/ultar/geraet ] && [ -d $A ] || { echo "kein Ultar-Kern oder niemand angemeldet"; exit 1; }
ok() { echo "OK      $*"; }
nein() { echo "FEHLER  $*"; rot=1; }
fehlt() { echo "--      $*"; offen=$((offen + 1)); }
rauschen() { head -c "$1" /dev/urandom; }
inhalt() { cat "$1" 2> /dev/null; }
# <folder>: names and contents of all that is in it, as one line
summe() { (cd "$1" 2> /dev/null && find . | sort | while read -r f; do [ -f "$f" ] && sha256sum "$f" || echo "$f"; done | sha256sum | cut -c1-16); }

vorbereiten() {
  Q=${1:-.}
  for f in gross.rar mega.rar foto.jpg scan.pdf Ultar-Wordprobe.docx; do [ -f "$Q/$f" ] || { echo "$f fehlt in $Q"; exit 1; }; done
  wem=$(stat -c %u:%g $A); rm -rf $D; umask 007
  mkdir -p $D/1-Auswahl $D/2-Ziehen/hier $D/2-Ziehen/dort $D/3-Rar $D/3-Rar-zu-gross $D/4-Packen/Reise/leer $D/5-Freigeben $D/6-Text
  printf 'gewaehlt 4711' > $D/1-Auswahl/auswahl.txt; echo nicht > $D/1-Auswahl/andere.txt
  cp "$Q/Ultar-Wordprobe.docx" $D/1-Auswahl/brief.docx
  for i in 1 2 3 4; do echo "ziehen $i" > $D/2-Ziehen/hier/datei-$i.txt; done
  cp "$Q/gross.rar" $D/3-Rar/; cp "$Q/mega.rar" $D/3-Rar-zu-gross/
  # films do not get smaller: they go in as they are; the report does
  for i in 1 2 3; do rauschen $((${FILM_MB:-40} * 1000000)) > $D/4-Packen/Reise/film-$i.raw; done
  i=0; while [ $i -lt 2000 ]; do echo "Bericht über die Reise, Seite $i"; i=$((i + 1)); done > "$D/4-Packen/Reise/bericht über ägypten.txt"
  echo "für eine App" > $D/5-Freigeben/liste.txt
  cp "$Q/foto.jpg" "$Q/scan.pdf" $D/6-Text/
  chown -R "$wem" $D; find $D -type d -exec chmod 2770 {} \;; find $D -type f -exec chmod 660 {} \;
  sha256sum $D/1-Auswahl/brief.docx | cut -c1-64 > /data/geraet-dateien.brief
  sync; echo "VORBEREITET: $(find $D -type f | wc -l) Dateien, $(du -sm $D | cut -f1) MB in Dokumente › Geraetepruefung"
}

# 9.1: Settings has the folder that was chosen in the window of Files (the shell's socket: the settings of the person)
p91() {
  s=$(usettings --lang en --socket /run/ultar/bus/desktop.sock get search.file_places 2>&1)
  case "$s" in *Geraetepruefung*) ok "9.1 Einstellungen haben den gewaehlten Ordner: $s" ;; *) fehlt "9.1 Orte fuer die Dateisuche: ${s:-leer}" ;; esac
}
# 9.2a: the editor changed the file it was given, "Save as" made a new one, and the one beside it is as it was
p92a() {
  case "$(inhalt $D/1-Auswahl/auswahl.txt)" in
    'gewaehlt 4711') fehlt "9.2a der Editor hat auswahl.txt nicht geaendert" ;;
    'gewaehlt 4711 neu'*) ok "9.2a der Editor hat genau die gewaehlte Datei geaendert" ;;
    *) nein "9.2a auswahl.txt: $(head -c 60 $D/1-Auswahl/auswahl.txt)" ;; esac
  [ "$(inhalt $D/1-Auswahl/andere.txt)" = nicht ] || nein "9.2a die andere Datei hat sich geaendert"
  case "$(inhalt $D/1-Auswahl/auswahl-zwei.txt)" in
    *4711*neu*kopie*) ok "9.2a „Speichern unter“ hat eine neue Datei gemacht" ;;
    '') fehlt "9.2a auswahl-zwei.txt fehlt" ;;
    *) nein "9.2a auswahl-zwei.txt: $(head -c 60 $D/1-Auswahl/auswahl-zwei.txt)" ;; esac
  [ -z "$(find $D/1-Auswahl -name '.ultar-save*')" ] || nein "9.2a ein Rest blieb liegen"
}
# 9.2d: Ultar Office wrote a document where the person said; the one it opened is as it was
p92d() {
  n=$D/1-Auswahl/brief-neu.docx
  if [ ! -s $n ]; then fehlt "9.2d brief-neu.docx fehlt"
  elif unzip -p $n word/document.xml 2> /dev/null | grep -q 'Ultar war hier'; then ok "9.2d Ultar Office hat mit „Speichern unter“ gespeichert: brief-neu.docx"
  else nein "9.2d in brief-neu.docx steht der neue Text nicht"; fi
  [ "$(sha256sum < $D/1-Auswahl/brief.docx | cut -c1-64)" = "$(inhalt /data/geraet-dateien.brief)" ] || nein "9.2d das geoeffnete Dokument hat sich geaendert"
}
# 9.4: dragged from one window into the other: moved, not copied
p94() {
  v=0; for i in 1 2 3 4; do
    h=$D/2-Ziehen/hier/datei-$i.txt; d=$D/2-Ziehen/dort/datei-$i.txt
    [ -f $h ] && [ -f $d ] && nein "9.4 datei-$i.txt liegt zweimal da"
    [ ! -f $h ] && [ ! -f $d ] && nein "9.4 datei-$i.txt ist verschwunden"
    [ -f $d ] && { [ "$(cat $d)" = "ziehen $i" ] && v=$((v + 1)) || nein "9.4 datei-$i.txt hat anderen Inhalt"; }
  done
  [ $v -gt 0 ] && ok "9.4 $v Dateien von Fenster zu Fenster verschoben" || fehlt "9.4 nichts wurde gezogen"
}
# 9.8a: the large dictionary fits, the larger one leaves nothing behind
p98a() {
  if [ -f $D/3-Rar/gross/gross.bin ]; then
    [ "$(sha256sum < $D/3-Rar/gross/gross.bin | cut -c1-16)" = ccefbc9323e7d6fb ] && ok "9.8a gross.rar (256 MiB Woerterbuch) Byte fuer Byte entpackt" \
      || nein "9.8a gross.bin hat anderen Inhalt"
  else fehlt "9.8a gross.rar wurde nicht entpackt"; fi
  [ -z "$(find $D/3-Rar-zu-gross -type f ! -name mega.rar)" ] && ok "9.8a mega.rar (512 MiB) hinterlaesst nichts" || nein "9.8a Reste von mega.rar"
  speicher 9.8a
}
# 9.8b: the folder "Reise" as a ZIP, as a 7z with a password in parts and as a tar.zst, each unpacked again: the same names and contents
p98b() {
  p=$D/4-Packen; soll=$(summe $p/Reise)
  for a in "reise-zip reise-zip.zip 504b0304" "reise-sieben reise-sieben.7z.001 377abcaf271c" "reise-tar reise-tar.tar.zst 28b52ffd"; do
    set -- $a
    [ -s $p/$2 ] || { fehlt "9.8b $2 fehlt"; continue; }
    [ "$(head -c $((${#3} / 2)) $p/$2 | od -An -tx1 | tr -d ' \n')" = "$3" ] || nein "9.8b $2 beginnt nicht wie so ein Archiv"
    [ -d $p/$1 ] || { fehlt "9.8b $2 wurde nicht entpackt"; continue; }
    [ "$(summe $p/$1/Reise)" = "$soll" ] && ok "9.8b $2 gepackt und wieder entpackt: gleich ($(cat $p/$1.* | wc -c) Bytes)" || nein "9.8b $1 hat anderen Inhalt"
  done
  t=$(ls $p/reise-sieben.7z.0* 2> /dev/null | wc -l)
  if [ "$t" -gt 1 ]; then
    [ "$(stat -c %s $p/reise-sieben.7z.001)" = 104857600 ] && ok "9.8b $t Teile zu 100 MiB" || nein "9.8b der erste Teil hat $(stat -c %s $p/reise-sieben.7z.001) Bytes"
    grep -aq 'film-1.raw\|f.i.l.m.-.1' $p/reise-sieben.7z.0* && nein "9.8b die Namen stehen offen im verschluesselten Archiv" || ok "9.8b die Namen sind verborgen"
  fi
  speicher 9.8b
}
speicher() { # <number>: what the cell of Files took at most (its window is still open)
  g=$(find /sys/fs/cgroup -type d 2> /dev/null | grep -E '/(files|app-files)$' | head -n 1)
  if [ -n "$g" ]; then
    p=$(($(cat $g/memory.peak) >> 20)) m=$(($(cat $g/memory.max) >> 20))
    [ $p -lt $m ] && ok "$1 Speicher von Dateien: hoechstens $p von $m MiB" || nein "$1 Speicher von Dateien: $p von $m MiB"
  else fehlt "$1 Dateien ist zu: kein Speicherwert (Fenster offen lassen)"; fi
}
# 5.2b: what was read in the photo and in the scanned page, pasted into the editor and saved
p52b() {
  for f in foto scan; do
    t=$D/6-Text/$f.txt; [ -s $t ] || { fehlt "5.2b $f.txt fehlt"; continue; }
    n=0; for w in 'Lieferschein Nr. 20815' '01067 Dresden' '250 Schrauben M4' '12,40 Euro' 'Freitag zahlen'; do grep -qF "$w" $t && n=$((n + 1)); done
    [ $n = 5 ] && ok "5.2b $f: alle fuenf Zeilen gelesen" || nein "5.2b $f: $n von 5 Zeilen: $(tr '\n' '|' < $t | head -c 200)"
  done
}
platten() { # the drive service's own code reads them (examples/platten of ultar-volumed); nothing is written
  l=$("$1/platten" liste 2>&1 | grep -E '^PLATTE|^  teil')
  [ -n "$l" ] || { echo "FEHLER  $1/platten sagt nichts"; exit 1; }
  echo "$l"; echo "PLATTEN $(echo "$l" | grep -c '^PLATTE') $(echo "$l" | sha256sum | cut -c1-16)"
}

case "${1:-}" in
vorbereiten) vorbereiten "${2:-}" ;;
pruefen)
  [ -d $D ] || { echo "erst: sh geraet-dateien.sh vorbereiten"; exit 1; }
  shift; for n in ${*:-9.1 9.2a 9.2d 9.4 9.8a 9.8b 5.2b}; do
    case $n in 9.1) p91 ;; 9.2a) p92a ;; 9.2d) p92d ;; 9.4) p94 ;; 9.8a) p98a ;; 9.8b) p98b ;; 5.2b) p52b ;; *) nein "keine Pruefung $n" ;; esac
  done
  [ $rot = 0 ] || { echo "GERAET-DATEIEN: FEHLER"; exit 1; }
  [ $offen = 0 ] && echo "GERAET-DATEIEN: ALLES OK" || echo "GERAET-DATEIEN: $offen Schritte noch offen, sonst OK" ;;
platten) platten "${2:-.}" ;;
weg)
  rm -rf $D /data/geraet-dateien.brief
  usettings --lang en --socket /run/ultar/bus/desktop.sock reset search.file_places; echo "weg: $D" ;;
*) sed -n '2,14p' "$0"; exit 2 ;;
esac
