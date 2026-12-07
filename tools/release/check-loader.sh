#!/usr/bin/env bash
# Prüft eine Laderdatei (ultar-loader.efi): gebaut OHNE cargo-Feature `labor` (OFFEN-PLAN P3.2/P3.5).
#   bash tools/release/check-loader.sh <lader.efi>
# Der Release-Lader trägt die Kennung ULTAR-KENNUNG:LADER=PFLICHT (kernel/ultar-loader/src/sig.rs): er startet einen
# Kern und RESCUE.EFI nur mit gültiger Startabbild-Signatur des Release-Schlüssels. Ein Laborlader (LADER=LABOR)
# vertraut zusätzlich dem offenen Entwicklungsschlüssel – nie in einem Release. Fehlt die Kennung (ein Lader von vor
# der Signaturprüfung oder eine fremde Datei), wird die Datei ebenfalls abgelehnt. Aufgerufen von
# scripts/build-loader.sh und tools/vm/make-vmware.sh (Installationsabbild). LADER_LABOR=1 erlaubt den Laborlader.
set -euo pipefail
EFI=${1:?Aufruf: check-loader.sh <lader.efi>}
[ -f "$EFI" ] || { echo "LADER: FEHLER ($EFI fehlt)"; exit 1; }
if LC_ALL=C grep -q -a -F 'ULTAR-KENNUNG:LADER=LABOR' "$EFI"; then
  if [ "${LADER_LABOR:-0}" = 1 ]; then echo "LADER: Laborlader (LADER_LABOR=1): $EFI"; exit 0; fi
  echo "LADER: FEHLER ($EFI ist mit dem Feature labor gebaut – nur für das Labor)"; exit 1
fi
if ! LC_ALL=C grep -q -a -F 'ULTAR-KENNUNG:LADER=PFLICHT' "$EFI"; then
  echo "LADER: FEHLER ($EFI trägt keine Kennung LADER=PFLICHT)"; exit 1
fi
echo "LADER: OK (Startabbild-Signatur Pflicht): $EFI"
