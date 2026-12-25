#!/usr/bin/env bash
# TCP of the kernel over a way that loses segments, against Linux' TCP (tcp-verlust.py, OFFEN-PLAN 8.3): in a user and
# network namespace of its own, so without root, and nothing is left behind. IMG=<esp image>; URTEIL=0 only measures.
# Verdict line: "TCP-VERLUST: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
# (root needs no user namespace, and in one it could not even read a checkout in somebody else's home: CI, 25.12.2026)
EIGEN=-Urn; [ "$(id -u)" != 0 ] || EIGEN=-n
if timeout 600 unshare "$EIGEN" python3 tools/kern-test/tcp-verlust.py "$IMG"; then echo "ok    TCP-VERLUST"; else echo "FAIL  TCP-VERLUST"; exit 1; fi
