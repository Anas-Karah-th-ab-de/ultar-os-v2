#!/usr/bin/env bash
# IPv6 of the kernel against a router, neighbours and an attacker played by ipv6-netz.py (OFFEN-PLAN 3.18), no root.
# IMG=<esp image> (else scripts/build-kern.sh builds one); NICS: the cards, one start each. Verdict: "IPV6-E2E: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
LOG="${IPV6_LOG:-$(mktemp)}"
for nic in ${NICS:-virtio-net-pci e1000e}; do
  if timeout 500 python3 tools/kern-test/ipv6-netz.py "$IMG" "$nic" > "$LOG" 2>&1 && grep -aq "^IPV6: ALLES OK" "$LOG"; then
    echo "ok    IPV6 $nic ($(grep -ac '^ok ' "$LOG") checks)"
  else
    grep -aE "^FEHLER |^IPV6:" "$LOG" || tail -40 "$LOG"; echo "FAIL  IPV6 $nic"; exit 1
  fi
done
echo "IPV6-E2E: ALLES OK"
