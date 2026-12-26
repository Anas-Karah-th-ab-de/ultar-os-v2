#!/bin/sh
# "Files", its picker, Ultar Office, the text recognition and the drives at the installed device (OFFEN-PLAN 5.2b, 9.1, 9.2a,
# 9.2d, 9.3, 9.4, 9.8a, 9.8b, 9.9b, 9.9c, 9.13, 9.18): lays the files the steps need into the documents of the person who is signed in, and
# says afterwards whether the steps did what they should. The steps: tools/geraet-oberflaeche/ablaeufe/dateien.txt, or by hand as
# in docs/archiv/integration/ultar-files.md, "Am Gerät". Run in a shell of the device (root, busybox).
#   sh geraet-dateien.sh vorbereiten <directory with gross.rar, mega.rar, foto.jpg, scan.pdf, Ultar-Wordprobe.docx>
#                                      (tools/geraet-oberflaeche/proben/dateien; FILM_MB=120 for films of 360 MB; 36 by default: two parts)
#   sh geraet-dateien.sh pruefen [number …]   every line begins with "OK", the last one is "GERAET-DATEIEN: ALLES OK"; "--": not
#                                      done yet. With numbers only those
#   sh geraet-dateien.sh entpackt <folder> [seconds]   waits until 9.8a, 9.8b have unpacked everything there
#   sh geraet-dateien.sh platten <directory of the program platten>   a fingerprint of how every disk is divided (reads only)
#   sh geraet-dateien.sh stick <what>  the one partition of the test stick that may be lost, see below
#   sh geraet-dateien.sh weg           takes the folder "Dateiprobe" away again
A=/data/ultar/areas/documents D=/data/ultar/areas/documents/Dateiprobe rot=0 offen=0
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
  for i in 1 2 3; do rauschen $((${FILM_MB:-36} * 1000000)) > $D/4-Packen/Reise/film-$i.raw; done
  i=0; while [ $i -lt 2000 ]; do echo "Bericht über die Reise, Seite $i"; i=$((i + 1)); done > "$D/4-Packen/Reise/bericht über ägypten.txt"
  echo "für eine App" > $D/5-Freigeben/liste.txt
  cp "$Q/foto.jpg" "$Q/scan.pdf" $D/6-Text/
  chown -R "$wem" $D; find $D -type d -exec chmod 2770 {} \;; find $D -type f -exec chmod 660 {} \;
  sha256sum $D/1-Auswahl/brief.docx | cut -c1-64 > /data/geraet-dateien.brief
  sync; echo "VORBEREITET: $(find $D -type f | wc -l) Dateien, $(du -sm $D | cut -f1) MB in Dokumente › Dateiprobe"
}

# 9.1: Settings has the folder that was chosen in the window of Files (the settings of the person who is signed in)
p91() {
  s=$(usettings --lang en --socket /run/ultar/bus/system.sock get search.file_places 2>&1)
  case "$s" in *Dateiprobe*) ok "9.1 Einstellungen haben den gewaehlten Ordner: $s" ;; *) fehlt "9.1 Orte fuer die Dateisuche: ${s:-leer}" ;; esac
}
# 9.2a: the editor changed the file it was given, "Save as" made a new one, and the one beside it is as it was
p92a() {
  case "$(inhalt $D/1-Auswahl/auswahl.txt)" in
    'gewaehlt 4711') fehlt "9.2a der Editor hat auswahl.txt nicht geaendert" ;;
    'gewaehlt 4711neu'*) ok "9.2a der Editor hat genau die gewaehlte Datei geaendert" ;;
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
# <folder> [seconds]: waits until everything is unpacked there (the notice is gone after four seconds); "gross": the one of 9.8a
entpackt() {
  wo=$D/4-Packen/$1/Reise soll=$(groesse $D/4-Packen/Reise) i=0
  [ "$1" != gross ] || { wo=$D/3-Rar/gross soll="1 Dateien, 269486096 Bytes"; }
  until [ -d "$wo" ] && [ "$(groesse "$wo")" = "$soll" ]; do
    i=$((i + 1)); [ $i -lt "${2:-100}" ] || { nein "$1: $(groesse "$wo" 2> /dev/null) statt $soll"; return; }; sleep 1
  done
  sleep 3; ok "$1 ist entpackt, nach etwa $i s"
}
groesse() { find "$1" -type f -exec stat -c %s {} + | awk '{ s += $1 } END { print NR " Dateien, " s + 0 " Bytes" }'; }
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
# <directory>: takes `platten` (examples/platten of ultar-volumed) to where the user of the drive service reaches it
W=/data/geraet-dateien-stick PL=/sys/kernel/ultar/platten
holen() {
  rm -rf $W; mkdir $W && chmod 755 $W && cp "$1/platten" $W/ && chmod 755 $W/platten || { echo "platten fehlt in $1"; exit 1; }
}
p() { $W/platten "$@" 2>&1; }
platten() { # the drive service's own code reads them; nothing is written
  W=$W-liste; holen "$1"; l=$(p liste | grep -E '^PLATTE|^  teil'); rm -rf $W
  [ -n "$l" ] || { echo "FEHLER  $1/platten sagt nichts"; exit 1; }
  echo "$l"; echo "PLATTEN $(echo "$l" | grep -c '^PLATTE') $(echo "$l" | sha256sum | cut -c1-16)"
}

