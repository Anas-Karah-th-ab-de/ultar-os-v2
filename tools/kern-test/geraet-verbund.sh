#!/bin/sh
# Verbund, Starter und Zwischenablage des Abbilds (OFFEN-PLAN 6.1a, 6.1b, 6.1c, 6.5a, 6.5b, 6.10). Läuft in Ultar als root,
# ohne Handgriff, nur busybox:
#   sh geraet-verbund.sh <Ordner mit verbund-proben.tgz>
# Die Prüfungen selbst (tools/kern-test/verbund-proben.sh) laufen gegen /usr/bin/ultar-launcher und /usr/bin/ultar-mesh: zwei
# Geräte mit eigenem Bus unter den ausgelieferten Regeln, eigenen Ordnern auf der Datenplatte und einer eigenen Gruppe unter
# „cells“. Das laufende System, seine Apps und Daten bleiben unberührt. Dauer etwa 5 min, danach nichts übrig.
#   6.1a, 6.1b  Speichern über den Starter, zweimal nacheinander; Verweise werden abgelehnt. Der Kern lässt sie auf einer Platte
#               nur aus einer Zelle heraus anlegen: das macht „zellverweis“ aus dem Archiv
#   6.1c        eine Datei durch beide Starter, auch nach einem Absturz; „Dort weitermachen“ mit der offenen Datei
#   6.5a, 6.5b  Rechenaufgaben in echten Zellen, zwei zugleich; eine von einem gekoppelten Gerät
#   6.10        kopierter Text und ein Bild von Fenster zu Fenster über zwei echte Compositoren
# Erwartet: jede Zeile „OK …“, die letzte „GERAET-VERBUND: ALLES OK“.
P=${1:-.}/verbund-proben.tgz; W=/data/geraet-verbund; PR=${PROGRAMME:-/usr/bin}; C=/sys/fs/cgroup/cells
rot=0; n=0
nein() { echo "FEHLER  $*"; rot=1; }
ende() {
  rm -rf $W; [ -d $C/geraet-verbund ] && rmdir $C/geraet-verbund/cells $C/geraet-verbund 2>/dev/null
  [ $rot = 0 ] && echo "GERAET-VERBUND: ALLES OK" || echo "GERAET-VERBUND: FEHLER"; exit $rot
}
[ -f "$P" ] || { nein "kein $P"; ende; }
[ -x "$PR/ultar-mesh" ] && [ -x "$PR/ultar-launcher" ] || { nein "in $PR fehlt ultar-mesh oder ultar-launcher (Abbild ohne Verbund?)"; ende; }
rm -rf $W; mkdir -p $W/t && chmod 755 $W $W/t && tar xzf "$P" -C $W || { nein "kein Platz unter $W"; ende; }
[ -d $C ] && mkdir -p $C/geraet-verbund/cells
lauf() { # <Nummern> <Programm> <mindestens so viele Prüfungen> [Schalter…]
  nr=$1 p=$2 soll=$3; shift 3; t0=$(cut -d. -f1 /proc/uptime)
  TMPDIR=$W/t ULTAR_TEST_PROGRAMS=$PR ULTAR_TEST_HELPER=$PR/ultar-launcher ULTAR_TEST_LINK=$W/zellverweis ULTAR_JOBS_TREE=$C/geraet-verbund \
    timeout -s KILL 300 $W/$p "$@" --nocapture > $W/aus 2>&1
  k=$(sed -n 's/^test result: ok\. \([0-9]*\) passed; 0 failed.*/\1/p' $W/aus); d=$(($(cut -d. -f1 /proc/uptime) - t0))
  if [ "${k:-0}" -ge "$soll" ] && ! grep -qE "NOT CHECKED|NICHT GEPR" $W/aus; then echo "OK      $nr $p: $k Prüfungen in $d s"; n=$((n + k))
  else grep -E "FAILED|panicked|NOT CHECKED|NICHT GEPR|^test result" $W/aus | cut -c1-300 | head -n 12; tail -n 12 $W/aus | cut -c1-300; nein "$nr $p (${k:-0} von $soll, $d s)"; fi
  rm -rf $W/t/*
}
lauf "6.1a 6.1b" starter-speichern 11
lauf "6.1a 6.1b" starter-uebergabe 14
lauf 6.1b verbund-dateien 9
lauf 6.1b verbund-dateien-ende 3
lauf 6.5a starter-aufgaben 11
lauf "6.1c 6.5b" verbund-starter 4 --test-threads=1
lauf 6.10 verbund-ablage 2
echo "        $n Prüfungen"
ende
