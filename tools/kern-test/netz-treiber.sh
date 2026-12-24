#!/usr/bin/env bash
# A network card driven by a process (SECURITY-AUDIT V-07, docs/archiv/integration/pci-griff.md): the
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
# KARTE=e1000e: the same over an Intel 82574L (QEMU e1000e) and `ultar-netztreiber --e1000`. No switch
# file there: the kernel hands the card over because it can isolate it (drivers::USER_MODE_ISOLATED);
# a second start without the IOMMU shows the kernel driver gen-intel-eth keeping the card.
# KARTE=e1000: the same over an Intel 82540EM (QEMU e1000, no MSI): the switch file names 8086:100e (the
# kernel's own checks use that card), the driver is woken by the card's line interrupt, which the
# kernel watches for it (svcdev/pci/leitung.rs); without the switch the kernel driver keeps the card.
# KARTE=rtl8139: the same over a Realtek RTL8139 (no MSI, 256-byte register BAR): handed over without a
# switch because the kernel isolates it; without VT-d, and with the switch word `kern`, gen-rtl8139 keeps it.
# KARTE=vmxnet3: the same over VMware's vmxnet3 (QEMU vmxnet3, MSI-X) and `ultar-netztreiber --vmxnet3`:
# handed over without a switch where the kernel isolates it; without VT-d, and with `kern`, the kernel
# driver vmxnet3 keeps it.
# KARTE=igb: the same over an Intel 82576 (QEMU igb, MSI) and `ultar-netztreiber --igb`: handed over without a
# switch where the kernel isolates it; the kernel has no driver of its own for it, so without VT-d the card
# stays without a driver and the driver process finds nothing to take.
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
KARTE="${KARTE:-virtio}"
MON="$SCRATCH/mon"
KERN_DRIVER=
KERN_ORIGIN=werkstatt
if [ "$KARTE" = e1000e ]; then
  START="treiberprozess /bin/ultar-netztreiber 8086:fffc -- --e1000"
  NIC_DEV="e1000e,id=nic0"
  WARTE="/bin/netzproz warte 8086:fffc"
  KERN_DRIVER=gen-intel-eth
elif [ "$KARTE" = e1000 ]; then
  printf '8086:100e\n' > "$SCRATCH/treiberprozess"
  mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
  START="treiberprozess /bin/ultar-netztreiber 8086:fffc -- --e1000"
  NIC_DEV="e1000,id=nic0"
  WARTE="/bin/netzproz warte 8086:100e"
  KERN_DRIVER=gen-intel-eth
elif [ "$KARTE" = rtl8139 ]; then
  START="treiberprozess /bin/ultar-netztreiber 10ec:8139 10ec:8138 -- --rtl8139"
  NIC_DEV="rtl8139,id=nic0"
  WARTE="/bin/netzproz warte 10ec:8139"
  KERN_DRIVER=gen-rtl8139
elif [ "$KARTE" = vmxnet3 ]; then
  START="treiberprozess /bin/ultar-netztreiber 15ad:07b0 -- --vmxnet3"
  NIC_DEV="vmxnet3,id=nic0"
  WARTE="/bin/netzproz warte 15ad:07b0"
  KERN_DRIVER=vmxnet3
  KERN_ORIGIN=hand
elif [ "$KARTE" = igb ]; then
  START="treiberprozess /bin/ultar-netztreiber 8086:fffb -- --igb"
  NIC_DEV="igb,id=nic0"
  WARTE="/bin/netzproz warte 8086:fffb"
else
  WARTE="/bin/netzproz warte"
  printf '1af4:1041\n' > "$SCRATCH/treiberprozess"
  mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
  START="treiberprozess /bin/ultar-netztreiber 1af4:1041 1af4:1000"
  NIC_DEV="virtio-net-pci,disable-legacy=on,iommu_platform=on,id=nic0"
fi
MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
  DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" NIC="$NIC_DEV" \
  MONITOR="$MON" QARGS="-monitor unix:$MON,server,nowait" SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 1200 \
  python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" \
  "$START" "$WARTE" "/bin/nettest treiberprozess $PORT" \
  "!set_link nic0 off" "/bin/nettest link 0 treiberprozess" "!set_link nic0 on" "/bin/nettest link 1 treiberprozess" \
  "/bin/netzproz absturz" "$START" "$WARTE" "/bin/nettest treiberprozess $PORT" "zeige /proc/ultar/pci-griffe" > "$LOG" 2>&1 || true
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
case "$KARTE" in e1000|rtl8139)
  # no MSI: the driver ran on the line interrupt the kernel watched
  if grep -aqE "leitungsmeldungen:[1-9]" "$LOG"; then echo "ok    netz-treiber: line interrupt reported (leitungsmeldungen)"; else echo "FAIL  netz-treiber: no line interrupt reported"; fail=1; fi
  ;;
