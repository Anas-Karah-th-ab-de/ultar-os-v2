#!/usr/bin/env bash
# Prüft eine Kerndatei (ultar-kern.efi): gebaut OHNE cargo-Feature `verity-labor` (OFFEN-PLAN 7.3a).
#   bash tools/release/check-kern-verity.sh <kern.efi>
# Der Release-Kern trägt die Kennung ULTAR-KENNUNG:VERITY=PFLICHT (kernel/ultar-kern/src/verity.rs): er hängt die
# Systempartition eines Slots nur mit gültig signiertem Verity-Bereich ein. Ein Laborkern (VERITY=LABOR) startet
# einen Slot ohne Signatur ungeprüft und vertraut dem offenen Entwicklungsschlüssel – nie in einem Release.
# Fehlt die Kennung ganz (ein Kern von vor dem geprüften Start oder eine fremde Datei), gilt die Datei als nicht
# geprüft und wird ebenfalls abgelehnt. Aufgerufen von tools/release/build-release.sh und tools/vm/make-vmware.sh
# (Installationsabbild, Update). VERITY_LABOR=1 erlaubt den Laborkern (nur von Hand, nie in einem Bau-Skript gesetzt).
set -euo pipefail
EFI=${1:?Aufruf: check-kern-verity.sh <kern.efi>}
[ -f "$EFI" ] || { echo "KERN-VERITY: FEHLER ($EFI fehlt)"; exit 1; }
if LC_ALL=C grep -q -a -F 'ULTAR-KENNUNG:VERITY=LABOR' "$EFI"; then
  if [ "${VERITY_LABOR:-0}" = 1 ]; then echo "KERN-VERITY: Laborkern (VERITY_LABOR=1): $EFI"; exit 0; fi
  echo "KERN-VERITY: FEHLER ($EFI ist mit dem Feature verity-labor gebaut – nur für das Labor)"; exit 1
fi
if ! LC_ALL=C grep -q -a -F 'ULTAR-KENNUNG:VERITY=PFLICHT' "$EFI"; then
  echo "KERN-VERITY: FEHLER ($EFI trägt keine Kennung VERITY=PFLICHT)"; exit 1
fi
echo "KERN-VERITY: OK (geprüfter Start Pflicht): $EFI"
