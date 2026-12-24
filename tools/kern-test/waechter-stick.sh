#!/usr/bin/env bash
# The start guards beside an Ultar stick (G1, 24.12.2026): `ultar/disk-irq` lies on the start partition and on a FAT
# volume that is mounted before it (as an installation stick left in the machine). The word that the start went well must
# reach the start partition and leave the stick alone; the next start uses the driver again. Before, the stick took the
# word, the disk kept `trying` and the next start ran without interrupts (and without the Intel display driver).
# Verdict: WAECHTER-STICK: ALLES OK
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
S=$(mktemp -d "${TMPDIR:-/tmp}/waechter-stick.XXXXXX"); trap 'rm -rf "$S"' EXIT
fail=0
check() { if [ "$2" = 0 ]; then echo "ok    waechter-stick: $1"; else echo "FAIL  waechter-stick: $1"; fail=1; fi; }
cp "$IMG" "$S/platte.img"; mmd -i "$S/platte.img" ::/ultar 2>/dev/null
truncate -s 64M "$S/stick.img"; mkfs.vfat -F 32 -n STICK "$S/stick.img" >/dev/null
printf 'nvme=trying\nahci=auto  \n' > "$S/wort"; mmd -i "$S/stick.img" ::/ultar; mcopy -i "$S/stick.img" "$S/wort" ::/ultar/disk-irq
word() { mtype -i "$S/$1.img" ::/ultar/disk-irq | sed -n 's/^nvme=\([a-z]*\).*/\1/p'; }
for n in 1 2; do
  PREARGS="-drive file=$S/stick.img,if=none,id=s,format=raw -device virtio-blk-pci,drive=s" DEV="nvme,serial=platte,bootindex=0" SMP=2 \
    WAIT=60 timeout 200 python3 tools/kern-test/qtest.py "$S/platte.img" "zeige /proc/mounts" > "$S/log.$n" 2>&1
  grep -aqF "[disk-irq] nvme: auto" "$S/log.$n"; check "start $n uses the guarded driver" $?
  grep -aqF "start guard: start confirmed" "$S/log.$n"; check "start $n is confirmed" $?
  [ "$(word platte)" = auto ]; check "start $n: the start partition says auto (is $(word platte))" $?
  [ "$(word stick)" = trying ]; check "start $n: the stick is left alone (is $(word stick))" $?
done
[ "$fail" = 0 ] && { echo "WAECHTER-STICK: ALLES OK"; exit 0; }
grep -aE "disk-irq|\[fs\]" "$S/log.1" | head -20; echo "WAECHTER-STICK: FEHLER"; exit 1
