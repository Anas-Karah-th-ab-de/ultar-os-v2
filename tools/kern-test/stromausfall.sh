#!/usr/bin/env bash
# Power cut on /data with checksums (OFFEN-PLAN 7.34 c): the kernel works on an encrypted data partition with
# marks behind an NVMe controller with a volatile write cache; QEMU logs every write and every flush
# (blklogwrites). stromausfall.py then builds the states a power cut can leave – any selection of what was not
# flushed – and every one must be readable to the last sector and, its journal replayed, without any finding of
# e2fsck (OFFEN-PLAN 7.35 a). One of them is started twice: every file reads, no block refused, and writing goes on –
# a new small file with fsync costs two flushes there, checksums or not (7.35 b).
# ZUSTAENDE=60: number of states. KERN_ESP=<image>: another kernel (counter-check with an older one).
# Needs: mke2fs, e2fsck, python3, QEMU with blklogwrites, the image from `IMG=1 scripts/build-kern.sh`.
set -euo pipefail
cd "$(dirname "$0")/../.."
W="$(mktemp -d)"; trap 'rm -rf "$W"' EXIT
trap 'echo "FAIL  stromausfall.sh line $LINENO: $BASH_COMMAND (rc $?)"' ERR
PASS="kern-test-passwort"
source tools/kern-test/gate-bin.sh; gate_bin STROMAUSFALL "${CARGO_TARGET_DIR:-target}" -p ultar-luks
TOOL=$BIN/ultar-luks
mkdir "$W/tree"; for i in $(seq 1 20); do head -c $((i * 3000)) /dev/urandom > "$W/tree/alt$i"; done
mke2fs -q -t ext4 -b 1024 -d "$W/tree" "$W/plain.img" 48M
truncate -s 72M "$W/luks.img"
echo "$PASS" | "$TOOL" format "$W/luks.img" "$W/plain.img" --test --pruefsumme
python3 tools/kern-test/gptimg.py "$W/disk.img" "ultar-data:linux:$W/luks.img"
cp "$W/disk.img" "$W/vorher.img"
cp "${KERN_ESP:-out/ultar-kern-esp.img}" "$W/esp.img"
mdel -i "$W/esp.img" ::/bin/ultar-compositor-testclient 2>/dev/null || true
gcc -O2 -static -o "$W/schreibtempo" tools/kern-test/schreibtempo.c
mcopy -o -i "$W/esp.img" "$TOOL" "$W/schreibtempo" ::/bin/
cat > "$W/arbeit.sh" <<'EOS'
b=/bin/busybox
cd /data
$b mkdir -p ordner
i=0
while [ $i -lt ${1:-12} ]; do
  $b dd if=/dev/urandom of=alt$((i % 5 + 1)) bs=3000 count=$((i + 1)) conv=fsync 2>/dev/null
  $b dd if=/dev/zero of=zaehler bs=600 count=1 conv=notrunc,fsync 2>/dev/null
  echo "runde $i" > ordner/neu$i
  $b mv ordner/neu$i ordner/fertig$i
  [ $((i % 3)) = 2 ] && $b rm ordner/fertig$((i - 1))
  i=$((i + 1))
done
$b dd if=/dev/zero of=gross bs=1M count=6 conv=fsync 2>/dev/null
echo ARBEIT-FERTIG
EOS
cat > "$W/lesen.sh" <<'EOS'
b=/bin/busybox
for f in $($b find /data -type f); do $b cat $f > /dev/null || echo "NICHT LESBAR $f"; done
$b dd if=/dev/zero of=/data/danach bs=4096 count=50 conv=fsync 2>/dev/null && echo DANACH-GESCHRIEBEN
/bin/schreibtempo neu /data
$b cat /proc/ultar/integritaet
EOS
mcopy -o -i "$W/esp.img" "$W/arbeit.sh" "$W/lesen.sh" ::/bin/
fail=0
rm -f "$W/log.img"; truncate -s 0 "$W/log.img"
QARGS="-blockdev driver=blklogwrites,node-name=c,file.driver=file,file.filename=$W/disk.img,log.driver=file,log.filename=$W/log.img,log-sector-size=512 -device nvme,drive=c,serial=strom" \
  SMP=2 MEM=1024 WAIT=10 timeout 900 python3 tools/kern-test/qtest.py "$W/esp.img" "/bin/ultar-luks unlock" "@$PASS" \
  "%${WAIT:-600}" "/bin/cat /proc/ultar/integritaet" "/bin/busybox sh /bin/arbeit.sh" > "$W/log1" 2>&1 || true
grep -aq "pruefsumme an" "$W/log1" && grep -aq "^ARBEIT-FERTIG" "$W/log1" || { echo "FAIL  the work on /data did not finish"; tail -30 "$W/log1"; exit 1; }
SEG=1048576
OFF=$(echo "$PASS" | "$TOOL" check "$W/luks.img" | sed -n 's/^ok offset=//p')
S=$(( ($(stat -c %s "$W/luks.img") - OFF) / 512 ))
NUTZ=$(( (S - 1) / 17 * 16 * 512 ))
BEHALTEN="$W/wieder.img" python3 tools/kern-test/stromausfall.py "$W/vorher.img" "$W/log.img" "$W" "$TOOL" "$PASS" "$SEG" "$NUTZ" \
  "${ZUSTAENDE:-60}" || { echo "FAIL  STROMAUSFALL: /data after a power cut (see above)"; exit 1; }
# the machine starts again on such a state, twice
for n in 1 2; do
  QARGS="-drive file=$W/wieder.img,if=none,id=c,format=raw -device nvme,drive=c,serial=strom" SMP=2 MEM=1024 WAIT=10 \
    timeout 400 python3 tools/kern-test/qtest.py "$W/esp.img" "/bin/ultar-luks unlock" "@$PASS" "%120" "/bin/busybox sh /bin/lesen.sh" > "$W/log2" 2>&1 || true
  grep -aq "^manipuliert 0" "$W/log2" && grep -aq "^DANACH-GESCHRIEBEN" "$W/log2" && ! grep -aq "^NICHT LESBAR" "$W/log2" \
    || { echo "FAIL  start $n after the power cut"; tail -20 "$W/log2"; fail=1; }
  f=$(tr -d '\r' < "$W/log2" | sed -n 's/^TEMPO flush4k \([0-9.]*\) .*/\1/p')
  if awk "BEGIN { exit !(\"$f\" != \"\" && $f + 0 >= 1.9 && $f + 0 < 2.5) }"; then echo "ok    start $n: $f flushes per new file with fsync"
  else echo "FAIL  start $n: ${f:-no} flushes per new file with fsync (two: before and after the commit block)"; fail=1; fi
done
cat "$W/log1" "$W/log2" | grep -aqiE "kernel panic|PANIK" && { echo "FAIL  kernel panic"; fail=1; }
[ "$fail" = 0 ] || exit 1
echo "ok    STROMAUSFALL: every sector of /data readable after every cut, started again and written (QEMU, NVMe with write cache)"