# 9.9b, 9.9d, 9.13: the steps in the window "Datenträger" touch only what is called PROBE there, and that is the one partition
# with the file `ultar-probestick` in its top folder (as for geraet-stick.sh). EVERYTHING ON IT IS LOST.
#   stick anfang <directory of platten>   takes it when exactly one drive carries the file, can be pulled and is in a GPT; calls it
#                                         PROBE and writes down all the others: how they lie and what files they hold. After a
#                                         run that was cut off it first makes the partition what it was
#   stick gross|modell     its size in MiB; how the name begins that "Datenträger" gives the stick (the title of a question
#                          has it): its model, and for one that names none what it is
#   stick ist <pattern>    waits up to a minute until its line in the list of the drive service looks like that
#   stick schreibt|liest <word>   a file of the person on it
#   stick marke            the marker again, after it was formatted
#   stick fremd <image>    lays a partition over it that another system encrypted (fremd-luks.sh)
#   stick zurueck          deletes it and makes it a FAT drive with the marker again (what the next `anfang` does after a cut)
#   stick ende             it is a FAT drive with the marker again, has its old name, and all the others are as they were
teil() { p liste | awk -v d="$u" -v s="$mib" '$1 == "PLATTE" { hier = ($2 == d) } hier && $1 == "teil" && $2 == s'; }
andere() {
  p liste | awk -v d="$u" -v s="$mib" '$1 == "PLATTE" { hier = ($2 == d); print $2, $4 }
    $1 == "teil" && !(hier && ($2 == s || $4 == "Free")) { $6 = $7 = ""; print }'
  for o in /media/"$u"-*; do
    [ "$o" = "/media/$n" ] || find "$o" -type f -exec stat -c '%n %s %Y' {} \; 2> /dev/null | sort
  done
}
unberuehrt() { # [seconds]: all others are as they were; a change of the table takes them away for a moment
  i=0; until andere > $W/jetzt; cmp -s $W/andere $W/jetzt || [ $i -ge "${1:-0}" ]; do i=$((i + 2)); sleep 2; done
  cmp -s $W/andere $W/jetzt || { nein "etwas anderes hat sich geaendert:"; diff $W/andere $W/jetzt | head -n 20; return 1; }
}
marke() { : > "/media/$n/ultar-probestick" && sync && ok "die Kennung ist wieder da" || nein "die Kennung laesst sich nicht schreiben"; }
stick_zurueck() { # after a run that was cut off: the same place and size, FAT32, with the marker and the old name
  read -r n u mib gross < $W/wer
  unberuehrt 20 || { echo "Es steckt nicht der Stick, an dem ein Lauf abbrach: nichts geschehen (soll das so sein: rm -r $W)"; exit 1; }
  if [ ! -f "/media/$n/ultar-probestick" ]; then
    case "$(teil)" in *" Free "*) ;; *) p weg "$u" "$mib" ;; esac
    p anlegen "$u" "$mib" "$gross" fat32 PROBE; marke
  fi
  stick_ende; [ $rot = 0 ] || exit 1
}
stick_anfang() {
  [ ! -r $W/wer ] || stick_zurueck
  n=; k=0; for d in /media/*; do [ -f "$d/ultar-probestick" ] && { n=${d#/media/}; k=$((k + 1)); }; done
  [ $k = 1 ] || { echo "$k Laufwerke mit der Datei ultar-probestick, gebraucht wird genau eines"; exit 1; }
  u=$(sed -n "s/^ort $n \([^ ]*\)$/\1/p" $PL); mib=$((${n##*-} / 2048))
  grep -q "^platte ${u:-?} .* wechsel frei$" $PL && [ "$n" = "$u-$((mib * 2048))" ] \
    || { echo "$n ist keine Partition eines Sticks, nichts geschehen"; exit 1; }
  holen "$1"
  case "$(p liste | grep "^PLATTE $u ")" in *" frei Gpt "*) ;; *) echo "$u hat keine GPT, nichts geschehen"; exit 1 ;; esac
  gross=$(teil | awk '{ print $3 }'); [ "${gross:-0}" -ge 1100 ] || { echo "$n ist zu klein (${gross:-?} MiB, noetig 1100)"; exit 1; }
  teil | sed 's/^[^[]*\[\(.*\)\] \[[^]]*\]$/\1/' > $W/name; andere > $W/andere; echo "$n $u $mib $gross" > $W/wer
  case "$(p umbenennen "$u" "$mib" PROBE)" in *"Ok(Done)") ;; *) echo "liess sich nicht PROBE nennen"; exit 1 ;; esac
  k=$(p liste | grep -c '\[PROBE\]'); [ "$k" = 1 ] || { echo "$k Partitionen heissen PROBE, nichts weiter"; exit 1; }
  echo "STICK BEREIT: $n, $(wc -l < $W/andere) Zeilen ueber alle anderen notiert"
}
stick_ende() {
  case "$(teil)" in *" $gross Files Fat eingehaengt "*) ok "wieder ein FAT-Laufwerk mit $gross MiB" ;; *) nein "am Ende: $(teil)" ;; esac
  p umbenennen "$u" "$mib" "$(cat $W/name)" > /dev/null
  unberuehrt 20 && ok "alle anderen Partitionen liegen, wie sie lagen, und ihre Dateien auch"
  [ -f "/media/$n/ultar-probestick" ] || nein "ultar-probestick fehlt"
  [ $rot = 1 ] || rm -rf $W
}
stick_fremd() {
  cp "$1" $W/fremd.img && chmod 644 $W/fremd.img && [ $(($(stat -c %s $W/fremd.img) >> 20)) -lt "$gross" ] || { nein "$1 fehlt oder ist zu gross"; return; }
  for o in $(sed -n "s/^ort \([^ ]*\) $u$/\1/p" $PL); do p zu "$o" > /dev/null; done
  case "$(p abbild "$u" "$mib" $W/fremd.img)" in *"Ok("*) ok "eine fremde verschluesselte Partition liegt an ihrer Stelle" ;; *) nein "nicht geschrieben" ;; esac
  rm -f $W/fremd.img
}
stick() {
  was=$1; shift; [ "$was" = anfang ] && { stick_anfang "$@"; return; }
  read -r n u mib gross < $W/wer || { echo "erst: stick anfang"; exit 1; }
  case $was in
  gross) echo "$gross" ;;
  modell) m=$(p liste | sed -n "s/^PLATTE $u .* \[\(.*\)\]$/\1/p"); echo "${m:-USB-Speicher}" ;;
  ist) i=0; until teil | grep -Eq "$1"; do i=$((i + 1)); [ $i -lt 30 ] || break; sleep 2; done
    teil | grep -Eq "$1" && ok "$(teil)" || nein "gesucht $1, da ist: $(teil)" ;;
  schreibt) case "$(p person "/media/$n" "$1")" in *"Ok(\"$1\")") ok "eine Person schreibt „$1“ darauf" ;; *) nein "schreiben geht nicht" ;; esac ;;
  liest) i=0; until [ -f "/media/$n/person.txt" ] || [ $i -ge 30 ]; do i=$((i + 1)); sleep 2; done
    [ "$(inhalt "/media/$n/person.txt")" = "$1" ] && ok "ihre Datei ist da: $1" || nein "person.txt: $(inhalt "/media/$n/person.txt")" ;;
  marke) marke ;;
  fremd) stick_fremd "$1" ;;
  ende) stick_ende ;;
  zurueck) rm -f "/media/$n/ultar-probestick"; stick_zurueck ;;
  *) nein "stick $was?" ;;
  esac
  [ $rot = 0 ] && echo "STICK: OK" || { echo "STICK: FEHLER"; exit 1; }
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
entpackt) entpackt "$2" "${3:-}" ;;
platten) platten "${2:-.}" ;;
stick) shift; stick "$@" ;;
weg)
  rm -rf $D /data/geraet-dateien.brief
  usettings reset search.file_places; echo "weg: $D"
  [ ! -r $W/wer ] || stick_zurueck ;;
*) sed -n '2,16p' "$0"; exit 2 ;;
esac
