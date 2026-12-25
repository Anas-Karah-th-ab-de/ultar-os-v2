#!/bin/sh
# "Files", its picker and Ultar Office at the installed device (OFFEN-PLAN 9.1, 9.2a, 9.2b, 9.2d, 9.3, 9.4, 9.8a, 9.8b): lays the
# files the hand steps need into the documents of the person who is signed in, and says afterwards whether the steps did what they
# should. The steps themselves: docs/archiv/integration/ultar-files.md, section "Am Gerät". Run in a shell of the device (root).
#   sh geraet-dateien.sh vorbereiten <directory with gross.rar and mega.rar>
#   sh geraet-dateien.sh pruefen       every line begins with "OK", the last one is "GERAET-DATEIEN: ALLES OK"; "--": not done yet
#   sh geraet-dateien.sh weg           takes the folder "Geraetepruefung" away again
A=/data/ultar/areas/documents D=/data/ultar/areas/documents/Geraetepruefung rot=0 offen=0
[ -r /proc/ultar/geraet ] && [ -d $A ] || { echo "kein Ultar-Kern oder niemand angemeldet"; exit 1; }
ok() { echo "OK      $*"; }
nein() { echo "FEHLER  $*"; rot=1; }
fehlt() { echo "--      $*"; offen=$((offen + 1)); }
rauschen() { head -c "$1" /dev/urandom; }
case "${1:-}" in
vorbereiten)
  Q=${2:-.}
  [ -f "$Q/gross.rar" ] && [ -f "$Q/mega.rar" ] || { echo "gross.rar oder mega.rar fehlt in $Q"; exit 1; }
  wem=$(stat -c %u:%g $A); rm -rf $D; umask 007
  mkdir -p $D/1-Auswahl $D/2-Ziehen/hier $D/2-Ziehen/dort $D/3-Rar $D/3-Rar-zu-gross $D/4-Packen/Reise $D/5-Freigeben
  printf 'gewaehlt 4711' > $D/1-Auswahl/auswahl.txt; echo nicht > $D/1-Auswahl/andere.txt
  for i in 1 2 3 4; do echo "ziehen $i" > $D/2-Ziehen/hier/datei-$i.txt; done
  cp "$Q/gross.rar" $D/3-Rar/; cp "$Q/mega.rar" $D/3-Rar-zu-gross/
  for i in 1 2 3; do rauschen 120000000 > $D/4-Packen/Reise/film-$i.raw; done
  i=0; while [ $i -lt 2000 ]; do echo "Bericht ueber die Reise, Seite $i"; i=$((i + 1)); done > $D/4-Packen/Reise/bericht.txt
  echo "fuer eine App" > $D/5-Freigeben/liste.txt
  chown -R "$wem" $D; find $D -type d -exec chmod 2770 {} \;; find $D -type f -exec chmod 660 {} \;
  sync; echo "VORBEREITET: $(find $D -type f | wc -l) Dateien, $(du -sm $D | cut -f1) MB in Dokumente › Geraetepruefung" ;;
