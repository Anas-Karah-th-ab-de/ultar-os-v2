#!/usr/bin/env bash
# Unbind and bind of the kernel's drivers through sysfs (OFFEN-PLAN 3.20, docs/archiv/integration/kernel-device-interfaces.md):
# virtio-blk, NVMe, AHCI, SDHCI, IDE, HDA and AC'97 sound, bochs-vga, the network cards virtio-net, e1000, RTL8139, vmxnet3, the display virtio-gpu, the SMBus controller and an xHCI
# controller with keyboard, mouse, stick, hub, network adapter and sound card behind it are taken off their driver
# and given back RUNDEN times (default 40) while the system runs from another disk. Every round the device is quiet
# (no bus mastering), bound again and healthy (a disk: sector 0 read); at the end no memory stays behind. The boot
# disk, a disk with a mounted file system and the USB controller of a mounted stick are refused with EBUSY. Behind VT-d, so that a device that still wrote into
# a buffer given back would show as a DMA fault - without interrupt remapping, or the kernel would hand the cards to
# driver processes (drivers::user_mode) and its own drivers would not be the ones under test.
# IMG=<start image> (default out/ultar-kern-esp.img, IMG=1 scripts/build-kern.sh), OUT=<log>. Verdict line: TREIBER-ABBAU: ALLES OK.
set -uo pipefail
cd "$(dirname "$0")/../.."
SRC="${IMG:-out/ultar-kern-esp.img}"; R=${RUNDEN:-40}
W=$(mktemp -d "${TMPDIR:-/tmp}/treiber-abbau.XXXXXX"); trap 'rm -rf "$W"' EXIT
LOG="${OUT:-out/treiber-abbau.log}"; mkdir -p "$(dirname "$LOG")"
cp "$SRC" "$W/esp.img"
for d in virtio nvme ahci sd ide usb; do truncate -s 32M "$W/leer-$d.img"; done
for v in voll voll-usb; do truncate -s 32M "$W/$v.img"; mkfs.vfat "$W/$v.img" >/dev/null; done
Q="-device intel-iommu,intremap=off,caching-mode=on,device-iotlb=on"
V="disable-legacy=on,iommu_platform=on,ats=on"
D="-audiodev none,id=stumm"
for d in virtio nvme ahci sd ide usb; do D="$D -drive file=$W/leer-$d.img,if=none,id=l$d,format=raw"; done
D="$D -drive file=$W/voll.img,if=none,id=voll,format=raw -device virtio-blk-pci,drive=voll,$V"
D="$D -device virtio-blk-pci,drive=lvirtio,$V -device nvme,drive=lnvme,serial=abbau -device ich9-ahci,id=ab"
D="$D -device ide-hd,bus=ab.0,drive=lahci -device intel-hda -device hda-duplex,audiodev=stumm -device virtio-gpu-pci,$V"
D="$D -device sdhci-pci -device sd-card,drive=lsd -device piix3-ide,id=pide -device ide-hd,bus=pide.0,drive=lide -device AC97,audiodev=stumm"
D="$D -device qemu-xhci,id=uv -drive file=$W/voll-usb.img,if=none,id=vollusb,format=raw -device usb-storage,bus=uv.0,drive=vollusb"
D="$D -device qemu-xhci,id=ux,p2=8,p3=8 -device usb-kbd,bus=ux.0,port=1 -device usb-hub,bus=ux.0,port=2 -device usb-mouse,bus=ux.0,port=2.1"
D="$D -device usb-storage,bus=ux.0,port=3,drive=lusb -device usb-audio,bus=ux.0,port=4,audiodev=stumm -netdev user,id=un -device usb-net,bus=ux.0,port=5,netdev=un"
i=0; for n in "virtio-net-pci,$V" e1000 rtl8139 vmxnet3; do i=$((i + 1)); D="$D -netdev user,id=a$i -device $n,netdev=a$i"; done
set --
T="virtio-blk nvme gen-ahci gen-sdhci gen-ide gen-hda gen-ac97 virtio-net gen-intel-eth gen-rtl8139 vmxnet3 virtio-gpu gen-bochs-vga gen-smbus gen-xhci"
for t in $T; do set -- "$@" "/bin/geraetetest --abbau $t $R"; done
PREARGS="$Q" DEV="virtio-blk-pci,$V" NIC="virtio-net-pci,$V" QARGS="$D" SMP="${SMP:-2}" MEM=1024 WAIT=240 \
  timeout 2000 python3 tools/kern-test/qtest.py "$W/esp.img" "geraete" "platten" "$@" "iommu" "platten" > "$LOG" 2>&1
fail=0
for t in $T; do
  if grep -aq "GERAETETEST-ABBAU $t: ALLES OK" "$LOG"; then
    echo "ok    $t: $(grep -a -- "--     $t: .* Runden" "$LOG" | tr -d '\r' | sed 's/^--  *//')"
  else echo "FAIL  $t"; fail=1; fi
done
# every disk keeps its place and its name: the console's list is the same before and after
if python3 -I - "$LOG" <<'PY'; then echo "ok    disks keep place and name"; else echo "FAIL  disks changed place or name"; fail=1; fi
import re, sys
text = open(sys.argv[1], "rb").read().decode("utf-8", "replace").replace("\r", "")
lists = [[z for z in t.split("ultar-kern:")[0].splitlines()[1:] if re.match(r"\d+: ", z)] for t in re.split(r"ultar-kern:[^>\n]*> platten\b", text)[1:]]
print("\n".join(lists[0]) if lists else "no list")
sys.exit(0 if len(lists) == 2 and len(lists[0]) >= 6 and lists[0] == lists[1] else 1)
PY
n=$(grep -ac "gehaltene Platte wird mit EBUSY abgelehnt" "$LOG")
[ "$n" -ge 3 ] && echo "ok    held disks refused ($n: boot disk, mounted FAT, mounted stick)" || { echo "FAIL  held disks refused ($n of 3)"; fail=1; }
grep -aqiE "kernel panic|PANIK|AUSNAHME" "$LOG" && { echo "FAIL  kernel stop"; fail=1; }
if grep -aqE "\[iommu\] fault [0-9]+: device|dma gestoppt" "$LOG"; then echo "FAIL  DMA fault"; grep -aE "\[iommu\] fault [0-9]+:|dma gestoppt" "$LOG" | head -5; fail=1; fi
grep -aq "^dma-schutz: an" "$LOG" && grep -aq "^dma-fehler: 0 " "$LOG" && echo "ok    no DMA fault behind VT-d" || { echo "FAIL  VT-d was not on or counted a fault"; fail=1; }
if [ "$fail" = 0 ]; then echo "TREIBER-ABBAU: ALLES OK"; else grep -a "FEHLER" "$LOG" | head -20; echo "TREIBER-ABBAU: FEHLER"; exit 1; fi
