#!/bin/sh
# Bringt ein signiertes Modellpaket auf einen Stick (architecture/adr-modellpakete.md, Lieferung `models`,
# docs/archiv/integration/delivery.md): Manifest und Signatur aus der Lieferung (Release `models-<id>-<version>` im
# Lieferrepo, Portal), die Dateien des Modells von hier. Jede Datei wird neu geschnitten; nur Teile, deren Prüfsummen
# die signierten sind, kommen auf den Stick (`ultar-modelpack stick`). Das Gerät findet das Paket dort mit
# `ultar-modelpack find` / der Einrichtung und prüft jede Datei noch einmal.
#
#   tools/release/model-stick.sh <id>.modelpack.toml <ordner mit den dateien> <stick-wurzel>
#
# Neben dem Manifest muss <id>.modelpack.toml.sig liegen. Beispiel Qwen4 (server1): Manifest und .sig aus dem
# Release, Dateien aus /opt/udl/models/qwen4-35b-a3b (Modell + .mtp-vocab), Stick unter /media/<name>.
set -eu
[ $# -eq 3 ] || { echo "Aufruf: $0 <manifest> <dateien> <stick>" >&2; exit 2; }
TOOL=${ULTAR_MODELPACK:-ultar-modelpack}
"$TOOL" stick "$1" --from "$2" --to "$3"
# Gegenprobe mit den vertrauten Schlüsseln des Geräts (ULTAR_TRUSTED, Standard /etc/ultar/trusted-keys), falls da
T=${ULTAR_TRUSTED:-/etc/ultar/trusted-keys}
if [ -d "$T" ]; then
  "$TOOL" find "$3" --trusted "$T"
fi
sync