pruefen)
  [ -d $D ] || { echo "erst: sh geraet-dateien.sh vorbereiten"; exit 1; }
  # 9.1: Settings has the folder that was chosen in the window of Files (the shell's socket: the settings of the person)
  s=$(usettings --lang en --socket /run/ultar/bus/desktop.sock get search.file_places 2>&1)
  case "$s" in *Geraetepruefung*) ok "9.1 Einstellungen haben den gewaehlten Ordner: $s" ;; *) fehlt "9.1 Orte fuer die Dateisuche: ${s:-leer}" ;; esac
  # 9.2a: the editor changed the file it was given, "Save as" made a new one
  case "$(cat $D/1-Auswahl/auswahl.txt)" in
    'gewaehlt 4711') fehlt "9.2a der Editor hat auswahl.txt nicht geaendert" ;;
    *4711*neu*) ok "9.2a der Editor hat genau die gewaehlte Datei geaendert" ;;
    *) nein "9.2a auswahl.txt: $(head -c 60 $D/1-Auswahl/auswahl.txt)" ;; esac
  [ "$(cat $D/1-Auswahl/andere.txt)" = nicht ] || nein "9.2a die andere Datei hat sich geaendert"
  # 9.2d: Ultar Office wrote a document where the person said
  n=$(find $D/1-Auswahl -name '*.docx' -size +1k | wc -l)
  [ "$n" -gt 0 ] && ok "9.2d Ultar Office hat gespeichert: $(cd $D/1-Auswahl && ls *.docx | head -n 1)" || fehlt "9.2d kein Dokument in 1-Auswahl"
  # 9.4: dragged from one window into the other: moved, not copied
  v=0; for i in 1 2 3 4; do
    h=$D/2-Ziehen/hier/datei-$i.txt; d=$D/2-Ziehen/dort/datei-$i.txt
    [ -f $h ] && [ -f $d ] && nein "9.4 datei-$i.txt liegt zweimal da"
    [ ! -f $h ] && [ ! -f $d ] && nein "9.4 datei-$i.txt ist verschwunden"
    [ -f $d ] && { [ "$(cat $d)" = "ziehen $i" ] && v=$((v + 1)) || nein "9.4 datei-$i.txt hat anderen Inhalt"; }
  done
  [ $v -gt 0 ] && ok "9.4 $v Dateien von Fenster zu Fenster verschoben" || fehlt "9.4 nichts wurde gezogen"
  # 9.8a: the large dictionary fits, the larger one leaves nothing behind
  if [ -f $D/3-Rar/gross/gross.bin ]; then
    [ "$(sha256sum < $D/3-Rar/gross/gross.bin | cut -c1-16)" = ccefbc9323e7d6fb ] && ok "9.8a gross.rar (256 MiB Woerterbuch) Byte fuer Byte entpackt" \
      || nein "9.8a gross.bin hat anderen Inhalt"
  else fehlt "9.8a gross.rar wurde nicht entpackt"; fi
  [ -z "$(find $D/3-Rar-zu-gross -type f ! -name mega.rar)" ] && ok "9.8a mega.rar (512 MiB) hinterlaesst nichts" || nein "9.8a Reste von mega.rar"
  # 9.8b: the folder as 7z, within the memory of the app
  z=$(find $D/4-Packen -name '*.7z*' | head -n 1)
  if [ -n "$z" ]; then
    b=$(cat $D/4-Packen/*.7z* | wc -c); [ "$(head -c 6 "$z" | od -An -tx1 | tr -d ' \n')" = 377abcaf271c ] && [ "$b" -gt 360000000 ] \
      && ok "9.8b $(basename "$z"): $((b / 1000000)) MB" || nein "9.8b $(basename "$z") ist kein ganzes 7z ($b Bytes)"
  else fehlt "9.8b nichts gepackt"; fi
  g=$(find /sys/fs/cgroup -type d 2> /dev/null | grep -E '/(files|app-files)$' | head -n 1)
  if [ -n "$g" ]; then
    p=$(($(cat $g/memory.peak) >> 20)) m=$(($(cat $g/memory.max) >> 20))
    [ $p -lt $m ] && ok "9.8a, 9.8b Speicher von Dateien: hoechstens $p von $m MiB" || nein "9.8a, 9.8b Speicher von Dateien: $p von $m MiB"
  else fehlt "Dateien ist zu: kein Speicherwert (Fenster offen lassen)"; fi
  [ $rot = 0 ] || { echo "GERAET-DATEIEN: FEHLER"; exit 1; }
  [ $offen = 0 ] && echo "GERAET-DATEIEN: ALLES OK" || echo "GERAET-DATEIEN: $offen Schritte noch offen, sonst OK" ;;
weg) rm -rf $D && usettings --lang en --socket /run/ultar/bus/desktop.sock reset search.file_places; echo "weg: $D" ;;
*) sed -n '2,8p' "$0"; exit 2 ;;
esac
