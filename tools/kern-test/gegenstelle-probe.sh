#!/bin/sh
# Prüft geraet-gegenstelle.sh, bevor jemand damit am Gerät steht: an Stelle des Verbunds der Person läuft hier ein zweiter
# Satz derselben Programme („Tisch“). Unter Linux ohne Rechte und in Ultar (geraet-verbund-vm.sh), nur busybox-Mittel:
#   sh gegenstelle-probe.sh <Ordner mit verbund-proben.tgz> <Ordner mit ultar-mesh> <Arbeitsordner>
# Erwartet: jede Zeile „OK …“, die letzte „GEGENSTELLE: ALLES OK“.
Q=${1:?} PR=${2:?} T=${3:?}; H=$(dirname "$0"); rot=0; L=$T/tisch
export PROGRAMME=$PR GEGENSTELLE=$T/handy
ok() { echo "OK      $*"; }
nein() { echo "FEHLER  $*"; rot=1; }
handy() { sh "$H/geraet-gegenstelle.sh" "$@" > "$T/aus" 2>&1; r=$?; [ $r = 0 ] && ok "$(tail -n 1 "$T/aus")" || { nein "$*"; tail -n 6 "$T/aus"; }; return $r; }
tisch() { "$L/gegenstelle" sag "$L" "$@"; }
rm -rf "$L"; mkdir -p "$L/bus" "$L/state" "$L/inbox" "$L/share"; tar xzf "$Q/verbund-proben.tgz" -C "$L" gegenstelle || exit 1
: > "$L/nimmt"; "$L/gegenstelle" geraet "$L" > "$L/log" 2>&1 & p1=$!
for i in 1 2 3 4 5 6 7 8 9 10; do grep -q bereit "$L/log" && break; sleep 1; done
"$PR/ultar-mesh" $([ "$(id -u)" = 0 ] && echo --allow-root) --bus "$L/bus/system.mesh" --state "$L/state" --inbox "$L/inbox" --share "$L/share" \
  --name Tisch --kind desktop --announce off --port 47810 >> "$L/log" 2>&1 & p2=$!
tisch an || nein "Tisch schaltet nicht ein"
handy an "$Q"
handy zeigen; grep -qE '^settings://mesh/pair\?device=[a-z2-7]{20}&code=[0-9]{6}$' "$T/aus" && ok "was in seinem QR-Code steht" || nein "$(cat "$T/aus")"
code=$(tisch code) && handy koppeln "$code"
tisch rechte Pruefhandy ablage || nein "Recht für die Zwischenablage"
tisch geraete | grep -q "^Pruefhandy .* gekoppelt direkt" && ok "Tisch sieht Pruefhandy gekoppelt" || nein "Tisch sieht es nicht gekoppelt: $(tisch geraete)"
handy datei; n=$(cat "$L"/inbox/* 2>/dev/null | grep -c "Prüfhandy"); [ "$n" = 1 ] && ok "die Datei liegt beim Tisch" || nein "keine Datei beim Tisch"
handy ablage kopierter Text
handy abweisen; sleep 3
tisch abgewiesen | grep -q "^Pruefhandy Withdrawn" && ok "der Tisch nennt den Grund: $(tisch abgewiesen)" || { nein "kein Grund beim Tisch ($(tisch abgewiesen); $(tisch geraete))"; tail -n 8 "$L/log" "$T/handy/log" | cut -c1-200; }
handy aus; [ ! -d "$T/handy" ] && ok "nichts übrig" || nein "es bleibt etwas übrig"
kill $p2 $p1 2>/dev/null; tail -n 3 "$L/log"; rm -rf "$L" "$T/aus"
[ $rot = 0 ] && echo "GEGENSTELLE: ALLES OK" || echo "GEGENSTELLE: FEHLER"
exit $rot
