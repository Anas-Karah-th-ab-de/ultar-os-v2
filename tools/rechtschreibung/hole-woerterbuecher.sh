#!/usr/bin/env bash
# Holt die Hunspell-Wörterbücher der Rechtschreibprüfung (apps/ultar-office/src/spell.rs) aus dem
# Wörterbuch-Repository von LibreOffice, fest auf einen Commit und je Datei auf SHA-256, und legt sie
# als UTF-8 in ZIEL ab (Vorgabe: rootfs/usr/share/ultar/rechtschreibung, nicht im Git):
#   ar     – Ayaspell (GPL 2 / LGPL 2.1 / MPL 1.1, hier unter MPL)
#   de_DE  – igerman98 / frami (GPL 2 oder 3; Datendatei, nur mitgeliefert)
#   en_US  – SCOWL (BSD-artig)
# Die Lizenztexte kommen mit (README_*). Aufruf: tools/rechtschreibung/hole-woerterbuecher.sh [ZIEL]
set -euo pipefail
ZIEL=${1:-rootfs/usr/share/ultar/rechtschreibung}
COMMIT=79195b017e6d70151337856c59e7d13d311d6630
QUELLE=https://raw.githubusercontent.com/LibreOffice/dictionaries/$COMMIT
# Quelle | Ziel | SHA-256 der Quelle | Kodierung der Quelle
LISTE="
ar/ar.aff|ar.aff|cec30b8621001e49618feb05aec1984c5fcfbf7d2ec309901d5cbf66585217a3|UTF-8
ar/ar.dic|ar.dic|2a3e5367f61c1583734db9d66734f5603e6be5c2d227cf5c5cd7e4ca586e34fe|UTF-8
de/de_DE_frami.aff|de_DE.aff|646bf3333ac69c23e9d794533ee5241d6f755c359e8fe10a648f87613743d594|ISO-8859-1
de/de_DE_frami.dic|de_DE.dic|4ca3c958b0e5545910999bc246f668840bf8ede3df8e5e6790d05edd5a586c38|ISO-8859-1
en/en_US.aff|en_US.aff|e746c882dd6f303c2c46e7452804b9201115a6942cfeb15f18f8edf774d2e24e|UTF-8
en/en_US.dic|en_US.dic|f0b1a234bd178bdd01875b2a392a9647f888b8fe879f79c52aae62c2759b3647|UTF-8
"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$ZIEL"
for zeile in $LISTE; do
  IFS='|' read -r von nach sha kodierung <<<"$zeile"
  curl -sSfL --retry 3 -o "$TMP/$nach" "$QUELLE/$von"
  echo "$sha  $TMP/$nach" | sha256sum -c --quiet - || { echo "SHA-256 falsch: $von" >&2; exit 1; }
  if [ "$kodierung" != UTF-8 ]; then
    iconv -f "$kodierung" -t UTF-8 "$TMP/$nach" >"$TMP/$nach.utf8"
    sed -i "s/^SET .*/SET UTF-8/" "$TMP/$nach.utf8"
    mv "$TMP/$nach.utf8" "$TMP/$nach"
  fi
  install -m 0644 "$TMP/$nach" "$ZIEL/$nach"
done
for lizenz in ar/README_ar.txt de/README_de_DE_frami.txt en/README_en_US.txt; do
  curl -sSfL --retry 3 -o "$ZIEL/$(basename "$lizenz")" "$QUELLE/$lizenz"
done
echo "Wörterbücher in $ZIEL"
