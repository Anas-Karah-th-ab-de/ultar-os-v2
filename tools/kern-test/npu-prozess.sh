#!/usr/bin/env bash
# The Intel NPU as a driver process (OFFEN-PLAN 7.24 e) on the Beelink GTi15 Ultra without touching
# its boot: the NPU (8086:7d1d) is taken from Linux' intel_vpu, passed to the Ultar kernel under KVM
# with VFIO behind an emulated VT-d with interrupt remapping (the kernel hands a device to a process
# only where it can isolate it), and ALWAYS given back when the script ends. In the guest the switch
# \ultar\treiberprozess names the NPU, the kernel binds no driver to it, the kernel console starts
# ultar-npu-treiber with the one right device_handle, and acceltest runs on /dev/accel/accel0 – the
# node of the kernel, served over the NPU bridge by the process.
#
# Usage (on the target, as root):  npu-prozess.sh <ultar-kern-esp.img> <bin-dir>
#   <bin-dir> holds ultar-npu-treiber and acceltest (static), the image is the kernel's test medium
#   (IMG=1 scripts/build-kern.sh). LIMIT=<seconds> per run (default 240).
# Needs: qemu-system-x86_64 (KVM), OVMF 4M, mtools, python3, the NPU firmware under /lib/firmware.
# Prints PASS/FAIL lines and "NPU-PROZESS: ALLES OK" or "NPU-PROZESS: FEHLER".
set -euo pipefail
IMG="${1:?usage: npu-prozess.sh <ultar-kern-esp.img> <bin-dir>}"
BINS="${2:?usage: npu-prozess.sh <ultar-kern-esp.img> <bin-dir>}"
cd "$(dirname "$0")/../.."
[ "$(id -u)" = 0 ] || { echo "run as root"; exit 1; }
for f in "$IMG" "$BINS/ultar-npu-treiber" "$BINS/acceltest"; do [ -r "$f" ] || { echo "$f missing"; exit 1; }; done
for c in qemu-system-x86_64 mcopy python3; do command -v "$c" >/dev/null || { echo "$c missing"; exit 1; }; done
NPU=""
for d in /sys/bus/pci/devices/*; do
  [ "$(cat "$d/vendor")" = 0x8086 ] && [ "$(cat "$d/device")" = 0x7d1d ] && { NPU=$(basename "$d"); break; }
done
[ -n "$NPU" ] || { echo "no Intel NPU 8086:7d1d on this machine"; exit 1; }
SYS=/sys/bus/pci/devices/$NPU
others=$(ls "$SYS/iommu_group/devices" | grep -v "^$NPU$" || true)
[ -z "$others" ] || { echo "IOMMU group of $NPU has other devices ($others) - refusing"; exit 1; }
for n in "$SYS"/accel/accel*; do
  [ -e "$n" ] || continue
  node=/dev/accel/$(basename "$n")
  for fd in /proc/[0-9]*/fd/*; do
    [ "$(readlink "$fd" 2>/dev/null)" = "$node" ] && { echo "a process uses $node - nothing was changed"; exit 1; }
  done
done
FW=""
for f in /lib/firmware/intel/vpu/vpu_37xx_v1.bin /lib/firmware/intel/vpu/vpu_37xx_v1.bin.zst; do [ -r "$f" ] && { FW=$f; break; }; done
[ -n "$FW" ] || { echo "no NPU firmware under /lib/firmware/intel/vpu"; exit 1; }
W="$(mktemp -d /tmp/npu-proz.XXXXXX)"
drv_of() { basename "$(readlink -f "$SYS/driver" 2>/dev/null)" 2>/dev/null || echo none; }
ORIG=$(drv_of)
echo "NPU $NPU, driver before: $ORIG"

give_back() {
  set +e
  pkill -f "qemu-system-x86_64.*$NPU" 2>/dev/null
  sleep 1
  if [ "$(drv_of)" != "$ORIG" ]; then
    [ "$(drv_of)" = none ] || echo "$NPU" > "$SYS/driver/unbind"
    echo > "$SYS/driver_override"
    if [ "$ORIG" != none ]; then
      echo "$NPU" > /sys/bus/pci/drivers_probe
      sleep 2
      [ "$(drv_of)" = "$ORIG" ] || { modprobe "$ORIG"; echo "$NPU" > "/sys/bus/pci/drivers/$ORIG/bind" 2>/dev/null; sleep 2; }
    fi
  fi
  echo "driver after the test: $(drv_of) (was $ORIG)"
  rm -rf "$W"
}
trap give_back EXIT INT TERM

cp "$IMG" "$W/esp.img"
mdel -i "$W/esp.img" ::/bin/ultar-compositor ::/bin/ultar-compositor-testclient 2>/dev/null || true
mcopy -o -i "$W/esp.img" "$BINS/ultar-npu-treiber" "$BINS/acceltest" ::/bin/
case "$FW" in *.zst) zstd -dcq "$FW" > "$W/vpu.bin" ;; *) cp "$FW" "$W/vpu.bin" ;; esac
mmd -i "$W/esp.img" ::/lib ::/lib/firmware ::/lib/firmware/intel ::/lib/firmware/intel/vpu 2>/dev/null || true
mcopy -o -i "$W/esp.img" "$W/vpu.bin" ::/lib/firmware/intel/vpu/vpu_37xx_v1.bin
mmd -i "$W/esp.img" ::/ultar 2>/dev/null || true
printf '8086:7d1d\n' > "$W/treiberprozess"
mcopy -o -i "$W/esp.img" "$W/treiberprozess" ::/ultar/treiberprozess

modprobe vfio-pci
[ "$ORIG" = none ] || echo "$NPU" > "$SYS/driver/unbind"
echo vfio-pci > "$SYS/driver_override"
echo "$NPU" > /sys/bus/pci/drivers_probe
[ "$(drv_of)" = vfio-pci ] || { echo "vfio-pci did not take $NPU"; exit 1; }

START="treiberprozess /bin/ultar-npu-treiber 8086:7d1d"
LOG="${NPU_PROZESS_LOG:-out/npu-prozess.log}"
mkdir -p "$(dirname "$LOG")"
# KVM with the host's processor, an emulated VT-d with interrupt remapping and the cache mode VFIO
# needs (39-bit addresses: the Beelink's IOMMU has 41, QEMU's default 48 is refused), the NPU at the
# address it has under the kernel driver's tests
MACHINE="q35,kernel-irqchip=split" CPU=host MEM=2048 SMP=4 WAIT="${LIMIT:-240}" \
  PREARGS="-enable-kvm -device intel-iommu,intremap=on,eim=off,caching-mode=on,aw-bits=39" \
  DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" \
  QARGS="-device vfio-pci,host=$NPU,id=npu,addr=0b.0" \
  timeout 1200 python3 tools/kern-test/qtest.py "$W/esp.img" "$START" \
    "?accel/accel0: npu ueber die npu-bruecke" "/bin/acceltest" "zeige /proc/ultar/pci-griffe" > "$LOG" 2>&1 || true
fail=0
for want in "interrupt remapping on" "-> benutzermodus (treiberprozess, /dev/ultar/pci)" "nur das recht device_handle" \
  "npu ueber die npu-bruecke" "ACCELTEST: ALLES OK" "npu accel0 aktiv"; do
  if grep -aqF -- "$want" "$LOG"; then echo "ok    npu-prozess: $want"; else echo "FAIL  npu-prozess: $want"; fail=1; fi
done
grep -aE "ultar-npu-treiber|ACCELTEST|acceltest|npu-bruecke|\[accel\]|PANIK|Ausnahme" "$LOG" | head -60 || true
if [ "$fail" = 0 ]; then echo "NPU-PROZESS: ALLES OK"; else echo "NPU-PROZESS: FEHLER (log: $LOG)"; tail -40 "$LOG"; exit 1; fi
