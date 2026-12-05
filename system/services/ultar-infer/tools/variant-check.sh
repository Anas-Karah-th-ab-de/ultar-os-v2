#!/bin/bash
# Vergleich mit Lehrerzwang: llama-Folge aus ref-out/llama_<p>.json einspeisen, Varianten per Umgebung.
# Aufruf: tools/variant-check.sh <name> [prompts...]   (Umgebung z. B. ULTAR_KV_F16=1)
cd "$(dirname "$0")/.."
NAME=$1; shift
PROMPTS=${*:-en ar code}
M=${ULTAR_MODEL:-/opt/udl/models/Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf}
REF=${REF:-ref-out}
OUT=var-$NAME
mkdir -p $OUT
for p in $PROMPTS; do
  python3 -c "import json,sys; print(','.join(str(x['id']) for x in json.load(open(sys.argv[1]))['completion_probabilities']))" $REF/llama_$p.json > $OUT/force_$p.txt
  ./target/release/ultar-infer cpu-gen "$M" @$REF/prompt_$p.txt 32 --threads ${THREADS:-16} \
    --force @$OUT/force_$p.txt --dump-logits $OUT/cpu_$p.logits > $OUT/cpu_$p.txt 2>&1
  python3 tools/ref_compare.py $REF/llama_$p.json $REF/llama_tok_$p.json $OUT/cpu_$p.txt $OUT/cpu_$p.logits $p $V
done
