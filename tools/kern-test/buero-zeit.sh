#!/usr/bin/env bash
# Zeitmessung von Dokument und Tabelle für ein Gerät (OFFEN-PLAN 9.14): baut die Prüfungen tests/latency.rs beider Apps als
# je ein Programm, das ohne Bibliotheken und ohne Fenster läuft und seine Zeiten an den Vorgaben misst
# (docs/referenz/APP-REGELN.md, Abschnitt 8). Kein root nötig.
#   tools/kern-test/buero-zeit.sh <Ordner proben>   legt zeit-dokument und zeit-tabelle dort ab und lässt sie hier laufen
#   OHNE_LAUF=1 …                                   nur bauen
# Dazu tabelle-datei und tabelle-gross (ultar-office tests/xlsx_save.rs, ultar-sheet tests/large.rs; OFFEN-PLAN 9.19): führende Nullen, 4 Mio. Zellen.
# Am Gerät danach: sh geraet-medien.sh zeit; tabelle-*: Ablauf „dateien“, Abschnitt 9.19
set -euo pipefail
cd "$(dirname "$0")/../.."
ziel=${1:?Zielordner}; mkdir -p "$ziel"; ziel=$(cd "$ziel" && pwd)
bau() { # <Paket> <Name> [<Prüfung>]
  local datei
  datei=$(RUSTFLAGS="-C target-feature=+crt-static" cargo test -q --release --locked --target x86_64-unknown-linux-gnu -p "$1" \
    --test "${3:-latency}" --no-run --message-format=json | python3 -c '
import json, sys
found = [m["executable"] for m in map(json.loads, sys.stdin) if m.get("executable") and m["target"]["name"] == sys.argv[1]]
print(found[-1])' "${3:-latency}")
  strip -o "$ziel/$2" "$datei"
  if ldd "$ziel/$2" 2>&1 | grep -q "=>"; then echo "FEHLER: $2 braucht Bibliotheken"; exit 1; fi
}
bau ultar-doc zeit-dokument
bau ultar-sheet zeit-tabelle
bau ultar-office tabelle-datei xlsx_save
bau ultar-sheet tabelle-gross large
ls -l "$ziel"/zeit-* "$ziel"/tabelle-*
[ -z "${OHNE_LAUF:-}" ] || exit 0
fehlt=0
for p in dokument tabelle; do
  r=0; aus=$(cd / && "$ziel/zeit-$p" --nocapture --test-threads=1 2>&1) || r=$?
  grep -E '^ZEIT|^typing|^cold|^PageDown|panicked|budget|^test result' <<<"$aus" || true
  [ "$r" = 0 ] || { echo "FEHLER  $p: eine Zeit liegt über der Vorgabe"; fehlt=1; }
done
[ $fehlt = 0 ] && echo "BUERO-ZEIT: ALLES OK"
exit $fehlt
