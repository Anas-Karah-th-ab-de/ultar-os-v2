#!/usr/bin/env bash
# Zeitmessung von Dokument und Tabelle für ein Gerät (OFFEN-PLAN 9.14): baut die Prüfungen tests/latency.rs beider Apps als
# je ein Programm, das ohne Bibliotheken und ohne Fenster läuft und seine Zeiten an den Vorgaben misst
# (docs/referenz/APP-REGELN.md, Abschnitt 8). Kein root nötig.
#   tools/kern-test/buero-zeit.sh <Ordner proben>   legt zeit-dokument und zeit-tabelle dort ab und lässt sie hier laufen
#   OHNE_LAUF=1 …                                   nur bauen
# Am Gerät danach: sh geraet-medien.sh zeit
set -euo pipefail
cd "$(dirname "$0")/../.."
ziel=${1:?Zielordner}; mkdir -p "$ziel"; ziel=$(cd "$ziel" && pwd)
bau() { # <Paket> <Name>
  local datei
  datei=$(RUSTFLAGS="-C target-feature=+crt-static" cargo test -q --release --locked --target x86_64-unknown-linux-gnu -p "$1" \
    --test latency --no-run --message-format=json | python3 -c '
import json, sys
found = [m["executable"] for m in map(json.loads, sys.stdin) if m.get("executable") and m["target"]["name"] == "latency"]
print(found[-1])')
  strip -o "$ziel/$2" "$datei"
  if ldd "$ziel/$2" 2>&1 | grep -q "=>"; then echo "FEHLER: $2 braucht Bibliotheken"; exit 1; fi
}
bau ultar-doc zeit-dokument
bau ultar-sheet zeit-tabelle
ls -l "$ziel/zeit-dokument" "$ziel/zeit-tabelle"
[ -z "${OHNE_LAUF:-}" ] || exit 0
fehlt=0
for p in dokument tabelle; do
  r=0; aus=$(cd / && "$ziel/zeit-$p" --nocapture --test-threads=1 2>&1) || r=$?
  grep -E '^ZEIT|^typing|^cold|^PageDown|panicked|budget|^test result' <<<"$aus" || true
  [ "$r" = 0 ] || { echo "FEHLER  $p: eine Zeit liegt über der Vorgabe"; fehlt=1; }
done
[ $fehlt = 0 ] && echo "BUERO-ZEIT: ALLES OK"
exit $fehlt
