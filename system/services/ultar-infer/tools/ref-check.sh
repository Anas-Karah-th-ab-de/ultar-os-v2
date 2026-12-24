#!/bin/bash
# Abgleich CPU-Referenz (ultar-infer cpu-gen) gegen llama-server (greedy, n_probs 10, 32 Token).
# Aufruf: tools/ref-check.sh [ngl=99] [threads=16]
# Umgebung: OUT (Ergebnisordner, Standard ref-out), LLAMA_THREADS (Standard 8), PORT (18080),
#           LLAMA_FAST=1 schaltet die genaue f32-Einstellung des Vulkan-Wegs ab (dann rechnet llama.cpp mit
#           Q8_1-Aktivierungen/f16 – Abweichungen bis ~0,2 in p, siehe `docs/archiv/integration/ultar-infer.md` (Prüfung, Teil A)).
# Hinweis: llama-server mit -ngl 0 (reiner CPU-Weg) blieb auf .12 bei diesem Modell nach der halben
#          Prompt-Verarbeitung stehen; deshalb ist der Vulkan-Weg in f32 die Referenz.
# Ergebnis: $OUT/ (Antworten, Logits, bericht.txt); Abnahme: Top-1 gleich fuer alle Token,
# |Delta p| < 0,02 fuer die Top-10 von llama.cpp.
set -u
cd "$(dirname "$0")/.."
NGL=${1:-99}
THREADS=${2:-16}
M=${ULTAR_MODEL:-/opt/udl/models/Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf}
LL=${LLAMA_DIR:-/opt/udl/llama-cpp-current}
PORT=${PORT:-18080}
N=${N_PREDICT:-32}
OUT=${OUT:-ref-out}
mkdir -p $OUT

EXTRA=""
if [ "${LLAMA_FAST:-0}" != "1" ]; then
  # genaue Rechnung im llama.cpp-Vulkan-Weg: keine Ganzzahl-Skalarprodukte (Q8_1), keine f16-/Matrixkerne,
  # KV-Cache in f32
  export GGML_VK_DISABLE_INTEGER_DOT_PRODUCT=1 GGML_VK_DISABLE_COOPMAT=1 GGML_VK_DISABLE_COOPMAT2=1 GGML_VK_DISABLE_F16=1
  EXTRA="-ctk f32 -ctv f32"
fi

# Prompts (roh, ohne Chat-Vorlage)
printf '%s' 'The history of the Roman Empire began when' > $OUT/prompt_en.txt
printf '%s' 'اللغة العربية هي إحدى أكثر اللغات انتشاراً في العالم، و' > $OUT/prompt_ar.txt
printf '%s\n%s\n' 'def fibonacci(n):' '    """Return the n-th Fibonacci number."""' > $OUT/prompt_code.txt

LD_LIBRARY_PATH=$LL $LL/llama-server -m "$M" --port $PORT -ngl $NGL -c 4096 -np 1 -t ${LLAMA_THREADS:-8} \
  --temp 0 --no-webui $EXTRA > $OUT/server.log 2>&1 &
SRV=$!
trap 'kill $SRV 2>/dev/null; wait $SRV 2>/dev/null' EXIT
for i in $(seq 1 180); do
  curl -sf http://127.0.0.1:$PORT/health > /dev/null && break
  sleep 2
done
curl -sf http://127.0.0.1:$PORT/health > /dev/null || { echo "llama-server startet nicht"; tail -20 $OUT/server.log; exit 1; }

for p in en ar code; do
  python3 - "$OUT/prompt_$p.txt" "$N" > $OUT/req_$p.json <<'EOF'
import json, sys
print(json.dumps({"prompt": open(sys.argv[1], encoding="utf-8").read(), "n_predict": int(sys.argv[2]),
                  "temperature": 0, "n_probs": 10, "cache_prompt": False}))
EOF
  python3 - "$OUT/prompt_$p.txt" > $OUT/tokreq_$p.json <<'EOF'
import json, sys
print(json.dumps({"content": open(sys.argv[1], encoding="utf-8").read(), "add_special": False, "parse_special": True}))
EOF
  curl -s http://127.0.0.1:$PORT/tokenize -H 'Content-Type: application/json' -d @$OUT/tokreq_$p.json > $OUT/llama_tok_$p.json
  curl -s http://127.0.0.1:$PORT/completion -H 'Content-Type: application/json' -d @$OUT/req_$p.json > $OUT/llama_$p.json
done
# eigenen Server beenden
kill $SRV 2>/dev/null; wait $SRV 2>/dev/null
trap - EXIT

for p in en ar code; do
  ./target/release/ultar-infer cpu-gen "$M" @$OUT/prompt_$p.txt $N --threads $THREADS \
    --dump-logits $OUT/cpu_$p.logits > $OUT/cpu_$p.txt 2>&1
  python3 tools/ref_compare.py $OUT/llama_$p.json $OUT/llama_tok_$p.json $OUT/cpu_$p.txt $OUT/cpu_$p.logits $p
done | tee $OUT/bericht.txt
