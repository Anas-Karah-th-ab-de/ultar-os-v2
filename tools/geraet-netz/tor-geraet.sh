#!/bin/sh
# Tor im Browser am Gerät (OFFEN-PLAN 7.20, 7.33), ohne Handgriff: stellt im Browser der angemeldeten Person „Über Tor“ ein, startet ihn,
# wartet auf `ultar-tor: bootstrapped`, beendet ihn und stellt die Einstellung zurück. Als root, bei angemeldeter Person.
#   tor-geraet.sh [höchstens-sekunden]     (180)
# Jede Zeile „tor-geraet: …“ ist ein Ergebnis; die letzte ist „tor-geraet: ALLES OK“ oder „tor-geraet: FEHLER …“.
set -u
sag() { echo "tor-geraet: $*"; }
ende() { sag "$*"; case "$1" in ALLES*) exit 0 ;; esac; exit 1; }
# (nur was seit dem Start kam)
neu() { ulog query --service app-browser --since "$seit" --limit 1000 2>/dev/null; }
suche() { find /data -name settings.tsv -path '*ultar-web*' 2>/dev/null; }
warte() { n=$1; shift; while [ "$n" -gt 0 ]; do "$@" && return 0; sleep 1; n=$((n - 1)); done; return 1; }
tor() { # <datei> <on|off>: die eine Zeile, der Rest der Datei bleibt; Besitzer und Rechte auch
  zeilen=$(grep -v '^tor	' "$1"; printf 'tor\t%s' "$2"); printf '%s\n' "$zeilen" > "$1"
}
da() { [ -n "$(suche)" ]; }
fertig() { neu | grep -qE 'ultar-tor: (bootstrapped|bootstrap failed)'; }

da || { ulaunch start browser; sleep 8; ulaunch stop browser; sleep 2; }
# (der Browser schreibt die Datei erst mit einer Änderung: dann legt sie dieses Skript an, wie er es täte)
if ! da; then
  ort=$(find /data -type d -name ultar-web -path '*browser*' 2>/dev/null | head -1)
  [ -n "$ort" ] || ende "FEHLER kein Ordner des Browsers unter /data (ist jemand angemeldet?)"
  : > "$ort/settings.tsv"; chown "$(stat -c %u:%g "$ort")" "$ort/settings.tsv"; chmod 0600 "$ort/settings.tsv"
fi
datei=$(suche | head -1); war=$(sed -n 's/^tor	//p' "$datei"); sag "Einstellung $datei, bisher ${war:-off}"
ulaunch stop browser 2>/dev/null; tor "$datei" on
seit=$(date +%s)000; t0=$(cut -d. -f1 /proc/uptime); ulaunch start browser
warte "${1:-180}" fertig; t1=$(cut -d. -f1 /proc/uptime)
aus=$(neu)
echo "$aus" | grep -E 'ultar-tor: (boot|why)|ultar-web: ' | tail -12 | sed 's/^/tor-geraet: | /'
sleep 5; ulaunch stop browser; tor "$datei" "${war:-off}"; sag "Einstellung wieder ${war:-off}"
echo "$aus" | grep -q 'ultar-web: route tor' || sag "Hinweis: „route tor“ steht nicht im Protokoll"
echo "$aus" | grep -q 'ultar-tor: bootstrapped' || ende "FEHLER nicht verbunden nach $((t1 - t0)) s"
sag "verbunden nach $((t1 - t0)) s"; ende "ALLES OK"
