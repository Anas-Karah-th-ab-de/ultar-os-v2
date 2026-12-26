#!/usr/bin/env bash
# Keys and the network while a program stores a large file on a slow drive (OFFEN-PLAN 3.30). The first processor reads both for
# everybody; here a second program stands still on it, for it asks for the size of a file and waits for the lock of the file systems.
# Until 25.12.2026 nobody read them until it had that lock: 0.7 s with each MiB on a disk of 1.5 MB/s. Now another processor does
# (never later than after PAUSE ms, 60; the drives here take 87 ms for the smallest piece), and a slow drive gets smaller pieces: the
# second program waits 0.2 s for an answer on average. What the host itself holds up does not count (wirt.py). Four processors: one
# stores, one asks, one sets the keyboard of run 2 up, and the last one must not stand behind the file with one of its looks at disks
# and devices.
#   1. the data partition on a slow disk; keyboard and network card as the start gate has them (PS/2, virtio)
#   2. a slow stick; the keyboard and the network adapter hang at another USB controller. A command of a stick keeps nobody else from
#      theirs, nor does a keyboard that is put in beside the stick and answers nothing: setting it up takes ten seconds (4.23)
#   3. two processors, and the program that stores has a second thread. Its next system call waits until the file is stored, but not
#      on its processor: that is the only one for the program that waits for the keys, which got none of them until 25.12.2026. And
#      one that only computes does not wait at all (3.32)
# BPS: what the slow disk and the slow stick write in a second. With 300000 the smallest piece takes 220 ms: a fault that holds the keys
# up for one piece shows then on a host with many other jobs, too (gegenproben.toml).
# LAENGSTE: how long whoever wants a file waits at most, in ms (1000). With 300000 two of the smallest pieces take 440 ms, one of the
# large ones 870: with 600 the gate tells them apart.
# Needs: mke2fs, mkfs.fat, python3, the image from `IMG=1 scripts/build-kern.sh`.
set -uo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
python3 tools/kern-test/stick_falsch.py "$W/stumm" tastatur 15 > "$W/stumm.log" 2>&1 & stumm=$!
trap 'kill $stumm 2>/dev/null; rm -rf "$W"' EXIT
fail=0
# lauf <what> <log> [variable=value…]: eingabe-warten.py beside the storing program
lauf() {
  local was=$1 log=$2; shift 2
  env SMP=4 MEM=1536 EINGABE_LOG="$W/$log.gast" "$@" timeout 900 python3 tools/kern-test/eingabe-warten.py "$IMG" > "$W/$log" 2>&1
  grep -aE "^(ok  |FAIL)" "$W/$log" | sed "s/^\(ok    \|FAIL  \)/\1$was: /"
  grep -aq "^EINGABE-WARTEN: ALLES OK" "$W/$log" || { fail=1; echo "--- $was"; tail -5 "$W/$log"; tail -c 1500 "$W/$log.gast"; }
}
SLOW="format=raw,throttling.bps-write=${BPS:-750000}" PAUSE="${PAUSE:-60}"
mke2fs -q -t ext4 "$W/daten.ext4" 96M
python3 tools/kern-test/gptimg.py "$W/daten.img" "ultar-data:linux:$W/daten.ext4"
lauf "slow disk" platte PAUSE="$PAUSE" STEHT="/bin/grossdatei sperre /data" \
  QARGS="-drive file=$W/daten.img,if=none,id=c,$SLOW -device virtio-blk-pci,drive=c -nic user,model=virtio-net-pci"
# (4 KiB clusters, as sticks have at least: with 512 bytes the table of this file alone is 400 KB, written at its end in one go)
truncate -s 1G "$W/stick.img"; mkfs.fat -F 32 -s 8 "$W/stick.img" > /dev/null
lauf "slow stick" stick PAUSE="$PAUSE" STEHT="/bin/grossdatei sperre /media/usb1-0" TASTATUR=/dev/input/event2 \
  NEBENBEI="device_add usb-redir,bus=x1.0,chardev=stumm" \
  QARGS="-device qemu-xhci,id=x1 -drive file=$W/stick.img,if=none,id=c,$SLOW -device usb-storage,bus=x1.0,drive=c -chardev socket,id=stumm,path=$W/stumm
    -device qemu-xhci,id=x2 -device usb-kbd,bus=x2.0 -netdev user,id=n -device usb-net,bus=x2.0,netdev=n"
# (not `sed | grep -q`: grep ends at its find, sed then fails to write the rest, and `pipefail` makes that a no)
sed '/GROSSDATEI: GEWARTET/,$d' "$W/stick.gast" > "$W/stick.bis"
if grep -aq "device attached (Tastatur" "$W/stick.bis"; then
  echo "ok    slow stick: a keyboard that answers nothing was set up while the file was being stored"
else echo "FAIL  slow stick: a keyboard that answers nothing was set up while the file was being stored"; fail=1; fi
lauf "two threads" faeden SMP=2 STEHT="/bin/grossdatei aufrufen /data" DANACH="/bin/grossdatei rechnen /data" \
  QARGS="-drive file=$W/daten.img,if=none,id=c,format=raw,throttling.bps-write=1500000 -device virtio-blk-pci,drive=c -nic user,model=virtio-net-pci"
[ $fail = 0 ] && echo "NEBENHER: ALLES OK" || echo "NEBENHER: FEHLER"
exit $fail
