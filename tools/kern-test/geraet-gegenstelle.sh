#!/bin/sh
# Ein zweites Gerät für den Verbund auf demselben Rechner: „Pruefhandy“ (OFFEN-PLAN 6.3c, 6.10, 6.12). Läuft in Ultar als
# root, nur busybox. Es ist das Programm /usr/bin/ultar-mesh des Abbilds mit eigenem Schlüssel, eigenem Bus und eigenen
# Ordnern; Starter, Systemdialog und Konto daneben sind Ersatz (tools/kern-test/verbund-proben.sh, „gegenstelle“). Der
# laufende Verbund der Person sieht es wie ein fremdes Telefon im Netz und behandelt es so: gekoppelt wird nur mit Code.
#   sh geraet-gegenstelle.sh an [Ordner mit verbund-proben.tgz]   startet es (vorher: Einstellungen › Verbund einschalten)
#   sh geraet-gegenstelle.sh koppeln <6 Ziffern>    mit dem Code, den die Einstellungen zeigen
#   sh geraet-gegenstelle.sh zeigen                 zeigt selbst einen Code: was in dessen QR-Code steht (5 min gültig)
#   sh geraet-gegenstelle.sh geraete                wen es sieht: Name, Kennung, gekoppelt|fremd, direkt|weg
#   sh geraet-gegenstelle.sh datei                  schickt „Gruss.txt“; der Schreibtisch fragt, 1 min lang
#   sh geraet-gegenstelle.sh ablage [Text]          „kopiert“ einen Text; er liegt drüben zum Einfügen (erst dort erlauben)
#   sh geraet-gegenstelle.sh abweisen               kommt ohne Bescheinigung wieder: drüben steht, warum es abgewiesen ist
#   sh geraet-gegenstelle.sh aus                    beendet es und räumt auf
# Jeder Aufruf endet mit „gegenstelle: … OK“ oder „… FEHLER“.
W=${GEGENSTELLE:-/data/gegenstelle}; PR=${PROGRAMME:-/usr/bin}; ZIEL=${VERBUND_AN:-127.0.0.1:47810}
sag() { echo "gegenstelle: $*"; }
gut() { sag "$* OK"; exit 0; }
nein() { sag "$* FEHLER"; tail -n 5 "$W/log" 2>/dev/null | cut -c1-200; exit 1; }
tu() { "$W/gegenstelle" sag "$W" "$@"; }
name() { tu geraete 2>/dev/null | awk '$NF != "weg" {print $1; exit}'; }
verbund() {
  "$PR/ultar-mesh" --allow-root --bus "$W/bus/system.mesh" --state "$W/state" --inbox "$W/inbox" --share "$W/share" \
    --name Pruefhandy --kind phone --port 47899 --announce off --peer "$ZIEL" --public-key-file "$W/schluessel.pub" \
    --binding-file "$W/beglaubigung" >> "$W/log" 2>&1 < /dev/null & echo $! > "$W/pid-verbund"
}
weg() { p=$(cat "$W/pid-$1" 2>/dev/null) || return 0; kill "$p" 2>/dev/null; wait "$p" 2>/dev/null; sleep 1; }
gesehen() { for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do n=$(name); [ -n "$n" ] && return 0; sleep 1; done; return 1; }
was=${1:-geraete}; [ $# -gt 0 ] && shift
[ "$was" = an ] || [ "$was" = aus ] || [ -S "$W/bus/system.shell" ] || nein "läuft nicht (erst: an)"
case $was in
  an)
    P=${1:-.}/verbund-proben.tgz; [ -f "$P" ] || nein "kein $P"
    [ -x "$PR/ultar-mesh" ] || nein "in $PR fehlt ultar-mesh (Abbild ohne Verbund?)"
    sh "$0" aus > /dev/null; mkdir -p "$W/bus" "$W/state" "$W/inbox" "$W/share" && chmod 700 "$W" "$W/state" "$W/inbox"
    tar xzf "$P" -C "$W" gegenstelle || nein "auspacken"
    : > "$W/nimmt"; echo "Gruß vom Prüfhandy, $(date)" > "$W/share/Gruss.txt"
    "$W/gegenstelle" geraet "$W" > "$W/log" 2>&1 < /dev/null & echo $! > "$W/pid-umfeld"
    for i in 1 2 3 4 5 6 7 8 9 10; do grep -q bereit "$W/log" && break; sleep 1; done
    # erst sein Schlüssel, dann die Bescheinigung dafür, dann der Verbund: sie liegt vor der ersten Verbindung bereit
    verbund; "$W/gegenstelle" bescheinigen "$W" || nein "bescheinigen"; weg verbund; verbund; tu an || nein "einschalten"
    gesehen && gut "sieht $n"; nein "sieht den laufenden Verbund nicht (in den Einstellungen eingeschaltet?)" ;;
  koppeln) gesehen || nein "kein Gerät da"
    tu koppeln "$n" "${1:?Code}" && tu rechte "$n" ablage && gut "gekoppelt mit $n" || nein "koppeln" ;;
  zeigen) tu verweis && gut "zeigt einen Code" || nein "zeigen" ;;
  geraete) tu geraete && gut "Geräte" || nein "Geräte" ;;
  datei) n=$(name); SAG_WARTEN=90 tu sende "$n" Gruss.txt && gut "Datei an $n" || nein "Datei nicht angenommen" ;;
  ablage) [ $# -gt 0 ] || set -- "Text vom Prüfhandy"; tu ablage "$@" && gut "kopiert: $*" || nein "ablage" ;;
  abweisen) weg verbund; rm -f "$W/beglaubigung"; verbund
    tu an; gesehen && gut "ohne Bescheinigung wieder bei $n"; nein "nicht wieder da" ;;
  aus) weg verbund; weg umfeld; rm -rf "$W"; gut "aus" ;;
  *) sed -n '6,14p' "$0"; exit 2 ;;
esac
