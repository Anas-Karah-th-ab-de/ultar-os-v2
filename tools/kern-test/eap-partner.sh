#!/usr/bin/env bash
# The 802.1X server of the tests against wpa_supplicant (eap-partner.py, OFFEN-PLAN 8.5), in a user and network namespace of its
# own: nothing is left behind, and no root where a user may have one (else as root, ci.sh). GATE_BIN=<dir>: the gates' programs
# with examples/eap-partner, already built. Verdict line: "EAP-PARTNER: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
command -v wpa_supplicant >/dev/null || { echo "skip  EAP-PARTNER (no wpa_supplicant here)"; exit 0; }
P="${GATE_BIN:-}/examples/eap-partner"
if [ -z "${GATE_BIN:-}" ]; then
  cargo build -q --release -p ultar-eap --example eap-partner
  P="${CARGO_TARGET_DIR:-target}/release/examples/eap-partner"
fi
# (root needs no user namespace, and in one it could not even read a checkout in somebody else's home: CI, 25.12.2026)
EIGEN=-Urn; [ "$(id -u)" != 0 ] || EIGEN=-n
if timeout 400 unshare "$EIGEN" python3 tools/kern-test/eap-partner.py "$P"; then echo "ok    EAP-PARTNER"; else echo "FAIL  EAP-PARTNER"; exit 1; fi
