#!/usr/bin/env bash
# USB4 driver test on a Beelink GTi15 Ultra without touching its boot: the IOMMU group of the
# integrated USB4 host interfaces (00:0d.0 xHCI, 00:0d.2 NHI0, 00:0d.3 NHI1 - one group) is taken
# from Linux, passed to the Ultar kernel under KVM with VFIO and ALWAYS given back when the
# script ends (also on errors and Ctrl-C). The kernel runs its self test; the verdict line is
# printed at the end (USB4TEST: ALLES OK).
#
# Usage (on the target, as root):  usb4-passthrough.sh <ultar-kern.efi>
#   LIMIT=<seconds>  hard time limit of the VM (default 180)
#   FORCE=1          also when USB devices hang on the Type-C xHCI (they disappear for the test)
# Needs: qemu-system-x86_64 (KVM), OVMF 4M, mtools, dosfstools.
#
# What it does NOT do: stop any service, change the boot, or touch devices outside the group.
set -euo pipefail
EFI="${1:?usage: usb4-passthrough.sh <ultar-kern.efi>}"
[ "$(id -u)" = 0 ] || { echo "run as root"; exit 1; }
[ -r "$EFI" ] || { echo "kernel image $EFI missing"; exit 1; }
for c in qemu-system-x86_64 mcopy mkfs.vfat; do command -v "$c" >/dev/null || { echo "$c missing"; exit 1; }; done
[ -e /dev/kvm ] || { echo "/dev/kvm missing"; exit 1; }
NHI=""
for d in /sys/bus/pci/devices/*; do
  [ "$(cat "$d/class")" = 0x0c0340 ] && { NHI=$(basename "$d"); break; }
done
[ -n "$NHI" ] || { echo "no USB4 host interface on this machine"; exit 1; }
GROUP=$(ls "/sys/bus/pci/devices/$NHI/iommu_group/devices")
echo "USB4 host interface $NHI, IOMMU group: $(echo $GROUP)"
for g in $GROUP; do
  c=$(cat "/sys/bus/pci/devices/$g/class")
  case "$c" in 0x0c0340|0x0c0330) ;; *) echo "group member $g has class $c - refusing"; exit 1 ;; esac
done
for g in $GROUP; do
  for b in /sys/bus/pci/devices/$g/usb*; do
    [ -d "$b" ] || continue
    # devices are <bus>-<port>[.<port>...]; interfaces (with ':') of the root hub do not count
    n=$(ls -d "$b"/[0-9]*-[0-9]* 2>/dev/null | grep -vc ':' || true)
    if [ "$n" != 0 ] && [ "${FORCE:-0}" != 1 ]; then echo "USB devices on $g ($b) - FORCE=1 to go on"; exit 1; fi
  done
done
W="$(mktemp -d /tmp/usb4-pt.XXXXXX)"
drv_of() { basename "$(readlink -f "/sys/bus/pci/devices/$1/driver" 2>/dev/null)" 2>/dev/null || echo none; }
declare -A ORIG
for g in $GROUP; do ORIG[$g]=$(drv_of "$g"); echo "$g driver before: ${ORIG[$g]}"; done
N0=$(dmesg | wc -l)

give_back() {
  set +e
  pkill -f "qemu-system-x86_64.*usb4pt" 2>/dev/null
  sleep 1
  for g in $GROUP; do
    S=/sys/bus/pci/devices/$g
    [ "$(drv_of "$g")" = "${ORIG[$g]}" ] && continue
    [ "$(drv_of "$g")" = none ] || echo "$g" > "$S/driver/unbind"
    echo > "$S/driver_override"
    [ "${ORIG[$g]}" = none ] || echo "$g" > /sys/bus/pci/drivers_probe
  done
  sleep 3
  for g in $GROUP; do echo "$g driver after the test: $(drv_of "$g") (was ${ORIG[$g]})"; done
  ls /sys/bus/thunderbolt/devices 2>/dev/null | tr '\n' ' '; echo
  dmesg | tail -n +"$((N0 + 1))" | grep -iE "thunderbolt|xhci|vfio" | tail -8
  rm -rf "$W"
}
trap give_back EXIT INT TERM

truncate -s 64M "$W/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$W/esp.img" >/dev/null
mmd -i "$W/esp.img" ::/EFI ::/EFI/BOOT ::/bin ::/ultar-kern ::/ultar
mcopy -i "$W/esp.img" "$EFI" ::/EFI/BOOT/BOOTX64.EFI
head -c 262144 /dev/zero | tr '\0' ' ' > "$W/log.txt"; mcopy -i "$W/esp.img" "$W/log.txt" ::/ultar-kern/selbsttest.txt
cp /usr/share/OVMF/OVMF_VARS_4M.fd "$W/vars.fd"

modprobe vfio-pci
for g in $GROUP; do
  S=/sys/bus/pci/devices/$g
  [ "${ORIG[$g]}" = none ] || echo "$g" > "$S/driver/unbind"
  echo vfio-pci > "$S/driver_override"
  echo "$g" > /sys/bus/pci/drivers_probe
  [ "$(drv_of "$g")" = vfio-pci ] || { echo "vfio-pci did not take $g"; exit 1; }
done
DEVS=""
for g in $GROUP; do
  fn=${g##*.}
  if [ "$fn" = 0 ]; then DEVS="$DEVS -device vfio-pci,host=$g,addr=0d.0,multifunction=on"; else DEVS="$DEVS -device vfio-pci,host=$g,addr=0d.$fn"; fi
done

: > "$W/serial.log"
# shellcheck disable=SC2086
timeout "${LIMIT:-180}" qemu-system-x86_64 -name usb4pt -enable-kvm -machine q35 -cpu host -smp 4 -m 2048 \
  -display none -vga none -nodefaults -no-reboot \
  -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd -drive "if=pflash,format=raw,file=$W/vars.fd" \
  -drive "file=$W/esp.img,if=none,id=b,format=raw" -device virtio-blk-pci,drive=b,addr=05.0 \
  $DEVS -serial "file:$W/serial.log" -monitor none 2> "$W/qemu.err" &
qp=$!
while kill -0 "$qp" 2>/dev/null; do
  if grep -aqE "USB4TEST: (ALLES OK|FEHLER|no USB4)|AUSNAHME|PANIK" "$W/serial.log" 2>/dev/null; then sleep 2; kill "$qp" 2>/dev/null; break; fi
  sleep 1
done
wait "$qp" 2>/dev/null || true
echo "--- QEMU: $(head -3 "$W/qemu.err" | tr '\n' ' ')"
echo "--- kernel (usb4, USB4TEST)"
grep -aE "\[usb4\]|USB4TEST|treiber\] 00:0d|panic|PANIK|Ausnahme" "$W/serial.log" | head -80 || true
if grep -aq "USB4TEST: ALLES OK" "$W/serial.log"; then
  echo "VERDICT: USB4TEST: ALLES OK"
else
  echo "VERDICT: $(grep -aE 'USB4TEST: (FEHLER|no USB4)' "$W/serial.log" | tail -1 || echo 'no verdict')"
  echo "--- serial tail"; tail -30 "$W/serial.log"
fi
