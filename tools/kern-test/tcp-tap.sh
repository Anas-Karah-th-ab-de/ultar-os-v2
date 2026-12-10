#!/usr/bin/env bash
# TCP throughput of the Ultar kernel against a Linux peer (window scaling, congestion control):
# QEMU on a tap device (tap7, 10.0.7.1, DHCP from dnsmasq: guest 10.0.7.15), `filter-buffer` holds
# frames for BUF_US µs (adds round-trip time, default 5000), optional loss: LOSS=<percent> drops that
# share of the guest's data segments on the host (iptables statistic) – the guest's sender has to repeat.
#   download: busybox wget in the guest fetches 64 MiB from a Python server on the host
#   upload:   the host fetches 32 MiB from busybox httpd in the guest (port 8080 opened by `firewall`)
# Needs root, /dev/net/tun, iproute2, dnsmasq-base, iptables; an image with /bin/busybox (busybox-static).
# IMG=<esp image> (else out/ultar-kern-esp.img); TAG=<name> (logs and pcap: /tmp/tcp-tap-<TAG>.*).
# Prints "DL <MB/s>" and "UL <MB/s>"; a capture of the guest's NIC for the window and option check.
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="$(realpath "${IMG:-out/ultar-kern-esp.img}")"; TAG="${TAG:-run}"; BUF_US="${BUF_US:-5000}"; LOSS="${LOSS:-0}"
WORK=$(mktemp -d); HP=$((30000 + RANDOM % 5000)); OUT=/tmp/tcp-tap-$TAG
ip link show tap7 >/dev/null 2>&1 || { ip tuntap add dev tap7 mode tap; ip addr add 10.0.7.1/24 dev tap7; }
ip link set tap7 up
RULE=(INPUT -i tap7 -p tcp --sport 8080 -m statistic --mode random --probability "$(python3 -c "print($LOSS/100)")" -j DROP)
cleanup() {
  kill "${HTTP:-}" 2>/dev/null || true
  [ -f "$WORK/dnsmasq.pid" ] && kill "$(cat "$WORK/dnsmasq.pid")" 2>/dev/null || true
  [ "$LOSS" != 0 ] && iptables -D "${RULE[@]}" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT
[ "$LOSS" != 0 ] && iptables -A "${RULE[@]}"
dnsmasq --interface=tap7 --bind-interfaces --except-interface=lo --dhcp-range=10.0.7.10,10.0.7.50,1h \
  --dhcp-host=52:54:00:12:34:56,10.0.7.15 --no-resolv --port=0 --pid-file="$WORK/dnsmasq.pid" --log-facility="$WORK/dnsmasq.log"
head -c $((64 << 20)) /dev/zero > "$WORK/big.bin"
(cd "$WORK" && exec python3 -m http.server "$HP" --bind 10.0.7.1 >/dev/null 2>&1) & HTTP=$!
# the host side of the upload: wait for the guest's httpd, fetch, time it
( python3 -I - > "$OUT.ul" 2>&1 <<'PY'
import socket, time, urllib.request
for _ in range(600):
    try:
        socket.create_connection(("10.0.7.15", 8080), 0.5).close(); break
    except OSError:
        time.sleep(0.5)
t, n = time.time(), 0
with urllib.request.urlopen("http://10.0.7.15:8080/up", timeout=300) as r:
    while b := r.read(1 << 20):
        n += len(b)
d = time.time() - t
print("UL %.1f MB/s (%d bytes in %.2f s)" % (n / d / 1e6, n, d))
PY
  touch "$WORK/done" ) &
UL=$!
QARGS="-object filter-dump,id=f,netdev=n,file=$OUT.pcap,maxlen=96 -object filter-buffer,id=fb,netdev=n,interval=$BUF_US" \
NETDEV="tap,id=n,ifname=tap7,script=no,downscript=no" SMP="${SMP:-2}" WAIT=60 timeout 900 python3 tools/kern-test/qtest.py "$IMG" \
  "/bin/busybox sh -c 'sleep 8; t0=\$(busybox date +%s); busybox wget -q -O /dev/null http://10.0.7.1:$HP/big.bin; echo DL-RC \$? \$t0 \$(busybox date +%s)'" \
  "firewall offen 8080" \
  "/bin/busybox sh -c 'busybox dd if=/dev/zero of=/tmp/up bs=1048576 count=32 2>/dev/null; busybox httpd -p 8080 -h /tmp; i=0; until busybox wget -q -O /dev/null http://10.0.7.1:$HP/done 2>/dev/null || [ \$i -ge 300 ]; do i=\$((i+1)); busybox sleep 1; done'" \
  > "$OUT.log" 2>&1 || true
wait "$UL" || true
grep -aoE "DL-RC [0-9]+" "$OUT.log" | head -1
# the download's rate from the capture (the guest's clock has whole seconds only): first to last data
# segment of the host's server on the first connection (later ones are the guest asking for "done"), and
# the largest window field the guest announced
python3 -I - "$OUT.pcap" "$HP" <<'PY'
import struct, sys
f = open(sys.argv[1], "rb"); f.read(24); port = int(sys.argv[2]); t0 = t1 = conn = None; n = 0; win = 0
while len(h := f.read(16)) == 16:
    ts, us, incl, _ = struct.unpack("<IIII", h); d = f.read(incl); t = ts + us / 1e6
    if len(d) < 54 or d[12:14] != b"\x08\x00" or d[23] != 6:
        continue
    ihl = (d[14] & 15) * 4; tcp = d[14 + ihl:]; sp, dp = struct.unpack(">HH", tcp[:4])
    size = struct.unpack(">H", d[16:18])[0] - ihl - (tcp[12] >> 4) * 4
    if sp == port and size > 0 and conn in (None, dp):
        conn = dp; t0 = t0 or t; t1 = t; n += size
    if dp == port and not tcp[13] & 2:
        win = max(win, struct.unpack(">H", tcp[14:16])[0])
if t0 and t1 > t0:
    print("DL %.1f MB/s (%d bytes in %.2f s), largest window field of the guest %d" % (n / (t1 - t0) / 1e6, n, t1 - t0, win))
PY
cat "$OUT.ul"
