#!/usr/bin/env bash
# A DHCP address another device already has: looked for with ARP, declined, the next one taken; then another router with the
# address of the one before (dhcp-konflikt.py, OFFEN-PLAN 8.5). IMG=<esp image> (else scripts/build-kern.sh builds one).
# Verdict line: "DHCP-KONFLIKT: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if timeout 300 python3 tools/kern-test/dhcp-konflikt.py "$IMG"; then echo "ok    DHCP-KONFLIKT"; else echo "FAIL  DHCP-KONFLIKT"; exit 1; fi
