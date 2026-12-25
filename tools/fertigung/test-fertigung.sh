#!/usr/bin/env bash
# The production line of KM devices from the root to the buyer with throw-away keys (OFFEN-PLAN 7.17; docs/archiv/DEVICE-IDENTITY.md §12
# "Manufacturer certificate"), in a scratch tree: ceremony of the root (key-ceremony.sh geraete-wurzel, geraete-linie), the line's
# key and book, two devices (ultar-ident with a TPM key of its own each, as the kernel hands it out), the serial number at every
# start, "erase everything", the buyer's question; and what must be refused. With a real TPM: tools/kern-test/ident-tpm.sh.
#   FERTIGUNG_BIN=<dir>: ultar-fertigung and ultar-ident, already built.
# Verdict line: "FERTIGUNG-TEST: ALLES OK (<n> checks)".
set -euo pipefail
cd "$(dirname "$0")/../.."
if [ -z "${FERTIGUNG_BIN:-}" ]; then
  cargo build -q --release --locked -p ultar-fertigung -p ultar-ident --bins
  FERTIGUNG_BIN=${CARGO_TARGET_DIR:-$PWD/target}/release
fi
FW=$FERTIGUNG_BIN/ultar-fertigung; ID=$FERTIGUNG_BIN/ultar-ident
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
fail=0 n=0
gut() { n=$((n + 1)); if "${@:2}" >"$W/log" 2>&1; then echo "ok    $1"; else echo "FAIL  $1"; cat "$W/log"; fail=1; fi; }
# nein <name> <reason in the output> <command...>
nein() {
  n=$((n + 1))
  if "${@:3}" >"$W/log" 2>&1; then echo "FAIL  $1 (angenommen)"; fail=1
  elif grep -q -- "$2" "$W/log"; then echo "ok    $1 (abgelehnt)"
  else echo "FAIL  $1 (anderer Grund)"; cat "$W/log"; fail=1; fi
}
gleich() { n=$((n + 1)); if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: '$2' statt '$3'"; fail=1; fi; }

echo "== Zeremonie der Wurzel (ohne Netz; hier WURZEL_MIT_NETZ=1)"
B=$W/baum; mkdir -p "$B/tools" "$B/system/core/ultar-secure" "$B/rootfs/etc"
cp -r tools/release "$B/tools/"; cp -r system/core/ultar-secure/keys "$B/system/core/ultar-secure/"; cp -r rootfs/etc/ultar "$B/rootfs/etc/"
export ULTAR_FERTIGUNG=$FW WURZEL_MIT_NETZ=1
zeremonie() { bash "$B/tools/release/key-ceremony.sh" "$@"; }
ROOTS=$B/rootfs/etc/ultar/km-roots
gleich "heute kennt das Abbild keine Wurzel" "$(ls "$ROOTS")" README
gut "Wurzel" zeremonie geraete-wurzel "$W/offline"
gleich "das Geheimnis ist nur für seinen Besitzer lesbar" "$(stat -c %a "$W/offline/km-root.secret")" 600
nein "die Wurzel wird nicht überschrieben" "exists" zeremonie geraete-wurzel "$W/offline"
LINIE=$("$FW" keygen --out "$W/linie.secret" | sed -n 's/^public //p')
gut "Linie für KM1 101..103" zeremonie geraete-linie "$W/offline" "$LINIE" KM1 101 103 30
nein "die Wurzel ist keine Linie" "root" zeremonie geraete-linie "$W/offline" "$(grep -v '^#' "$ROOTS/ultar.ed25519")" KM1 1 2 30
nein "ein Schlüssel der Lieferung ist keine Linie" "key of the delivery" zeremonie geraete-linie "$W/offline" "$(grep -xE '[0-9a-f]{64}' "$B/tools/release/keys/store.ed25519")" KM1 1 2 30
CERT=$W/offline/line-KM1-101.cert

echo "== zwei Geräte an der Linie"
tpm() { printf '%064d\n' "$1" >"$W/tpm$1"; }   # what the kernel reads from the TPM of device $1
for g in 1 2 3 4 9; do tpm "$g"; done
ident() { local g=$1; shift; "$ID" "$@" --state "$W/g$g/data" --run "$W/g$g/run" --kernel /dev/null --tpm-key "$W/tpm$g" --roots "$ROOTS"; }
linie() { # <device> <out> [option value…]
  "$FW" device --line "$W/linie.secret" --cert "$CERT" --roots "$ROOTS" --revision A0 --book "$W/buch" --request "$W/g$1.anfrage" --out "$2"
}
for g in 1 2; do
  gut "Gerät $g: Start" ident "$g" publish
  ident "$g" request >"$W/g$g.anfrage"
  gut "Gerät $g: Urkunde der Linie" linie "$g" "$W/g$g.km"
  gut "Gerät $g: nimmt seine Urkunde" ident "$g" accept "$W/g$g.km"
done
serie() { cat "$W/g$1/run/serial" 2>/dev/null || echo keine; }
gleich "fortlaufende Nummern" "$(serie 1 | cut -c1-13) $(serie 2 | cut -c1-13)" "KM1-A0-000101 KM1-A0-000102"
S=$(serie 1); rm -rf "$W/g1/run"; ident 1 publish >/dev/null
gleich "die Nummer steht nach jedem Start da" "$(serie 1)" "$S"
gut "kommt ein Gerät noch einmal, bekommt es dieselbe Urkunde" linie 1 "$W/g1b.km"
gleich "… Byte für Byte" "$(cmp "$W/g1.km" "$W/g1b.km" && echo gleich)" gleich
rm -rf "$W/g1"; ident 1 publish >/dev/null
gleich "nach 'alles löschen' ohne Urkunde keine Nummer" "$(serie 1)" keine
gut "… der Schlüssel ist derselbe, die Urkunde passt wieder" ident 1 accept "$W/g1.km"
gleich "… und die Nummer auch" "$(serie 1)" "$S"

echo "== Käufer"
FRAGE="Kaufvertrag 4711, $(date -u +%F)"
gut "Urkunde kommt von KM" "$FW" check --roots "$ROOTS" --certificate "$W/g1.km"
gut "… und das ist das Gerät" "$FW" check --roots "$ROOTS" --certificate "$W/g1.km" --question "$FRAGE" --proof "$(ident 1 prove "$FRAGE")"
nein "ein anderes Gerät mit derselben Urkunde" "signature" "$FW" check --roots "$ROOTS" --certificate "$W/g1.km" --question "$FRAGE" --proof "$(ident 2 prove "$FRAGE")"
nein "eine alte Antwort" "signature" "$FW" check --roots "$ROOTS" --certificate "$W/g1.km" --question "$FRAGE" --proof "$(ident 1 prove gestern)"

echo "== was nicht geht"
nein "Urkunde eines anderen Geräts" "another device" ident 2 accept "$W/g1.km"
sed 's/000101/000109/' "$W/g1.km" >"$W/falsch.km"
nein "geänderte Nummer" "not a certificate\|signature" ident 1 accept "$W/falsch.km"
mkdir "$W/fremd"; "$FW" keygen --out "$W/fremd.secret" | sed -n 's/^public //p' >"$W/fremd/x.ed25519"
nein "Wurzel, die das Abbild nicht kennt" "KM root" "$ID" accept "$W/g1.km" --state "$W/g1/data" --run "$W/g1/run" --tpm-key "$W/tpm1" --roots "$W/fremd"
nein "Gerät ohne TPM" "no TPM" "$ID" request --state "$W/g9/data" --run "$W/g9/run" --tpm-key /dev/null
cp "$W/g1.km" "$W/g2/data/device.km"; rm -rf "$W/g2/run"
gut "eine fremde Urkunde auf der Platte hält den Start nicht auf" ident 2 publish
gleich "… und gibt keine Nummer" "$(serie 2)" keine
for g in 3 4; do ident "$g" publish >/dev/null; ident "$g" request >"$W/g$g.anfrage"; done
gut "drittes Gerät" linie 3 "$W/g3.km"
nein "die Linie hat nur drei Nummern" "used up" linie 4 "$W/g4.km"
sed 's/ultar-km-request-v1 ./ultar-km-request-v1 0/' "$W/g4.anfrage" >"$W/g9.anfrage"
nein "Anfrage mit fremdem Schlüssel" "signature\|not a certificate" linie 9 "$W/g9.km"
zeremonie geraete-linie "$W/offline" "$LINIE" KM1 201 209 0 >/dev/null; sleep 2; CERT=$W/offline/line-KM1-201.cert
nein "abgelaufene Linie" "allowed" linie 4 "$W/g4.km"
chmod 644 "$W/linie.secret"; nein "Linienschlüssel, den andere lesen können" "readable by others" linie 4 "$W/g4.km"
gut "das Buch stimmt, jede Urkunde hält" "$FW" book --roots "$ROOTS" --book "$W/buch"
sed -i -E '2s/( [0-9a-f]{64}) /\1 9/' "$W/buch/book.txt"   # another day
nein "geändertes Buch" "changed" "$FW" book --roots "$ROOTS" --book "$W/buch"
if [ "$fail" = 0 ]; then echo "FERTIGUNG-TEST: ALLES OK ($n checks)"; else echo "FERTIGUNG-TEST: FEHLER"; exit 1; fi
