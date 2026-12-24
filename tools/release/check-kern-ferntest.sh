#!/usr/bin/env bash
# Prüft eine Kerndatei (ultar-kern.efi): gebaut OHNE cargo-Feature `ferntest` (OFFEN-PLAN 7.1b).
#   bash tools/release/check-kern-ferntest.sh <kern.efi>
# Der Kern ohne das Feature trägt die Kennung aus kernel/ultar-kern/src/ferntest_off.rs, ein Laborkern die aus
# ferntest.rs. Verlangt wird die erste und verboten die zweite; fehlt die erste (ein Kern von vor der Kennung
# oder eine fremde Datei), gilt die Datei als nicht geprüft und wird ebenfalls abgelehnt.
# Aufgerufen von scripts/build-kern.sh, tools/vm/make-vmware.sh (Systembaum, Release, Update) und
# tools/release/build-release.sh; die CI (Kern-Prüfung tools/kern-test/ci.sh) läuft über build-kern.sh.
# FERNTEST_LABOR=1 erlaubt den Laborkern (nur von Hand, nie in einem Bau-Skript gesetzt).
# Ebenso abgelehnt: ein Testkern mit Fehlern auf Bestellung (gebaut mit ULTAR_TEST_FEHLER, Kennung TESTFEHLER=AN,
# kernel/ultar-kern/src/testfehler.rs); TESTFEHLER_LABOR=1 erlaubt ihn (nur tools/kern-test/panik-test.sh).
set -euo pipefail
EFI=${1:?Aufruf: check-kern-ferntest.sh <kern.efi>}
[ -f "$EFI" ] || { echo "KERN-FERNTEST: FEHLER ($EFI fehlt)"; exit 1; }
AUS='ULTAR-KENNUNG:FERNTEST=AUS'
AN='ULTAR-KENNUNG:FERNTEST=AN'
if LC_ALL=C grep -q -a -F "$AN" "$EFI"; then
  if [ "${FERNTEST_LABOR:-0}" = 1 ]; then echo "KERN-FERNTEST: Laborkern (FERNTEST_LABOR=1): $EFI"; exit 0; fi
  echo "KERN-FERNTEST: FEHLER ($EFI ist mit dem Feature ferntest gebaut – nur für das Labor)"; exit 1
fi
# the code itself, not only its mark: every message of ferntest.rs begins with this word
if LC_ALL=C grep -q -a -F '[ferntest] ' "$EFI"; then
  echo "KERN-FERNTEST: FEHLER ($EFI enthält Code des Ferntests)"; exit 1
fi
if LC_ALL=C grep -q -a -F 'ULTAR-KENNUNG:TESTFEHLER=AN' "$EFI" && [ "${TESTFEHLER_LABOR:-0}" != 1 ]; then
  echo "KERN-FERNTEST: FEHLER ($EFI ist ein Testkern mit Fehlern auf Bestellung (ULTAR_TEST_FEHLER) – nur für Tests)"; exit 1
fi
if ! LC_ALL=C grep -q -a -F "$AUS" "$EFI"; then
  echo "KERN-FERNTEST: FEHLER ($EFI trägt keine Kennung FERNTEST=AUS)"; exit 1
fi
echo "KERN-FERNTEST: OK (ohne ferntest): $EFI"
