#!/usr/bin/env bash
# TCP of the kernel over a way that loses segments, against Linux' TCP (tcp-verlust.py, OFFEN-PLAN 8.3): in a network
# namespace of its own, so nothing is left behind. Without root in a user namespace as well; root needs none, and in one
# it could not enter the folder of another user (the runner's workspace, 25.12.2026). IMG=<esp image>; URTEIL=0 only
# measures. Verdict line: "TCP-VERLUST: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
ns=(unshare -n); [ "$(id -u)" = 0 ] || ns=(unshare -Urn)
if timeout 600 "${ns[@]}" python3 tools/kern-test/tcp-verlust.py "$IMG"; then echo "ok    TCP-VERLUST"; else echo "FAIL  TCP-VERLUST"; exit 1; fi
