#!/bin/sh
# Personen, „wird gespeichert“, gebaute Apps und Datensicherung am Gerät (OFFEN-PLAN 1.6, 9.15, 11.13, 11.23). Läuft in Ultar
# als root, nur busybox.
# Je Prüfung OK oder FEHLER, letzte Zeile „PERSONEN <teil>: ALLES OK“.
#
#   gesperrt       niemand ist angemeldet: keine App läuft, keine startet (1.6)
#   vorher         legt Dateien in die Dokumente der angemeldeten Person und auf den Stick, merkt sich ihre Prüfsummen
#   aufraeumen     ohne Handgriff: der Papierkorb leert sich von selbst (1.6)
#   gespeichert    „x“ und „y“ stehen vorn in personen-gross.txt auf dem Stick, sonst ist alles gleich (9.15)
#   stick          nach der ersten Sicherung: verschlüsselt, nichts lesbar (11.23)
#   aendern        ändert eine Datei, löscht eine (vor der zweiten Sicherung)
#   zurueck        nach dem Zurückholen: der alte Stand Byte für Byte und mit seinem Datum im neuen Ordner, der heutige unberührt (11.23)
#   gebaut         die gebaute App ist eingebaut, ihre Tabelle liegt in den Dokumenten (11.13)
#   allein <name>  als zweite Person angemeldet: nichts von der ersten ist da (1.6)
#   entfernt       nach „Entfernen, Dateien behalten“: ihre Dateien liegen beim Verwalter, ihr Ordner ist fort (1.6)
#   weg            räumt alles weg, was hier angelegt wurde
#
# WURZEL=<ordner>: ein nachgebauter Baum statt des Geräts (Probe des Skripts).
R=${WURZEL:-}; WAS=${1:-}; F=0
export ULTAR_BUS_SOCKET="${ULTAR_BUS_SOCKET:-/run/ultar/bus/system.sock}" # ohne ihn antwortet usettings nicht
A=$R/data/ultar/areas; D=$A/documents; T=$A/trash; W=$R/data/ultar/personen-probe; P=$R/data/ultar/people
S=Kirschbaum-7421; GROSS=7000000; DAMALS="2024-02-29 12:34:56"
ok() { echo "OK          $*"; }
nein() { echo "FEHLER      $*"; F=$((F + 1)); }
gleich() { [ -f "$1" ] && [ "$(md5sum <"$1")" = "$(cat "$W/$2" 2>/dev/null)" ]; }
merke() { md5sum <"$1" >"$W/$2"; }
eigen() { chown "${2:-805}:836" "$1" 2>/dev/null; if [ -d "$1" ]; then chmod 2770 "$1"; else chmod 660 "$1"; fi; }
tage() { echo $(($(date +%s) - $1 * 86400)); }
bilanz() { if [ $F = 0 ]; then echo "PERSONEN $WAS: ALLES OK"; else echo "PERSONEN $WAS: $F FEHLER"; fi; exit $F; }

gesperrt() {
  n=$(ulaunch list 2>/dev/null | awk -F'\t' '$6 == "running"' | wc -l)
  if [ "$n" = 0 ]; then ok "keine App läuft"; else nein "$n Apps laufen, obwohl niemand angemeldet ist"; fi
  a=$(ulaunch --lang de start editor 2>&1); r=$?
  case "$r:$a" in
    0:*) nein "der Editor startete ohne Person"; ulaunch stop editor >/dev/null 2>&1 ;;
    *"Niemand ist angemeldet"*) ok "abgelehnt: $a" ;;
    *) nein "abgelehnt, aber anders als erwartet: $a" ;;
  esac
}

