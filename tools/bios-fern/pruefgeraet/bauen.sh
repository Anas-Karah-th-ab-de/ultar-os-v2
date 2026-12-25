#!/usr/bin/env bash
# Baut die Firmware des Prüfgeräts mit ESP-IDF 5.5 (vorher dessen export.sh laden): bauen.sh <ordner fürs Ergebnis>
# Aufspielen, erstes Mal:  esptool --chip esp32s3 --port COM15 --baud 921600 write-flash 0 <ordner>/ganz.bin
# danach nur das Programm (Kopplungen und Einstellungen bleiben):  … write-flash 0x10000 <ordner>/pruefgeraet.bin
set -euo pipefail
cd "$(dirname "$0")"
bau=${1:?Ordner fürs Ergebnis}
mkdir -p "$bau" && bau=$(cd "$bau" && pwd)
rm -f "$bau/sdkconfig"   # sonst gilt eine frühere Einstellung weiter, auch wenn sdkconfig.defaults sich geändert hat
idf.py -B "$bau" -D SDKCONFIG="$bau/sdkconfig" build
idf.py -B "$bau" -D SDKCONFIG="$bau/sdkconfig" merge-bin -o ganz.bin
