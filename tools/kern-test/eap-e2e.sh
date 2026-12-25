#!/usr/bin/env bash
# Signing in at a cable (802.1X, OFFEN-PLAN 8.5) on the Ultar kernel with the shipped services: init, bus, log, network service and
# the sign-in service (user 877: no kernel right, no network) against a switch and a server played outside (eap-kabel.py). For each
# method: a server of a stranger, one with another name, a wrong password – refused, and no address; then the right sign-in, and an
# address at once. Counter-check: a server that knows another password must fail the run. Verdict line: "EAP-E2E: ALLES OK".
# IMG=<esp image> (else scripts/build-kern.sh builds one); METHODS="peap:1.3 …"; EAP_LOG=<file>; BUILD_ONLY=1: only the programs.
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/kern-test/dienste-bild.sh
services_build
PARTNER="$DIENSTE_BIN/examples/eap-partner"
if [ ! -x "$PARTNER" ]; then
  T=x86_64-unknown-linux-gnu
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --target $T -p ultar-eap --example eap-partner
  PARTNER="${CARGO_TARGET_DIR:-target}/$T/release/examples/eap-partner"
fi
if [ "${BUILD_ONLY:-0}" = 1 ]; then exit 0; fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
services_image "$WORK/esp.img"
OUT="${EAP_LOG:-$WORK/eap.txt}"; : > "$OUT"; bad=0
one() { LOG="$OUT.$1" timeout 600 python3 tools/kern-test/eap-kabel.py "$WORK/esp.img" "$PARTNER" "$@" >> "$OUT" 2>&1; }
for m in ${METHODS:-peap:1.3 ttls:1.2 tls:1.3}; do
  if one "${m%:*}" "${m#*:}"; then echo "ok     ${m%:*} over TLS ${m#*:}"; else echo "FEHLER ${m%:*} over TLS ${m#*:}"; bad=1; fi
done
if one peap 1.3 --wrong; then echo "FEHLER counter-check: another password at the server went through"; bad=1
elif grep -aq "the right sign-in: (Failed, Some(Refused))" "$OUT"; then echo "ok     counter-check: refused with another password at the server"
else echo "FEHLER counter-check: failed for another reason"; bad=1; fi
if [ $bad = 0 ]; then echo "ok    EAP-E2E: ALLES OK"; else grep -aE "KABEL|DIENSTE|switch" "$OUT" | tail -40; echo "FAIL  EAP-E2E"; exit 1; fi