vorher() {
  mkdir -p "$W" "$D/personen-ordner/tief" || { nein "die Dokumente sind nicht da: ist jemand angemeldet?"; return; }
  eigen "$D/personen-ordner"; eigen "$D/personen-ordner/tief"
  { echo "$S"; date; head -c 3000 /dev/urandom | md5sum; } >"$D/personen-geheim.txt"
  head -c 3000000 /dev/urandom >"$D/personen-ordner/tief/personen-zwei.bin"
  printf 'Artikel;Code;Bestand;Lieferant\nSchraube M4;0040123;120;Muster\nMutter M4;0040124;35;Muster\nScheibe;0040125;viele;Muster\n' \
    >"$D/personen-lager.csv"
  for f in personen-geheim.txt personen-ordner/tief/personen-zwei.bin personen-lager.csv; do eigen "$D/$f"; done
  touch -d "$DAMALS" "$D/personen-geheim.txt"; stat -c %Y "$D/personen-geheim.txt" >"$W/zeit"
  if stat -c %y "$D/personen-geheim.txt" | grep -q "^$DAMALS"; then ok "eine Datei behält das Datum, das man ihr gibt"
  else nein "das gegebene Datum hält nicht: $(stat -c %y "$D/personen-geheim.txt")"; fi
  merke "$D/personen-geheim.txt" eins; merke "$D/personen-ordner/tief/personen-zwei.bin" zwei
  if [ -s "$W/zwei" ] && [ -s "$D/personen-lager.csv" ]; then ok "Dateien liegen bereit"; else nein "Dateien fehlen"; fi
  rm -f "$W/stick"
  for m in "$R"/media/*/; do
    yes "Zeile auf dem Stick" 2>/dev/null | head -c "$GROSS" 2>/dev/null >"${m}personen-gross.txt"
    # FAT und exFAT kennen keine Besitzer, der Kern merkt sie sich bis zum Abziehen: was root anlegt, wäre sonst schreibgeschützt
    [ "$(wc -c <"${m}personen-gross.txt")" = "$GROSS" ] && { eigen "${m}personen-gross.txt"; echo "$m" >"$W/stick"; break; }
  done 2>/dev/null
  if [ -s "$W/stick" ]; then ok "Stick: $(cat "$W/stick")"; umbenannt "$(cat "$W/stick")personen-gross.txt"
  else nein "kein beschreibbarer Stick unter /media (für 9.15 und 11.23)"; fi
}

geschrieben() { awk '{ s += $10 } END { print int(s / 2) }' /proc/diskstats; } # KB, alle Datenträger seit dem Start
umbenannt() { # bis 25.12.2026 schrieb der Kern auf FAT und exFAT die ganze Datei noch einmal
  [ -z "$R" ] || return 0
  sync; v=$(geschrieben); mv "$1" "$1.neu" && mv "$1.neu" "$1"; sync; n=$(($(geschrieben) - v))
  if [ -f "$1" ] && [ "$n" -lt $((GROSS / 2048)) ]; then ok "zweimal umbenannt, $n KB geschrieben"
  else nein "umbenannt, aber $n KB geschrieben (die Datei hat $((GROSS / 1024)) KB)"; fi
}

gespeichert() {
  g="$(cat "$W/stick" 2>/dev/null)personen-gross.txt"; n=$(wc -c <"$g")
  if [ "$(head -c 2 "$g")" = xy ] && [ "$n" = $((GROSS + 2)) ]; then ok "beide Buchstaben sind auf dem Stick, nichts fehlt"
  else nein "$g: $n Bytes, vorn $(head -c 2 "$g") statt xy"; fi
}

aufraeumen() { # die Dateien gehören einer App, nicht der Person: genau das blieb früher liegen
  for n in "$T/files" "$T/info"; do [ -d "$n" ] || { mkdir -p "$n"; eigen "$n"; }; done
  for n in alt:40 neu:1; do
    w=${n%:*}; echo "$w" >"$T/files/personen-$w"
    printf '[Trash Info]\nPath=documents/personen-%s\nDeletionDate=%s\n' "$w" "$(tage "${n#*:}")" >"$T/info/personen-$w.trashinfo"
    eigen "$T/files/personen-$w" 20003; eigen "$T/info/personen-$w.trashinfo" 20003
  done
  usettings set privacy.auto_clean.trash true >/dev/null || nein "die Einstellung ließ sich nicht setzen"
  i=0; while [ -e "$T/files/personen-alt" ] && [ "$i" -lt 20 ]; do sleep 1; i=$((i + 1)); done
  if [ -e "$T/files/personen-alt" ] || [ -e "$T/info/personen-alt.trashinfo" ]; then
    nein "vor 40 Tagen Gelöschtes liegt nach $i s noch da (heute schon einmal gelaufen? dann nach einem Neustart)"
  else ok "vor 40 Tagen Gelöschtes ging nach $i s"; fi
  if [ -e "$T/files/personen-neu" ]; then ok "gestern Gelöschtes bleibt"; else nein "gestern Gelöschtes ist weg"; fi
  usettings reset privacy.auto_clean.trash >/dev/null
  rm -f "$T"/files/personen-neu "$T"/info/personen-neu.trashinfo
}

stick() {
  n=0
  for s in "$R"/media/*/Ultar-Backup/*; do # der Ordner je Sicherung
    [ -f "$s/config" ] || continue
    n=$((n + 1)); v=$(find "$s/snapshots" -type f | wc -l)
    ok "$s: $v Fassungen, $(du -sh "$s" | cut -f1)"
    if grep -rqs "$S" "$s" || grep -rqs "personen-geheim" "$s" || find "$s" -name '*personen*' | grep -q .; then
      nein "Inhalt oder Namen stehen lesbar auf dem Laufwerk"
    else ok "weder Inhalt noch Dateinamen sind lesbar"; fi
  done
  [ "$n" -gt 0 ] || nein "keine Sicherung auf einem Laufwerk unter /media"
}

aendern() {
  echo "geändert" >>"$D/personen-geheim.txt" && rm -f "$D/personen-ordner/tief/personen-zwei.bin"
  merke "$D/personen-geheim.txt" drei
  if [ ! -e "$D/personen-ordner/tief/personen-zwei.bin" ]; then ok "eine Datei geändert, eine gelöscht"; else nein "nicht gelöscht"; fi
}

zurueck() {
  z=$(find "$D" -mindepth 2 -name personen-geheim.txt | while read -r f; do stat -c '%Z %n' "$f"; done | sort -n | tail -1 | cut -d' ' -f2-)
  [ -n "$z" ] || { nein "kein zurückgeholter Ordner in den Dokumenten"; return; }
  z=${z%/*}; ok "zurückgeholt nach ${z#"$D"/}"
  if gleich "$z/personen-geheim.txt" eins; then ok "die geänderte Datei im alten Stand"; else nein "die geänderte Datei ist nicht der alte Stand"; fi
  if [ "$(stat -c %Y "$z/personen-geheim.txt")" = "$(cat "$W/zeit")" ]; then ok "sie trägt ihr Datum von damals"
  else nein "sie trägt ein anderes Datum: $(stat -c %y "$z/personen-geheim.txt")"; fi
  if gleich "$z/personen-ordner/tief/personen-zwei.bin" zwei; then ok "die gelöschte Datei ist wieder da"; else nein "die gelöschte Datei fehlt oder ist anders"; fi
  if gleich "$D/personen-geheim.txt" drei; then ok "die heutige Datei blieb, wie sie ist"; else nein "die heutige Datei wurde verändert"; fi
}

gebaut() {
  l=$(ulaunch list 2>/dev/null | awk -F'\t' '$1 ~ /^local\./ {print $1, $3}' | sort -u)
  case "$l" in *app.standard*) ok "eingebaut: $l" ;; *) nein "keine gebaute App im Standardprofil: ${l:-nichts}" ;; esac
  t=$(find "$D" -maxdepth 1 -name '*.xlsx' -mmin -120 | head -1)
  if [ -n "$t" ] && [ "$(head -c 2 "$t")" = PK ]; then ok "abgelegte Tabelle: ${t##*/}"; else nein "keine frische Tabelle in den Dokumenten"; fi
}

