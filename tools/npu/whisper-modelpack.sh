#!/bin/sh
# Schneidet die NPU-Netze eines Whisper-Modells (tools/npu/whisper.py) zu einem Modellpaket der Stufe `extra`
# (Rolle `stt-npu`, Ablage /data/ultar/models/voice/npu, architecture/adr-modellpakete.md). Unsigniert: die
# Lieferung signiert das Manifest mit dem Store-Schluessel (`ultar-modelpack sign`).
#
#   tools/npu/whisper-modelpack.sh <ordner mit den netzen> <small|base|tiny|medium> <ziel-ordner> [version]
#
# Die Netze gelten nur fuer die NPU, fuer die sie uebersetzt wurden (manifest.txt: compiler=…;npu=3720).
set -eu
[ $# -ge 3 ] || { echo "Aufruf: $0 <netze> <modell> <ziel> [version]" >&2; exit 2; }
NETS=$1; NAME=$2; OUT=$3; VERSION=${4:-$(date +%Y.%m.%d)}
case $NAME in
  tiny) RAM=512 ;; base) RAM=1024 ;; small) RAM=2048 ;; medium) RAM=4096 ;;
  *) echo "unbekanntes Modell $NAME" >&2; exit 2 ;;
esac
TOOL=${ULTAR_MODELPACK:-ultar-modelpack}
set --
for s in -enc.blob -kv.blob -dec.blob .json -vocab.json; do
  f="$NETS/whisper-$NAME$s"
  [ -f "$f" ] || { echo "fehlt: $f" >&2; exit 1; }
  set -- "$@" --file "stt-npu=$f=MIT"
done
"$TOOL" make "$OUT" --id "whisper-npu-$NAME" --tier extra --version "$VERSION" --ram-mb "$RAM" \
  --name-ar "التعرف على الكلام على وحدة NPU (whisper $NAME)" \
  --name-en "Speech recognition on the NPU (whisper $NAME)" \
  --name-de "Spracherkennung auf der NPU (whisper $NAME)" "$@"

