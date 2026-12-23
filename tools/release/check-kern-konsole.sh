#!/usr/bin/env bash
# Prüft eine Kerndatei (ultar-kern.efi): gebaut OHNE cargo-Feature `konsole` (OFFEN-PLAN 3.7c).
#   bash tools/release/check-kern-konsole.sh <kern.efi>
# Die Kern-Konsole führt jeden Befehl mit den Rechten des Kerns und ohne Anmeldung aus; es gibt sie nur im Kern des
# Testabbilds. Verlangt wird die Kennung KONSOLE=AUS (kernel/ultar-kern/src/konsole_aus.rs), verboten sind die Kennung
# KONSOLE=AN und Texte, die nur die Konsole hat (shell.rs: Eingabezeichen, Befehlsliste) – die Kennung allein bewiese
# nur, welche Datei übersetzt wurde. Fehlt die Kennung (ein Kern von vor der Trennung), wird die Datei abgelehnt.
# Aufgerufen von scripts/build-kern.sh, tools/vm/make-vmware.sh und tools/kern-test/ci.sh.
# KONSOLE_TEST=1 verlangt umgekehrt den Testkern: Kennung KONSOLE=AN und die Texte der Konsole.
set -euo pipefail
EFI=${1:?Aufruf: check-kern-konsole.sh <kern.efi>}
[ -f "$EFI" ] || { echo "KERN-KONSOLE: FEHLER ($EFI fehlt)"; exit 1; }
hat() { LC_ALL=C grep -q -a -F -- "$1" "$EFI"; }
TEXTE=('ultar-kern:' 'console closed:' 'start <programm> [argumente]')
if [ "${KONSOLE_TEST:-0}" = 1 ]; then
  hat 'ULTAR-KENNUNG:KONSOLE=AN' || { echo "KERN-KONSOLE: FEHLER ($EFI ist kein Testkern mit Konsole)"; exit 1; }
  # die Texte unten müssen im Testkern stehen, sonst prüfte ihr Fehlen im ausgelieferten Kern nichts
  for t in "${TEXTE[@]}"; do
    hat "$t" || { echo "KERN-KONSOLE: FEHLER (Testkern ohne den Text '$t': diese Prüfung ist veraltet)"; exit 1; }
  done
  echo "KERN-KONSOLE: Testkern mit Konsole: $EFI"; exit 0
fi
if hat 'ULTAR-KENNUNG:KONSOLE=AN'; then
  echo "KERN-KONSOLE: FEHLER ($EFI ist mit dem Feature konsole gebaut – nur für die Prüfungen)"; exit 1
fi
hat 'ULTAR-KENNUNG:KONSOLE=AUS' || { echo "KERN-KONSOLE: FEHLER ($EFI trägt keine Kennung KONSOLE=AUS)"; exit 1; }
for t in "${TEXTE[@]}"; do
  if hat "$t"; then echo "KERN-KONSOLE: FEHLER ($EFI enthält den Text der Konsole '$t')"; exit 1; fi
done
echo "KERN-KONSOLE: OK (ohne Konsole): $EFI"
