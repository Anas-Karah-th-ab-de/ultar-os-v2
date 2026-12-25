#!/usr/bin/env bash
# The 802.1X server of the tests against wpa_supplicant (eap-partner.py, OFFEN-PLAN 8.5), in a user and network namespace of its
# own: no root, nothing is left behind. Verdict line: "EAP-PARTNER: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
command -v wpa_supplicant >/dev/null || { echo "skip  EAP-PARTNER (no wpa_supplicant here)"; exit 0; }
cargo build -q --release -p ultar-eap --example eap-partner
P="${CARGO_TARGET_DIR:-target}/release/examples/eap-partner"
if timeout 400 unshare -Urn python3 tools/kern-test/eap-partner.py "$P"; then echo "ok    EAP-PARTNER"; else echo "FAIL  EAP-PARTNER"; exit 1; fi
