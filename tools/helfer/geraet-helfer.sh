#!/bin/sh
# Prüft am Gerät, was vom Helfer ohne Handgriff zu prüfen ist (OFFEN-PLAN 5.16, 5.3a, 5.6, 1.6). Läuft in Ultar als root, nur busybox:
#
#   ssh root@<geraet> sh -s < tools/helfer/geraet-helfer.sh
#
# Liest nur; nennt Namen und Rechte von Ordnern, nie einen Inhalt. Je Zeile OK, FEHLER oder UNGEPRUEFT mit Grund; am Ende die
# Zahl der Fehler (auch als Rückgabewert). WURZEL=<ordner>: statt des Geräts ein nachgebauter Baum (Probe des Skripts).
R=${WURZEL:-}; F=0
ok() { echo "OK          $*"; }
nein() { echo "FEHLER      $*"; F=$((F + 1)); }
offen() { echo "UNGEPRUEFT  $*"; }

# 5.16 Prüfmodus: das Werkzeug gibt alles ab, bevor es ein Wort von außen liest, und sagt selbst, was übrig ist
for f in usr/bin/ultar-apptestd usr/bin/ultar-apptest-cell etc/ultar/services/apptestd.toml; do
  if [ -e "$R/$f" ]; then ok "5.16 /$f"; else nein "5.16 /$f fehlt"; fi
done
if [ -x "$R/usr/bin/ultar-apptest-cell" ]; then
  a=$("$R/usr/bin/ultar-apptest-cell" check 2>&1 </dev/null | tr '\n' ' ')
  case "$a" in
    *"apptest-cell: closed"*) ok "5.16 Zelle: kein Kernrecht, kein Netz ($a)" ;;
    *) nein "5.16 Zelle ist offen: $a" ;;
  esac
fi

# je Person ein Ordner, nur für den Dienst lesbar (Helfer, Sprachsteuerung, Cloud-Modell, Prüfmodus)
ordner() {
  d="$R/data/ultar/$2"
  if [ ! -d "$d" ]; then offen "$1 /data/ultar/$2 gibt es noch nicht"; return; fi
  n=0; vor=$F
  for p in "$d"/people/*; do
    [ -d "$p" ] || continue
    n=$((n + 1)); m=$(ls -ldn "$p" | awk '{print $1, $3}')
    case "$m" in "drwx------"*" $3") ;; *) nein "$1 /data/ultar/$2/people/${p##*/}: $m, erwartet drwx------ $3" ;; esac
  done
  if [ $n = 0 ]; then offen "$1 /data/ultar/$2: noch keine Person"
  elif [ $F = $vor ]; then ok "$1 /data/ultar/$2: $n Person(en), je ein eigener Ordner"; fi
}
ordner 5.3a agentd 834
ordner 5.6 voiced 842
ordner 5.8 llm-cloud 837
ordner 5.16 apptest 880

echo "FEHLER GESAMT: $F"
exit $F
