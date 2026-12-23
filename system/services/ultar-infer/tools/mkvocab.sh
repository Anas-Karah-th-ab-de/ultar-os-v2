#!/bin/sh
# Teilvokabular fuer den Entwurfskopf (MTP) eines Modells: `<modell>.mtp-vocab` neben dem Modell (ultar-llm liest es).
# Textbestand: lokale Texte (Arabisch 3x gewichtet) + Ausgaben des Modells selbst zu Prompts in ar/en/Code
# (`prompts/`, die Token, die das Modell wirklich ausgibt) + alle Token mit arabischer Schrift (`--arabic`).
# Gemessen 15.12.2026 (Qwen4-35B-A3B, server1): 94 269 IDs, Annahme in ar/en/Code wie mit vollem Kopf, Entwurf 10 → 6 ms.
# Aufruf: mkvocab.sh <modell.gguf> [n=90000]   (Umgebung: B = ultar-infer, Standard target/release/ultar-infer;
# LLAMA_SRC = llama.cpp-Quelltext als englischer und Code-Bestand; OUT = Zieldatei)
set -e
MO=${1:?Modell fehlt}
N=${2:-90000}
D=$(cd "$(dirname "$0")" && pwd)
B=${B:-$D/../../../../target/release/ultar-infer}
OUT=${OUT:-$MO.mtp-vocab}
T=$(mktemp -d)
R=$D/../../../..
L=${LLAMA_SRC:-/opt/llama.cpp}
AR=$(ls "$R"/apps/*/locales/ar.ftl "$R"/platform/*/locales/ar.ftl "$R"/external/ibis-office/i18n/ar/*.tsv /opt/Digitalen-Radiologie-Systems-produktion/docs/localized/ar-SY/*/*.md 2>/dev/null || true)
EN=$(ls "$L"/docs/*.md "$L"/docs/*/*.md "$L"/README.md "$L"/tools/*/README.md 2>/dev/null || true)
CODE=$(ls "$L"/src/*.cpp "$L"/src/models/*.cpp "$L"/convert_hf_to_gguf.py "$D"/../src/*/*.rs 2>/dev/null || true)
# Ausgaben des Modells (greedy, 1500 Token je Prompt; Rust-Debug-String → Klartext)
for p in "$D"/prompts/*.txt; do
  n=$(basename "$p" .txt)
  "$B" gen "$MO" "@$p" 1500 --chat 2>/dev/null | python3 -c '
import re, sys
raw = sys.stdin.read(); a = raw.find("\""); b = raw.rfind("\"")
s = raw[a + 1:b] if 0 <= a < b else raw
s = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m.group(1), 16)), s)
print(s.replace("\\n", "\n").replace("\\t", "\t").replace("\\\"", "\"").replace("\\\\", "\\"))' > "$T/$n.txt"
done
G=$(ls "$T"/*.txt)
GA=$(ls "$T"/ar*.txt 2>/dev/null || true)
"$B" vocab "$MO" "$OUT" "$N" --arabic $AR $AR $AR $EN $CODE $G $G $GA $GA
[ -z "$KEEP" ] || cp -r "$T"/. "$KEEP"/
rm -rf "$T"
ls -la "$OUT"
