#!/usr/bin/env bash
# Prüft eine Kerndatei (ultar-kern.efi): gebaut OHNE cargo-Feature `displaylink`.
#   bash tools/release/check-kern-gpl.sh <kern.efi>
# Der DisplayLink-Treiber (drivers/kernel/dl3) ist GPL-2.0-only; ein ausgelieferter Kern enthält ihn nicht und trägt
# die Kennung ULTAR-KENNUNG:DISPLAYLINK=AUS (kernel/ultar-kern/src/drivers/gen_xhci/dl3_off.rs). Fehlt sie, gilt die
# Datei als nicht geprüft und wird abgelehnt. DISPLAYLINK_LABOR=1 erlaubt den Laborkern, der im Haus bleibt.
set -euo pipefail
EFI=${1:?Aufruf: check-kern-gpl.sh <kern.efi>}
[ -f "$EFI" ] || { echo "KERN-GPL: FEHLER ($EFI fehlt)"; exit 1; }
if LC_ALL=C grep -q -a -F 'ULTAR-KENNUNG:DISPLAYLINK=AN' "$EFI"; then
  if [ "${DISPLAYLINK_LABOR:-0}" = 1 ]; then echo "KERN-GPL: Laborkern mit GPL-Code (DISPLAYLINK_LABOR=1), nicht weitergeben: $EFI"; exit 0; fi
  echo "KERN-GPL: FEHLER ($EFI ist mit dem Feature displaylink gebaut – enthält GPL-2.0-Code, nur für das Labor)"; exit 1
fi
if ! LC_ALL=C grep -q -a -F 'ULTAR-KENNUNG:DISPLAYLINK=AUS' "$EFI"; then
  echo "KERN-GPL: FEHLER ($EFI trägt keine Kennung DISPLAYLINK=AUS)"; exit 1
fi
echo "KERN-GPL: OK (ohne GPL-Treiber): $EFI"