esac
if [ "$KARTE" = e1000 ]; then
  # counter-check: without the switch naming the card the kernel driver keeps it although it is isolated
  mdel -i "$SCRATCH/esp.img" ::/ultar/treiberprozess
  MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
    DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" NIC="e1000" SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 600 \
    python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "$START" "/bin/nettest gen-intel-eth $PORT" > "$LOG.ohne" 2>&1 || true
  for expect in "interrupt remapping on at" "-> gen-intel-eth (werkstatt) ok" "behaelt der kern) - nichts zu tun" "NETTEST: ALLES OK"; do
    if grep -aqF -- "$expect" "$LOG.ohne"; then echo "ok    netz-treiber ohne schalter: $expect"; else echo "FAIL  netz-treiber ohne schalter: $expect"; fail=1; fi
  done
  if grep -aqF -- "-> benutzermodus" "$LOG.ohne"; then echo "FAIL  netz-treiber ohne schalter: card handed over without the switch"; fail=1; fi
fi
if [ "$KARTE" = e1000e ] || [ "$KARTE" = rtl8139 ] || [ "$KARTE" = vmxnet3 ]; then
  # counter-check: without VT-d the kernel cannot isolate the card and keeps its own driver; the
  # driver process finds nothing to take and ends
  MACHINE="q35" DEV="virtio-blk-pci" NIC="$KARTE" SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 600 \
    python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "$START" "/bin/nettest $KERN_DRIVER $PORT" > "$LOG.ohne" 2>&1 || true
  for expect in "-> $KERN_DRIVER ($KERN_ORIGIN) ok" "behaelt der kern) - nichts zu tun" "NETTEST: ALLES OK"; do
    if grep -aqF -- "$expect" "$LOG.ohne"; then echo "ok    netz-treiber ohne iommu: $expect"; else echo "FAIL  netz-treiber ohne iommu: $expect"; fail=1; fi
  done
  if grep -aqF -- "-> benutzermodus" "$LOG.ohne"; then echo "FAIL  netz-treiber ohne iommu: card handed over without isolation"; fail=1; fi
  # the owner's word `kern` in the switch file keeps the kernel driver although the card is isolated
  printf 'kern\n' > "$SCRATCH/treiberprozess"
  mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
  MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
    DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" NIC="$KARTE" SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 600 \
    python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "/bin/nettest $KERN_DRIVER $PORT" > "$LOG.kern" 2>&1 || true
  for expect in "interrupt remapping on at" "-> $KERN_DRIVER ($KERN_ORIGIN) ok" "NETTEST: ALLES OK"; do
    if grep -aqF -- "$expect" "$LOG.kern"; then echo "ok    netz-treiber schalter kern: $expect"; else echo "FAIL  netz-treiber schalter kern: $expect"; fail=1; fi
  done
fi
if [ "$KARTE" = e1000e ]; then
  # the window names a family, not the vendor: with the windows of the other Intel network drivers (igb, ixgbe) and
  # with the former "every network controller" the same driver cannot bind the card the kernel handed over
  rm -f "$SCRATCH/treiberprozess"; mdel -i "$SCRATCH/esp.img" ::/ultar/treiberprozess 2>/dev/null || true
  NICHTS="?behaelt der kern) - nichts zu tun"
  MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
    DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" NIC="$NIC_DEV" SMP="${SMP:-2}" WAIT="${WAIT:-60}" timeout 600 \
    python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "treiberprozess /bin/ultar-netztreiber 8086:fffb 8086:fffa -- --e1000" "$NICHTS" \
    "treiberprozess /bin/ultar-netztreiber 8086:ffff -- --e1000" "$NICHTS" > "$LOG.fenster" 2>&1 || true
  n=$(grep -acF -- "behaelt der kern) - nichts zu tun" "$LOG.fenster" || true)
  if [ "$n" = 2 ] && grep -aqF -- "-> benutzermodus" "$LOG.fenster" && ! grep -aqF -- "rahmenbruecke" "$LOG.fenster"; then
    echo "ok    netz-treiber fremdes fenster: card not bound (x$n)"
  else echo "FAIL  netz-treiber fremdes fenster: bound or not refused (x$n)"; fail=1; fi
fi
if [ "$KARTE" = igb ]; then
  # counter-check: without VT-d the kernel cannot isolate the card and does not hand it over (it has no
  # driver of its own for it); the driver process finds nothing to take and ends
  MACHINE="q35" DEV="virtio-blk-pci" NIC="igb" SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 600 \
    python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "$START" "?behaelt der kern) - nichts zu tun" > "$LOG.ohne" 2>&1 || true
  # (wait for the driver's own line: under KVM a command after the start ends before the process looked)
  if grep -aqF -- "behaelt der kern) - nichts zu tun" "$LOG.ohne"; then echo "ok    netz-treiber ohne iommu: behaelt der kern"; else echo "FAIL  netz-treiber ohne iommu: behaelt der kern"; fail=1; fi
  if grep -aqF -- "-> benutzermodus" "$LOG.ohne"; then echo "FAIL  netz-treiber ohne iommu: card handed over without isolation"; fail=1; fi
fi
if grep -aqiE "kernel panic|PANIK" "$LOG"; then echo "FAIL  netz-treiber: panic"; fail=1; fi
grep -aE "^(FEHLER) " "$LOG" | sed 's/^/      /'
if [ "$fail" != 0 ]; then echo "      listener: $(tr '\n' ' ' < "$SCRATCH/listener.log" | tail -c 300)"; fi
if [ "$fail" = 0 ]; then echo "NETZ-TREIBER: ALLES OK"; else echo "NETZ-TREIBER: FEHLER (log: $LOG)"; exit 1; fi
