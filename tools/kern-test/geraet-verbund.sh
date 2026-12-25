#!/bin/sh
# Verbund und Starter des Abbilds zusammen (OFFEN-PLAN 6.1c, 6.5b). Läuft in Ultar als root, nur busybox:
#   sh geraet-verbund.sh <Ordner mit verbund-starter>
# Das Prüfprogramm (system/services/ultar-mesh/tests/real_launcher, statisch gebaut von tools/geraet-lebenszyklus/paket.sh)
# startet /usr/bin/ultar-launcher und /usr/bin/ultar-mesh für zwei Geräte ein zweites Mal, mit eigenem Bus unter den
# ausgelieferten Regeln, eigenen Ordnern und einer eigenen Gruppe; das laufende System und seine Daten bleiben unberührt.
# Geprüft: eine Rechenaufgabe eines gekoppelten Geräts in einer echten Zelle, eine Datei durch beide Starter auch nach
# einem Absturz, „Dort weitermachen“ mit der offenen Datei. Dauer unter 2 min, danach nichts übrig.
# Erwartet: „geraet-verbund: 4 Prüfungen OK“ und „geraet-verbund: FERTIG“.
sag() { echo "geraet-verbund: $*"; }
P=${1:-.}/verbund-starter; W=/data/geraet-verbund; PR=${PROGRAMME:-/usr/bin}
[ -x "$P" ] || { sag "kein Prüfprogramm $P FEHLER"; exit 1; }
[ -x "$PR/ultar-mesh" ] && [ -x "$PR/ultar-launcher" ] || { sag "in $PR fehlt ultar-mesh oder ultar-launcher (Abbild ohne Verbund?) FEHLER"; exit 1; }
rm -rf $W; mkdir -p $W && chmod 755 $W || { sag "kein Platz unter $W FEHLER"; exit 1; }
TMPDIR=$W ULTAR_TEST_PROGRAMS=$PR "$P" --test-threads=1 --nocapture > $W/aus 2>&1
grep -E "^test |panicked|NOT CHECKED|^test result" $W/aus | cut -c1-300
n=$(sed -n 's/^test result: ok\. \([0-9]*\) passed; 0 failed.*/\1/p' $W/aus)
if [ "${n:-0}" -ge 4 ] && ! grep -q "NOT CHECKED" $W/aus; then sag "$n Prüfungen OK"; r=0
else tail -n 25 $W/aus | cut -c1-300; sag "nicht alle Prüfungen gut, siehe oben FEHLER"; r=1; fi
rm -rf $W; sag FERTIG
exit $r
