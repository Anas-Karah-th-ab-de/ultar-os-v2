#!/usr/bin/env bash
# Rules per network card and per app, and the device's name service, with two played networks (karten-e2e.py, OFFEN-PLAN 8.2b).
# No root, nothing of the computer's own network. IMG=<esp image> (else scripts/build-kern.sh builds one).
# Verdict line: "KARTEN-E2E: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if timeout 600 python3 -B tools/kern-test/karten-e2e.py "$IMG"; then echo "ok    KARTEN-E2E: ALLES OK"; else echo "FAIL  KARTEN-E2E"; exit 1; fi
