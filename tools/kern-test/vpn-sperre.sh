#!/usr/bin/env bash
# The tunnel interface /dev/net/tun and the VPN lock of the kernel (tuntest.c, OFFEN-PLAN 8.5): packets in and out,
# segments for its MTU, nothing around a full tunnel - not while the server is looked for, not when the tunnel breaks,
# not for a connection from before. No root. IMG=<esp image> (else scripts/build-kern.sh builds one).
# Verdict line: "VPN-SPERRE: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
LOG="${VPN_LOG:-$WORK/log}"; : > "$LOG"
# part <argument> <verdict line>: one start; the firmware's variables stay from start to start
# (restrict: what leaves for elsewhere gets no answer at all, so an attempt keeps repeating itself)
part() {
  NETDEV="user,id=n,restrict=on,guestfwd=tcp:10.0.2.100:8080-cmd:echo LAN-OK" SMP="${SMP:-2}" WAIT="${WAIT:-120}" \
    QTEST_VARS="$WORK/vars.fd" QTEST_KEEP_VARS=1 \
    timeout 400 python3 tools/kern-test/qtest.py "$IMG" "/bin/tuntest $1" > "$WORK/teil" 2>&1 || true
  cat "$WORK/teil" >> "$LOG"
  grep -aq "^$2: ALLES OK" "$WORK/teil" && ! grep -aqiE "kernel panic|PANIK" "$WORK/teil" && return
  grep -aE "^FEHLER " "$WORK/teil" || tail -30 "$WORK/teil"; echo "VPN-SPERRE: FEHLER ($2)"; exit 1
}
cp /usr/share/OVMF/OVMF_VARS_4M.fd "$WORK/vars.fd"
part "" TUNTEST
part merken TUNTEST-merken
part start TUNTEST-start
part offen TUNTEST-offen
echo "ok    VPN-SPERRE ($(grep -ac '^ok ' "$LOG") checks)"; echo "VPN-SPERRE: ALLES OK"