allein() {
  if find "$A" -name 'personen-*' | grep -q .; then nein "Dateien der ersten Person liegen vorn"; else ok "keine Datei der ersten Person liegt vorn"; fi
  if [ "$(stat -c %a "$P")" = 700 ]; then ok "die Ordner der anderen erreicht nur der Starter"; else nein "Rechte von $P: $(stat -c %a "$P")"; fi
  n=$(find "$P" -name personen-geheim.txt | wc -l)
  if [ "$n" -gt 0 ]; then ok "sie liegen beiseite"; else nein "die Dateien der ersten Person sind nirgends"; fi
  mkdir -p "$W"; echo "von der zweiten" >"$D/personen-ihre.txt"; eigen "$D/personen-ihre.txt"
}

entfernt() {
  z=$(find "$D" -mindepth 2 -name personen-ihre.txt | head -1)
  if [ -n "$z" ]; then ok "ihre Datei liegt in ${z#"$D"/}"; else nein "ihre Datei ist nicht beim Verwalter"; fi
  if find "$P" -name personen-ihre.txt 2>/dev/null | grep -q .; then nein "ihr alter Ordner ist noch da"; else ok "ihr alter Ordner ist fort"; fi
  if gleich "$D/personen-geheim.txt" drei || gleich "$D/personen-geheim.txt" eins; then ok "die eigenen Dateien sind unverändert"
  else nein "die eigenen Dateien haben sich verändert"; fi
}

weg() {
  rm -f "$(cat "$W/stick" 2>/dev/null)personen-gross.txt"
  find "$A" -depth -name 'personen-*' -exec rm -rf {} \; 2>/dev/null; rm -rf "$W"
  ok "weg; der Ordner Ultar-Backup auf dem Stick und die gebaute App bleiben (von Hand)"
}

case "$WAS" in
  gesperrt | vorher | aufraeumen | gespeichert | stick | aendern | zurueck | gebaut | allein | entfernt | weg) $WAS; bilanz ;;
  *) sed -n '6,16p' "$0"; exit 2 ;;
esac
