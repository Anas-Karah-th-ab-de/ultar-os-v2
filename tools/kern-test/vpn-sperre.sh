#!/usr/bin/env bash
# The tunnel interface /dev/net/tun and the VPN lock of the kernel (tuntest.c, OFFEN-PLAN 8.5): packets in and out,
# segments for its MTU, nothing around a full tunnel - not while the server is looked for, not when the tunnel breaks,
# not for a connection from before. No root. IMG=<esp image> (else scripts/build-kern.sh builds one).
# Verdict line: "VPN-SPERRE: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
LOG="${VPN_LOG:-$(mktemp)}"
# (restrict: what leaves for elsewhere gets no answer at all, so an attempt keeps repeating itself)
NETDEV="user,id=n,restrict=on,guestfwd=tcp:10.0.2.100:8080-cmd:echo LAN-OK" SMP="${SMP:-2}" WAIT="${WAIT:-120}" \
  timeout 400 python3 tools/kern-test/qtest.py "$IMG" "/bin/tuntest" > "$LOG" 2>&1 || true
if grep -aq "^TUNTEST: ALLES OK" "$LOG" && ! grep -aqiE "kernel panic|PANIK" "$LOG"; then
  echo "ok    VPN-SPERRE ($(grep -ac '^ok ' "$LOG") checks)"; echo "VPN-SPERRE: ALLES OK"
else
  grep -aE "^FEHLER " "$LOG" || tail -30 "$LOG"; echo "VPN-SPERRE: FEHLER"; exit 1
fi
