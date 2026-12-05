#!/bin/bash
# Erzeugt Referenz-Token-IDs mit llama-tokenize: je Zeile von tok_texts.txt (\n und \t werden entschluesselt)
set -e
M=/opt/udl/models/Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf
export LD_LIBRARY_PATH=/opt/udl/llama-cpp-current
D=/root/rw/a-cpu/tests/data
mkdir -p $D
i=0
while IFS= read -r line; do
  printf '%b' "$line" > $D/tok_$i.txt
  /opt/udl/llama-cpp-current/llama-tokenize -m $M -f $D/tok_$i.txt --ids --log-disable 2>/dev/null | tail -1 > $D/tok_$i.ids
  echo "$i: $(cat $D/tok_$i.ids)"
  i=$((i+1))
done < /root/rw/a-cpu/tests/data/tok_texts.txt
