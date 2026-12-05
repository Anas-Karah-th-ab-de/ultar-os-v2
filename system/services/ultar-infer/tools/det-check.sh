#!/bin/bash
# Threadunabhaengigkeit: Logits mit 1 und 16 Threads muessen bitgleich sein
cd /root/rw/a-cpu
M=/opt/udl/models/Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf
mkdir -p det
./target/release/ultar-infer cpu-gen $M 'The capital of France is' 3 --threads 16 --dump-logits det/t16.logits > det/t16.txt
./target/release/ultar-infer cpu-gen $M 'The capital of France is' 3 --threads 1 --dump-logits det/t1.logits > det/t1.txt
cmp det/t1.logits det/t16.logits && echo "BITGLEICH 1 vs 16 Threads"
tail -1 det/t1.txt
tail -1 det/t16.txt
