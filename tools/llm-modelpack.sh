#!/bin/sh
# Schneidet ein Helfer-Modell fuer `ultar-llm` zu einem Modellpaket (Rolle `chat` + `mtp-subset`, Ablage
# /data/ultar/models/llm, architecture/adr-modellpakete.md). Unsigniert: die Lieferung signiert das Manifest mit dem
# Store-Schluessel (`ultar-modelpack sign`).
#
#   tools/llm-modelpack.sh <modell.gguf> <ziel-ordner> [stufe=gross] [version]
#
# Das Teilvokabular fuer den Entwurfskopf (`<modell>.gguf.mtp-vocab`, system/services/ultar-infer/tools/mkvocab.sh)
# muss neben dem Modell liegen: ohne es rechnet jeder Entwurf mit dem vollen Ausgabekopf (Qwen4 unter Ultar 25,4
# statt 26,5 Token/s). Die Lizenz kommt aus `general.license` des Modells; nur Apache-2.0 und MIT.
set -eu
[ $# -ge 2 ] || { echo "Aufruf: $0 <modell.gguf> <ziel> [stufe] [version]" >&2; exit 2; }
MODEL=$1; OUT=$2; TIER=${3:-gross}; VERSION=${4:-$(date +%Y.%m.%d)}
TOOL=${ULTAR_MODELPACK:-ultar-modelpack}
VOCAB="$MODEL.mtp-vocab"
[ -f "$MODEL" ] || { echo "fehlt: $MODEL" >&2; exit 1; }
[ -f "$VOCAB" ] || { echo "fehlt: $VOCAB (system/services/ultar-infer/tools/mkvocab.sh $MODEL)" >&2; exit 1; }
# general.license und general.name aus den GGUF-Metadaten
META=$(python3 - "$MODEL" <<'EOF'
import struct, sys
f = open(sys.argv[1], 'rb')
def u32(): return struct.unpack('<I', f.read(4))[0]
def u64(): return struct.unpack('<Q', f.read(8))[0]
def s(): return f.read(u64())
SZ = {0: 1, 1: 1, 2: 2, 3: 2, 4: 4, 5: 4, 6: 4, 7: 1, 10: 8, 11: 8, 12: 8}
assert f.read(4) == b'GGUF'
u32(); u64(); n = u64(); m = {}
for _ in range(n):
    k = s().decode(); t = u32()
    if t == 8:
        m[k] = s().decode('utf-8', 'replace')
    elif t == 9:
        et = u32(); c = u64()
        if et == 8:
            for _ in range(c): s()
        else:
            f.seek(SZ[et] * c, 1)
    else:
        f.seek(SZ[t], 1)
print(m.get('general.license', ''), m.get('general.name', 'Modell'), sep='|')
EOF
)
LIC=${META%%|*}; NAME=${META#*|}
case $(echo "$LIC" | tr 'A-Z' 'a-z') in
  apache-2.0) LIC=Apache-2.0 ;; mit) LIC=MIT ;;
  *) echo "Lizenz \"$LIC\" nicht erlaubt (nur Apache-2.0, MIT)" >&2; exit 1 ;;
esac
# Speicherbedarf: Modell + 6 GiB (Kontext, Puffer), gerundet in MiB
RAM=$(( ($(stat -c %s "$MODEL") / 1048576) + 6144 ))
ID=$(basename "$MODEL" .gguf | tr 'A-Z' 'a-z')
"$TOOL" make "$OUT" --id "$ID" --tier "$TIER" --version "$VERSION" --ram-mb "$RAM" --gpu vulkan \
  --name-ar "المساعد المحلي: $NAME مع مسودات سريعة" \
  --name-en "Local assistant: $NAME with fast drafting" \
  --name-de "Lokaler Helfer: $NAME mit schnellen Entwuerfen" \
  --file "chat=$MODEL=$LIC" --file "mtp-subset=$VOCAB=$LIC"
