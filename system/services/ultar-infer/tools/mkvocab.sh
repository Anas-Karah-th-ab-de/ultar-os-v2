#!/bin/sh
# Teilvokabular nach Haeufigkeit aus lokalen Texten (Arabisch, Englisch, Code) fuer den Entwurfskopf
B=/root/rw/c-gpu/target/release/ultar-infer
MO=/opt/udl/models/Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf
O=/root/rw/c-tools/vocab
mkdir -p $O
AR=$(ls /root/ui/base/external/ibis-office/i18n/ar/*.tsv /opt/Digitalen-Radiologie-Systems-produktion/docs/localized/ar-SY/*/*.md /root/ui/base/apps/*/locales/ar.ftl /root/ui/base/platform/*/locales/ar.ftl 2>/dev/null)
EN=$(ls /opt/llama.cpp/docs/*.md /opt/llama.cpp/docs/*/*.md /opt/llama.cpp/README.md /opt/llama.cpp/tools/*/README.md 2>/dev/null)
CODE=$(ls /opt/llama.cpp/src/*.cpp /opt/llama.cpp/src/models/*.cpp /opt/llama.cpp/convert_hf_to_gguf.py /root/rw/c-gpu/src/*/*.rs /root/rw/c-gpu/src/*.rs /opt/llama.cpp/tools/server/*.cpp 2>/dev/null)
echo "Dateien: ar $(echo $AR | wc -w), en $(echo $EN | wc -w), code $(echo $CODE | wc -w)"
# Arabisch 3x gewichtet (kleinerer Bestand)
for n in 32768 65536; do
  $B vocab $MO $O/sub$n.bin $n $AR $AR $AR $EN $CODE
done
ls -la $O
