#!/usr/bin/env bash
# The image without the device mesh, really built and started (OFFEN-PLAN 6.6; tools/vm/test-ohne-verbund.sh checks only
# the lists it is made of):
#   1 tools/vm/make-vmware.sh with OHNE_VERBUND=1; its own check starts the installed disk in QEMU: every service of an
#     ordinary image but `mesh`, the system apps installed, the lock screen
#   2 the system partition of the finished disk, read with debugfs: no program, no service file, no rule for port 47810,
#     Settings registered with `--without mesh`
#   3 the disk driven through emulated input like the ordinary image (vmware-input.py gate): unlocked, the start menu,
#     the system apps open
# BIN=<dir>: static programs already built, for example by vmware-input-e2e.sh on this computer
# (target/x86_64-unknown-linux-gnu/release); without it they are built. GATE=0 leaves step 3 out (no tesseract here).
# A gate of tools/kern-test/ci.sh (--lauf eingabe: train, main, nightly run). Verdict line: "ABBILD-OHNE-VERBUND: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH=$PATH:/usr/sbin:/sbin
OUT=out/vmware; T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
fail() { echo "ABBILD-OHNE-VERBUND: FEHLER ($*)"; exit 1; }
export OHNE_VERBUND=1 ACCEL=${ACCEL:-$([ -w /dev/kvm ] && echo kvm || echo tcg)}
mkdir -p "$OUT"
(umask 077; printf '739104826153\n' >"$OUT/test.password")
VM_PASSWORD_FILE=$OUT/test.password CHECK=0 bash tools/vm/make-vmware.sh >"$OUT/ohne-verbund-bau.log" 2>&1 \
  || { tail -20 "$OUT/ohne-verbund-bau.log"; fail "Bau oder erster Start"; }
grep "^VMWARE-CHECK: OK" "$OUT/ohne-verbund-bau.log" || fail "kein Start in QEMU"
disk=$OUT/UltarOS-v2/UltarOS-v2.vmdk
qemu-img convert -O raw "$disk" "$T/disk.raw"
read -r start sectors < <(python3 tools/vm/vmware-vm.py part "$T/disk.raw" ultar-system-a) || fail "Systempartition"
dd if="$T/disk.raw" of="$T/system.ext4" bs=1M iflag=skip_bytes,count_bytes skip=$((start * 512)) \
  count=$((sectors * 512)) status=none
rm "$T/disk.raw"
there() { debugfs -R "stat $1" "$T/system.ext4" 2>/dev/null | grep -q "Type:"; }
there /usr/bin/ultar-settings || fail "das Systemabbild ist nicht lesbar"
for f in /usr/bin/ultar-mesh /etc/ultar/services/mesh.toml; do ! there "$f" || fail "$f ist im Abbild"; done
debugfs -R "cat /etc/ultar/firewall" "$T/system.ext4" 2>/dev/null >"$T/firewall"
grep -q "^sperre ziel " "$T/firewall" && ! grep -v "^#" "$T/firewall" | grep -q 47810 || fail "Port 47810 in der Brandmauer"
debugfs -R "cat /usr/lib/ultar/apps/settings.uap" "$T/system.ext4" 2>/dev/null | tar -xO ultar-manifest.toml |
  grep -q '"--without", "mesh"' || fail "Einstellungen ohne --without mesh"
echo "ok    im Abbild ist nichts vom Verbund"
if [ "${GATE:-1}" != 0 ]; then
  VMDK=$disk VM_PASSWORD_FILE=$OUT/test.password INPUT_OUT=$OUT/ohne-verbund INPUT_RUNS=${INPUT_RUNS:-usb} bash tools/vm/vmware-input-e2e.sh ||
    fail "Bedienung"
fi
echo "ABBILD-OHNE-VERBUND: ALLES OK"
