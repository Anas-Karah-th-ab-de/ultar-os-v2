#!/usr/bin/env bash
# A network card driven by a process (SECURITY-AUDIT V-07, docs/integration/pci-griff.md): the
# switch \ultar\treiberprozess names virtio-net 1af4:1041, the kernel binds no driver to it, and
# ultar-netztreiber drives it through /dev/ultar/pci behind VT-d and interrupt remapping; the frames
# cross the frame bridge to the kernel's network stack (kernel/ultar-kern/src/svcdev/pci/netz.rs).
#
#  - the kernel console starts the driver with the one right device_handle and its device window
#    (`treiberprozess`); netzproz warte: its interface has a link, nobody else gets the card;
#  - nettest treiberprozess: the whole wired-network check of netz-e2e.sh over that interface (DHCP
#    lease, DNS, TCP to the host, ping, 512 KiB in one write, 3 MiB to a late reader, firewall,
#    renew, static address), then the cable out and in again (QEMU monitor);
#  - netzproz absturz: SIGKILL to the driver – the interface stays without link, the kernel stops
#    the card (bus mastering and messages off), the driver started again takes it over;
#  - nettest again over the restarted driver.
# Needs the image of `IMG=1 bash scripts/build-kern.sh`. Verdict line: NETZ-TREIBER: ALLES OK.
# Log: $NETZ_TREIBER_LOG (default out/netz-treiber.log).
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${NETZ_TREIBER_LOG:-out/netz-treiber.log}"
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/netz-treiber.XXXXXX")
# the host side of the TCP check: answers every line with "OK <line>"; a port another program holds
# (the range overlaps the host's ephemeral ports) ends the listener at once – take the next one
cat > "$SCRATCH/listener.py" <<'PY'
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
LISTENER=
for _ in 1 2 3 4 5; do
  PORT=$((20000 + RANDOM % 12000))
  python3 "$SCRATCH/listener.py" "$PORT" > "$SCRATCH/listener.log" 2>&1 &
  LISTENER=$!
  sleep 0.5
  kill -0 "$LISTENER" 2>/dev/null && break
  LISTENER=
done
[ -n "$LISTENER" ] || { echo "FAIL  netz-treiber: no free port for the host listener"; exit 1; }
trap 'kill $LISTENER 2>/dev/null; rm -rf "$SCRATCH"' EXIT
# the driver as a static program (the test image has no C library)
RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-netztreiber \
  --target x86_64-unknown-linux-gnu --target-dir "${NETZ_TREIBER_TARGET:-$SCRATCH/target}" || { echo "FAIL  netz-treiber: driver build"; exit 1; }
cp "$IMG" "$SCRATCH/esp.img"
mcopy -i "$SCRATCH/esp.img" "${NETZ_TREIBER_TARGET:-$SCRATCH/target}/x86_64-unknown-linux-gnu/release/ultar-netztreiber" ::/bin/
mmd -i "$SCRATCH/esp.img" ::/ultar 2>/dev/null || true
printf '1af4:1041\n' > "$SCRATCH/treiberprozess"
mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
MON="$SCRATCH/mon"
START="treiberprozess /bin/ultar-netztreiber 1af4:1041 1af4:1000"
MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
  DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" NIC="virtio-net-pci,disable-legacy=on,iommu_platform=on,id=nic0" \
  MONITOR="$MON" QARGS="-monitor unix:$MON,server,nowait" SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 1200 \
  python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" \
  "$START" "/bin/netzproz warte" "/bin/nettest treiberprozess $PORT" \
  "!set_link nic0 off" "/bin/nettest link 0 treiberprozess" "!set_link nic0 on" "/bin/nettest link 1 treiberprozess" \
  "/bin/netzproz absturz" "$START" "/bin/netzproz warte" "/bin/nettest treiberprozess $PORT" "zeige /proc/ultar/pci-griffe" > "$LOG" 2>&1 || true
fail=0
count() { grep -acF -- "$1" "$LOG" || true; }
want() { # <count> <text>
  local n; n=$(count "$2")
  if [ "$n" = "$1" ]; then echo "ok    netz-treiber: $2 (x$n)"; else echo "FAIL  netz-treiber: $2 (x$n, erwartet $1)"; fail=1; fi
}
want 1 "-> benutzermodus (treiberprozess, /dev/ultar/pci)"
want 2 "nur das recht device_handle"
want 2 "NETZPROZ-WARTE: ALLES OK"
want 2 "NETTEST: ALLES OK"
want 2 "NETTEST-LINK: ALLES OK"
want 1 "NETZPROZ-ABSTURZ: ALLES OK"
want 2 "(treiberprozess, rahmenbruecke)"
for expect in "interrupt remapping on at" "freigegeben: bus-master aus, meldungen aus"; do
  if grep -aqF -- "$expect" "$LOG"; then echo "ok    netz-treiber: $expect"; else echo "FAIL  netz-treiber: $expect"; fail=1; fi
done
if grep -aqiE "kernel panic|PANIK" "$LOG"; then echo "FAIL  netz-treiber: panic"; fail=1; fi
grep -aE "^(FEHLER) " "$LOG" | sed 's/^/      /'
if [ "$fail" != 0 ]; then echo "      listener: $(tr '\n' ' ' < "$SCRATCH/listener.log" | tail -c 300)"; fi
if [ "$fail" = 0 ]; then echo "NETZ-TREIBER: ALLES OK"; else echo "NETZ-TREIBER: FEHLER (log: $LOG)"; exit 1; fi
