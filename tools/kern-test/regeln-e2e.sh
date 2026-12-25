#!/usr/bin/env bash
# The person's rules for networks and apps (role, trust, names per network; which networks an app uses, OFFEN-PLAN 8.2b) through the
# shipped network service on the Ultar kernel, with two played networks (regeln-e2e.py). No root, nothing of the computer's own
# network. IMG=<esp image> (else scripts/build-kern.sh builds one); DIENSTE_BIN=<dir> with the static programs (dienste-bild.sh).
# Verdict line: "REGELN-E2E: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/kern-test/dienste-bild.sh
services_build
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
services_image "$WORK/esp.img"
if timeout 900 python3 -B tools/kern-test/regeln-e2e.py "$WORK/esp.img"; then echo "ok    REGELN-E2E: ALLES OK"; else echo "FAIL  REGELN-E2E"; exit 1; fi
