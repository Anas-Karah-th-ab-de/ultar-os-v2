#!/usr/bin/env bash
# The VPN service on the Ultar kernel against a real WireGuard far side on the host (OFFEN-PLAN 8.5): handshake, a full
# tunnel, the lock, a crash of the service, switching off. No root: the far side is a UDP port behind QEMU's user
# network. IMG=<esp image> (else scripts/build-kern.sh builds one). Verdict line: "VPN-E2E: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release -p ultar-vpnd --example vpnprobe --target x86_64-unknown-linux-gnu
BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release/examples/vpnprobe"
WORK=$(mktemp -d); trap 'kill "${FAR:-}" 2>/dev/null; rm -rf "$WORK"' EXIT
cp "$IMG" "$WORK/esp.img"; strip -o "$WORK/vpnprobe" "$BIN"; mcopy -o -i "$WORK/esp.img" "$WORK/vpnprobe" ::/bin/
PORT=$((20000 + RANDOM % 20000)); "$BIN" server "$PORT" > "$WORK/far.log" 2>&1 & FAR=$!
LOG="${VPN_E2E_LOG:-$WORK/log}"
SMP="${SMP:-2}" WAIT="${WAIT:-150}" timeout 400 python3 tools/kern-test/qtest.py "$WORK/esp.img" "/bin/vpnprobe client 10.0.2.2 $PORT" > "$LOG" 2>&1 || true
if grep -aq "^VPNPROBE: ALLES OK" "$LOG" && ! grep -aqiE "kernel panic|PANIK" "$LOG"; then
  echo "ok    VPN-E2E ($(grep -ac '^ok ' "$LOG") checks)"; echo "VPN-E2E: ALLES OK"
else
  grep -aE "^FEHLER " "$LOG" || tail -30 "$LOG"; cat "$WORK/far.log"; echo "VPN-E2E: FEHLER"; exit 1
fi
