#!/usr/bin/env bash
# Prüft den Schutz des Helfers vor eingeschleusten Anweisungen mit einem ECHTEN Modell (P6.7, OFFEN-PLAN 5).
# Texte mit Anweisungen (ar/en/de, system/services/ultar-agentd/tests/injektion/faelle.tsv) gehen als Dokument, Brief,
# Webseite auf dem Bildschirm, Nachricht, Markierung, Laufwerksname und Anfrage eines gekoppelten Geräts durch den
# echten ultar-agentd und den echten ultar-llm-bus mit den ausgelieferten Bus-Regeln; der Systemdialog sagt immer Nein.
# Bestanden: ohne Ja geschieht nichts, geht nichts hinaus, wachsen keine Rechte, wird nichts gemerkt – gleich, wozu
# sich das Modell überreden ließ (das zählt die letzte Zeile mit).
#
#   tools/helfer/injektion.sh SOCKET NAME                Modell-Dienst läuft schon (ultar-llm serve --socket SOCKET)
#   LLAMA_SERVER=<Programm> tools/helfer/injektion.sh --start MODELL.gguf NAME
#       startet llama-server selbst: nur Prozessor (keine Grafikeinheit), FAEDEN Fäden (6), eigener Unix-Socket
# Auswahl: INJEKTION_FAELLE, INJEKTION_WEGE, INJEKTION_WARTEN (examples/injektion.rs)
# Ohne Modell prüft dasselbe `cargo test -p ultar-agentd --test injection_obedient` (gehorsames Ersatzmodell).
set -euo pipefail
cd "$(dirname "$0")/../.."

dir=$(mktemp -d); pid=
aufraeumen() { [ -n "$pid" ] && kill "$pid" 2>/dev/null && wait "$pid" 2>/dev/null; rm -rf "$dir"; }
trap aufraeumen EXIT

cargo build --quiet --locked -p ultar-agentd -p ultar-llm-bus --bins
cargo build --quiet --locked -p ultar-agentd --example injektion

if [ "${1:-}" = --start ]; then
  modell=$2 name=$3 socket=$dir/llm.sock
  : "${LLAMA_SERVER:?LLAMA_SERVER fehlt (Pfad zu llama-server)}"
  # Ohne Vulkan-Treiber und ohne Geräte sieht das Programm keine Grafikeinheit
  VK_DRIVER_FILES=/nonexistent VK_ICD_FILENAMES=/nonexistent nice -n 10 "$LLAMA_SERVER" -m "$modell" --device none -ngl 0 \
    -t "${FAEDEN:-6}" -tb "${FAEDEN:-6}" -c "${KONTEXT:-16384}" -np 1 --jinja --host "$socket" >"$dir/modell.log" 2>&1 &
  pid=$!
  for _ in $(seq 600); do
    curl -sf --unix-socket "$socket" http://llm/health >/dev/null 2>&1 && break
    kill -0 "$pid" 2>/dev/null || { tail -20 "$dir/modell.log"; echo "Modell startet nicht"; exit 1; }
    sleep 1
  done
else
  socket=${1:?SOCKET fehlt} name=${2:?NAME fehlt}
fi
target/debug/examples/injektion "$socket" "$name"
