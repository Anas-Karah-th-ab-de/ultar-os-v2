#!/usr/bin/env bash
# Two network cards in two networks on the Ultar kernel (route.rs): QEMU with a virtio-net card in
# 10.0.2.0/24 and an e1000 in 10.0.3.0/24, each user network with its own router and the host behind it.
# nettest zwei (kernel/ultar-kern/user/nettest.c) checks: both cards hold a lease, the route table has
# both networks and two default routes, TCP to the host through each network at the same time, the
# metric moves the default route and back; then the cable of the first card is pulled through the QEMU
# monitor: the default route moves to the second card, TCP goes on there; cable back: both again.
# IMG=<esp image> (else scripts/build-kern.sh builds one). Verdict line: "NETZ-ZWEI: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
WORK=$(mktemp -d)
PORT=$((20000 + RANDOM % 20000))
python3 - "$PORT" > "$WORK/listener.log" 2>&1 <<'PY' &
import socket, sys, threading
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(("127.0.0.1", int(sys.argv[1]))); s.listen(8)
def serve(c):
    with c:
        f = c.makefile("rb"); line = f.readline().strip()
        print("listener:", line.decode(errors="replace"), flush=True)
        c.sendall(b"OK " + line + b"\n")
while True:
    c, _ = s.accept(); threading.Thread(target=serve, args=(c,), daemon=True).start()
PY
LISTENER=$!
trap 'kill $LISTENER 2>/dev/null; rm -rf "$WORK"' EXIT
sleep 0.5
log="$WORK/zwei.log"; mon="$WORK/zwei.mon"
MACHINE=q35 NIC="virtio-net-pci,id=nic0" MONITOR="$mon" \
  QARGS="-monitor unix:$mon,server,nowait -netdev user,id=n2,net=10.0.3.0/24 -device e1000,netdev=n2,id=nic1" \
  SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 600 python3 tools/kern-test/qtest.py "$IMG" \
  "/bin/nettest zwei $PORT beide" "!set_link nic0 off" "/bin/nettest zwei $PORT aus" "!set_link nic0 on" "/bin/nettest zwei $PORT ein" \
  > "$log" 2>&1 || true
[ -n "${NETZ_LOG:-}" ] && cp "$log" "$NETZ_LOG-zwei.log"
good=$(grep -ac "NETTEST-ZWEI: ALLES OK" "$log" || true)
if [ "$good" = 3 ] && ! grep -aqiE "kernel panic|PANIK" "$log"; then
  echo "ok    NETZ-ZWEI two cards, two networks: both reached at once, metric moves the default route, cable out/in"
  echo "NETZ-ZWEI: ALLES OK"
else
  echo "FAIL  NETZ-ZWEI"; grep -aE "FEHLER|NETTEST|connect:" "$log" | tail -30; echo "NETZ-ZWEI: FEHLER"; exit 1
fi
