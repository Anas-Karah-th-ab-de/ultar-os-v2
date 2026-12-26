#!/bin/sh
# Tor im Browser am Gerät (OFFEN-PLAN 7.20, 7.33), ohne Handgriff: stellt im Browser der angemeldeten Person „Über Tor“ ein, startet ihn,
# wartet auf `ultar-tor: bootstrapped`, beendet ihn und stellt die Einstellung zurück. Als root, bei angemeldeter Person.
#   tor-geraet.sh [höchstens-sekunden]       alles davon nacheinander (180)
#   tor-geraet.sh an [höchstens-sekunden]    bis zur Verbindung; der Browser bleibt offen (Ablauf browser.txt, „tor“). Danach immer:
#   tor-geraet.sh aus                        beendet ihn und stellt die Einstellung von vorher wieder her; ohne „an“ davor geschieht nichts
# Jede Zeile „tor-geraet: …“ ist ein Ergebnis; die letzte ist „tor-geraet: ALLES OK“ oder „tor-geraet: FEHLER …“.
set -u
MERK=/data/ultar/entwickler-heim/browser-tor # die Datei und die Einstellung von vorher, solange Tor hier eingestellt ist
sag() { echo "tor-geraet: $*"; }
ende() { sag "$*"; case "$1" in ALLES*) exit 0 ;; esac; exit 1; }
# (nur was seit dem Start kam)
neu() { ulog query --service app-browser --since "$seit" --limit 1000 2>/dev/null; }
# (die zuletzt geschriebene gehört dem Konto, das den Browser benutzt)
suche() { find /data -name settings.tsv -path '*ultar-web*' -exec ls -t {} + 2>/dev/null | head -1; }
warte() { n=$1; shift; while [ "$n" -gt 0 ]; do "$@" && return 0; sleep 1; n=$((n - 1)); done; return 1; }
tor() { # <datei> <on|off>: die eine Zeile, der Rest der Datei bleibt; Besitzer und Rechte auch
  zeilen=$(grep -v '^tor	' "$1"; printf 'tor\t%s' "$2"); printf '%s\n' "$zeilen" > "$1"
}
da() { [ -n "$(suche)" ]; }
fertig() { neu | grep -qE 'ultar-tor: (bootstrapped|bootstrap failed)'; }

an() { # <höchstens-sekunden>
  da || { ulaunch start browser; sleep 8; ulaunch stop browser; sleep 2; }
  # (der Browser schreibt die Datei erst mit einer Änderung: dann legt sie dieses Skript an, wie er es täte)
  if ! da; then
    ort=$(find /data -type d -name ultar-web -path '*browser*' 2>/dev/null | head -1)
    [ -n "$ort" ] || ende "FEHLER kein Ordner des Browsers unter /data (ist jemand angemeldet?)"
    : > "$ort/settings.tsv"; chown "$(stat -c %u:%g "$ort")" "$ort/settings.tsv"; chmod 0600 "$ort/settings.tsv"
  fi
  # (ein abgebrochener Lauf hat Tor vielleicht stehen lassen: was davor galt, weiß dann nur noch der Merkzettel)
  if [ -s $MERK ]; then datei=$(sed -n 2p $MERK); war=$(sed -n 1p $MERK)
  else datei=$(suche); war=$(sed -n 's/^tor	//p' "$datei"); war=${war:-off}; mkdir -p ${MERK%/*}; printf '%s\n%s\n' "$war" "$datei" > $MERK; fi
  sag "Einstellung $datei, bisher $war"
  ulaunch stop browser 2>/dev/null; tor "$datei" on
  seit=$(date +%s)000; t0=$(cut -d. -f1 /proc/uptime); ulaunch start browser
  warte "$1" fertig; t1=$(cut -d. -f1 /proc/uptime)
  neu | grep -E 'ultar-tor: (boot|why)|ultar-web: ' | tail -12 | sed 's/^/tor-geraet: | /'
  neu | grep -q 'ultar-web: route tor' || sag "Hinweis: „route tor“ steht nicht im Protokoll"
  grund=$(neu | sed -n 's/.*ultar-tor: bootstrap failed: //p' | tail -1)
  neu | grep -q 'ultar-tor: bootstrapped'
}

aus() {
  [ -s $MERK ] || { sag "Tor ist hier nicht eingestellt"; return; }
  ulaunch stop browser 2>/dev/null; tor "$(sed -n 2p $MERK)" "$(sed -n 1p $MERK)"; sag "Einstellung wieder $(sed -n 1p $MERK)"; rm $MERK
}

# woran es liegt, wenn die Verbindung nicht kommt
warum() {
  if [ -n "$grund" ]; then echo "Tor startet nicht: $grund"
  elif busybox wget -q -T 10 -O /dev/null http://example.com/; then echo "das Internet ist ohne Tor da: Tor kommt in diesem Netz nicht hinaus"
  else echo "auch ohne Tor ist kein Internet da"; fi
}

case "${1:-}" in
  an) an "${2:-180}" || { aus; ende "FEHLER nicht verbunden nach $((t1 - t0)) s; $(warum)"; } ;;
  aus) aus; ende "ALLES OK" ;;
  *) an "${1:-180}"; r=$?; sleep 5; aus; [ $r = 0 ] || ende "FEHLER nicht verbunden nach $((t1 - t0)) s; $(warum)" ;;
esac
sag "verbunden nach $((t1 - t0)) s"; ende "ALLES OK"
