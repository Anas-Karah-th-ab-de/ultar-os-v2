#!/usr/bin/env bash
# Encrypted data partition in the Ultar kernel (crypt.rs): cryptsetup formats a LUKS2 volume with a
# known master key and an ext4 inside (the host is the reference), the kernel boots with it as
# ultar-data, `crypttest` unlocks it with that key, reads and writes /data. Afterwards the host opens
# the partition with cryptsetup again: e2fsck clean, the file the kernel wrote is there – so the
# kernel's aes-xts-plain64 matches dm-crypt in both directions.
# Needs: cryptsetup, sudo, mke2fs, debugfs, e2fsck, python3, the image from `IMG=1 scripts/build-kern.sh`.
set -euo pipefail
cd "$(dirname "$0")/../.."
# the mapping ultar-crypt-t is one for the whole computer: a gate of another runner on it waits (the lock is on the program
# file, which every user may read)
exec 7<"$(command -v cryptsetup)"
flock -w 900 7 || { echo "UMGEBUNG: another gate of this computer has kept the LUKS test mapping for 15 minutes"; exit 75; }
W="$(mktemp -d)"
trap 'sudo -n cryptsetup close ultar-crypt-t 2>/dev/null || true; rm -rf "$W"' EXIT
# a command that stops the script under `set -e` writes its own FAIL line (CI 21.12.2026: a missing TEMPO line
# ended part 4 without one)
trap 'echo "FAIL  crypt-data.sh line $LINENO: $BASH_COMMAND (rc $?)"' ERR
PASS="kern-test-passwort"
head -c 64 /dev/urandom > "$W/key"
HEX=$(od -An -tx1 -v "$W/key" | tr -d ' \n')
mkdir "$W/tree"; echo "ultar luks probe" > "$W/tree/probe.txt"
mke2fs -q -t ext4 -d "$W/tree" "$W/plain.img" 48M
fail=0
# 1) twice: with the processor's own AES and SHA instructions (ultar-krypto-ni) and on a processor without them
# (software) – the host's dm-crypt is the judge of both
for wie in "AES-NI max,+smep,+smap" "software max,+smep,+smap,-aes,-sha-ni"; do
  truncate -s 0 "$W/luks.img"; truncate -s 64M "$W/luks.img"
  printf '%s' "$PASS" | cryptsetup luksFormat --batch-mode --type luks2 --cipher aes-xts-plain64 --key-size 512 \
    --sector-size 512 --pbkdf argon2id --pbkdf-memory 1024 --pbkdf-force-iterations 4 \
    --volume-key-file "$W/key" --key-file=- "$W/luks.img"
  printf '%s' "$PASS" | sudo -n cryptsetup open --key-file=- "$W/luks.img" ultar-crypt-t
  sudo -n dd if="$W/plain.img" of=/dev/mapper/ultar-crypt-t bs=1M conv=fsync status=none
  sudo -n cryptsetup close ultar-crypt-t
  python3 tools/kern-test/gptimg.py "$W/disk.img" "ultar-data:linux:$W/luks.img"
  CPU=${wie#* } QARGS="-drive file=$W/disk.img,if=none,id=c,format=raw -device virtio-blk-pci,drive=c" SMP=2 MEM=1024 WAIT=300 \
    timeout 600 python3 tools/kern-test/qtest.py "${IMG:-out/ultar-kern-esp.img}" "/bin/crypttest $HEX" > "$W/log" 2>&1 || true
  grep -aq "CRYPTTEST: ALLES OK" "$W/log" || { echo "FAIL  CRYPTTEST"; grep -a "FEHLER\|ok  \|crypt" "$W/log" | tail -25; fail=1; }
  grep -aqiE "kernel panic|PANIK" "$W/log" && { echo "FAIL  kernel panic"; fail=1; }
  grep -aq "\[crypt\] /data: AES ${wie%% *}," "$W/log" || { echo "FAIL  the kernel did not take the cipher path ${wie%% *}: $(grep -am1 "\[crypt\] /data" "$W/log" || true)"; fail=1; }
  dd if="$W/disk.img" of="$W/luks.img" bs=512 skip=2048 count=$(( $(stat -c %s "$W/luks.img") / 512 )) conv=notrunc status=none
  printf '%s' "$PASS" | sudo -n cryptsetup open --key-file=- "$W/luks.img" ultar-crypt-t
  sudo -n e2fsck -y -E journal_only /dev/mapper/ultar-crypt-t >/dev/null 2>&1 || true   # its journal first, as at every mount (7.35 a)
  sudo -n e2fsck -fn /dev/mapper/ultar-crypt-t >/dev/null 2>&1 || { echo "FAIL  e2fsck in the volume"; sudo -n e2fsck -fn /dev/mapper/ultar-crypt-t 2>&1 | tail -8; fail=1; }
  sudo -n debugfs -R "cat /neu.txt" /dev/mapper/ultar-crypt-t 2>/dev/null | grep -q "verschluesselt" || { echo "FAIL  the kernel's file is not in the volume"; fail=1; }
  sudo -n cryptsetup close ultar-crypt-t
  grep -aq "geschrieben im Ultar-Kern" "$W/disk.img" && { echo "FAIL  plain text on the disk"; fail=1; }
  [ "$fail" = 0 ] || { tail -30 "$W/log"; exit 1; }
  echo "ok    CRYPTTEST: ALLES OK (LUKS2 data partition: locked, wrong key refused, read and write, host reads it back; $(grep -am1 -o "AES [^,]*, SHA-256 [A-Za-z-]*" "$W/log"))"
done

# 2) the start path: ultar-luks (static, as in the image) formats on the host, in the kernel
# `ultar-luks unlock` asks on the console – first a wrong passphrase, then the right one.
source tools/kern-test/gate-bin.sh; gate_bin CRYPTTEST "${CARGO_TARGET_DIR:-target}" -p ultar-luks -p ultar-unlock
TOOL=$BIN/ultar-luks
truncate -s 64M "$W/luks2.img"
echo "$PASS" | "$TOOL" format "$W/luks2.img" "$W/plain.img" --test
python3 tools/kern-test/gptimg.py "$W/disk2.img" "ultar-data:linux:$W/luks2.img"
cp "${IMG:-out/ultar-kern-esp.img}" "$W/esp.img"
# room for ultar-luks and ultar-unlock (about 10 MiB): the 64-MiB test start partition had 8 MiB left
# (13.12., "Disk full" from mcopy); the compositor test client (7.6 MiB) is not needed here
mdel -i "$W/esp.img" ::/bin/ultar-compositor-testclient 2>/dev/null || true
mcopy -i "$W/esp.img" "$TOOL" ::/bin/ultar-luks
QARGS="-drive file=$W/disk2.img,if=none,id=c,format=raw -device virtio-blk-pci,drive=c" SMP=2 MEM=1024 WAIT=15 \
  timeout 300 python3 tools/kern-test/qtest.py "$W/esp.img" "/bin/ultar-luks unlock" "@falsch" "@$PASS" \
  "/bin/cat /sys/kernel/ultar/crypt" "/bin/cat /data/probe.txt" > "$W/log2" 2>&1 || true
grep -aq "Falsches Passwort" "$W/log2" || { echo "FAIL  wrong passphrase not reported"; fail=1; }
grep -aq "Daten entsperrt" "$W/log2" || { echo "FAIL  ultar-luks unlock did not open the data"; fail=1; }
grep -aq "ultar luks probe" "$W/log2" || { echo "FAIL  /data not readable after unlock"; fail=1; }
grep -aq "$PASS" "$W/log2" && { echo "FAIL  the passphrase was echoed"; fail=1; }
grep -aq "/media/ultar-data-crypt" "$W/log2" && { echo "FAIL  the opened data partition is mounted a second time"; fail=1; }
[ "$fail" = 0 ] || { tail -30 "$W/log2"; exit 1; }
echo "ok    ultar-luks unlock: wrong passphrase refused, right one opens /data in the kernel"

# 3) the graphical unlock screen: ultar-unlock (static) draws on the framebuffer, the keys come
# from the PS/2 keyboard (QEMU monitor sendkey): a wrong passphrase, then the right one.
mcopy -o -i "$W/esp.img" "$BIN/ultar-unlock" ::/bin/ultar-unlock
dd if="$W/luks2.img" of="$W/disk2.img" bs=1M seek=1 conv=notrunc status=none
keys() { # text -> monitor sendkey commands
  python3 -c 'import sys
names={"-":"minus"," ":"spc"}
print("\n".join("!sendkey "+names.get(c,c) for c in sys.argv[1]))' "$1"
}
WAITS=$(for i in 1 2 3 4 5 6 7 8; do echo "!info status"; done)
mapfile -t CMDS < <(echo "/bin/ultar-unlock"; keys "falsch"; echo "!sendkey ret"; echo "$WAITS"; keys "$PASS"; \
  echo "!screendump $W/screen.ppm"; echo "!sendkey ret"; echo "$WAITS"; \
  echo "/bin/cat /sys/kernel/ultar/crypt"; echo "!info status"; echo "/bin/cat /data/probe.txt"; \
  echo "!info status"; echo "/bin/cat /data/probe.txt")
QARGS="-drive file=$W/disk2.img,if=none,id=c,format=raw -device virtio-blk-pci,drive=c -monitor unix:$W/mon,server,nowait" \
  MONITOR="$W/mon" SMP=2 MEM=1024 WAIT=8 timeout 300 python3 tools/kern-test/qtest.py "$W/esp.img" "${CMDS[@]}" > "$W/log3" 2>&1 || true
grep -aq "^open" "$W/log3" || { echo "FAIL  the unlock screen did not open the data"; fail=1; }
grep -aq "ultar luks probe" "$W/log3" || { echo "FAIL  /data not readable after the unlock screen"; fail=1; }
python3 - "$W/screen.ppm" <<'EOF' || fail=1
import sys
d = open(sys.argv[1], "rb").read()
px = d[d.index(b"255\n") + 4:]
colours = {px[i:i + 3] for i in range(0, len(px) - 3, 3 * 97)}
if len(colours) < 4:
    print("FAIL  the unlock screen was not drawn"); sys.exit(1)
EOF
[ "$fail" = 0 ] || { tail -30 "$W/log3"; exit 1; }
cp "$W/screen.ppm" "${SCREEN_OUT:-/tmp}/ultar-unlock-screen.ppm" 2>/dev/null || true
echo "ok    ultar-unlock: drawn on the framebuffer, wrong passphrase refused, right one opens /data"

# 4) checksum per block (P3.6, ultar-integritaet): `ultar-luks format --pruefsumme`, the kernel finds the
# head, reads and writes /data through the marks. Then one byte of the sector that holds probe.txt is
# changed on the disk: the next start refuses that block (EIO, kernel line "[integritaet] ... Block N",
# /proc/ultar/integritaet counts it). Throughput with and without checksums (32 MiB written with fsync,
# read cold after a restart) is printed as "TEMPO"; the busybox of the image times it from /proc/uptime.
if [ "${PRUEFSUMME:-1}" = 1 ] && mtype -i "$W/esp.img" ::/bin/busybox >/dev/null 2>&1; then
  mke2fs -q -t ext4 -d "$W/tree" "$W/plain3.img" 96M
  for v in mit ohne; do
    truncate -s 128M "$W/v-$v.img"
    if [ $v = mit ]; then echo "$PASS" | "$TOOL" format "$W/v-$v.img" "$W/plain3.img" --test --pruefsumme
    else echo "$PASS" | "$TOOL" format "$W/v-$v.img" "$W/plain3.img" --test; fi
    python3 tools/kern-test/gptimg.py "$W/d-$v.img" "ultar-data:linux:$W/v-$v.img"
  done
  OFF=$(echo "$PASS" | "$TOOL" check "$W/v-mit.img" | sed -n 's/^ok offset=//p')
  BLK3=$(debugfs -R "bmap /probe.txt 0" "$W/plain3.img" 2>/dev/null | tr -d ' \n')
  BS3=$(dumpe2fs -h "$W/plain3.img" 2>/dev/null | awk -F: '/^Block size/ {gsub(/ /,"",$2); print $2}')
  cat > "$W/tempo.sh" <<'EOF'
# TEMPO-SCHREIBEN / TEMPO-LESEN <start> <end> in seconds since boot (/proc/uptime)
a=$(/bin/busybox cut -d" " -f1 /proc/uptime)
if [ "$1" = schreiben ]; then /bin/busybox dd if=/dev/zero of=/data/tempo bs=1M count=32 conv=fsync 2>/dev/null
else /bin/busybox cat /data/tempo > /dev/null; fi
b=$(/bin/busybox cut -d" " -f1 /proc/uptime)
echo "TEMPO-$1 $a $b"
EOF
  mcopy -o -i "$W/esp.img" "$W/tempo.sh" ::/bin/tempo.sh
  T="/bin/busybox sh /bin/tempo.sh schreiben"
  R="/bin/busybox sh /bin/tempo.sh lesen"
  run4() { # disk, log, commands...
    local d=$1 l=$2; shift 2
    QARGS="-drive file=$d,if=none,id=c,format=raw -device virtio-blk-pci,drive=c" SMP=2 MEM=1024 WAIT=15 \
      timeout 400 python3 tools/kern-test/qtest.py "$W/esp.img" "/bin/ultar-luks unlock" "@$PASS" "$@" > "$l" 2>&1 || true
  }
  for v in mit ohne; do
    run4 "$W/d-$v.img" "$W/log4-$v-a" "/bin/cat /proc/ultar/integritaet" "/bin/cat /data/probe.txt" "$T"
    run4 "$W/d-$v.img" "$W/log4-$v-b" "$R" "/bin/cat /data/probe.txt"
  done
  grep -aq "pruefsumme an" "$W/log4-mit-a" || { echo "FAIL  the kernel did not switch the checksums on"; fail=1; }
  grep -aq "pruefsumme aus" "$W/log4-ohne-a" || { echo "FAIL  a volume without checksums was taken for one with"; fail=1; }
  for v in mit ohne; do grep -aq "ultar luks probe" "$W/log4-$v-b" || { echo "FAIL  /data ($v) not readable after the restart"; fail=1; }; done
  [ "$fail" = 0 ] || for x in mit-a mit-b ohne-a ohne-b; do echo "---- log4-$x"; tail -12 "$W/log4-$x" || true; done
  # throughput is information, not a gate: a missing line is reported, never a stop
  for v in mit ohne; do for x in a b; do
    t=$(grep -ao "TEMPO-[a-z]* [0-9.]* [0-9.]*" "$W/log4-$v-$x" || true)
    if [ -n "$t" ]; then echo "$t" | awk -v v=$v '{printf "TEMPO %s %s %.2f s fuer 32 MiB\n", v, $1, $3-$2}'
    else echo "info  TEMPO $v ($x): no measurement in the log"; fi
  done; done
  # counter-check: one byte of the sector that holds probe.txt (physical sector of logical L: 1 + L/16*17 + L%16)
  L=$(( BLK3 * BS3 / 512 ))
  P=$(( 1048576 + OFF + (1 + L / 16 * 17 + L % 16) * 512 + 9 ))
  python3 - "$W/d-mit.img" "$P" <<'EOF'
import sys
p, at = sys.argv[1], int(sys.argv[2])
with open(p, "r+b") as f:
    f.seek(at); b = f.read(1); f.seek(at); f.write(bytes([b[0] ^ 0x20]))
EOF
  run4 "$W/d-mit.img" "$W/log4-mit-c" "/bin/cat /data/probe.txt" "/bin/cat /proc/ultar/integritaet"
  grep -aq "\[integritaet\] /data: Block $L veraendert" "$W/log4-mit-c" || { echo "FAIL  the changed block $L was not reported"; grep -a "integritaet\|probe" "$W/log4-mit-c" | tail -8; fail=1; }
  grep -aq "ultar luks probe" "$W/log4-mit-c" && { echo "FAIL  the changed block was read"; fail=1; }
  grep -aq "^manipuliert [1-9]" "$W/log4-mit-c" || { echo "FAIL  /proc/ultar/integritaet did not count it"; fail=1; }
  grep -aqiE "kernel panic|PANIK" "$W"/log4-* && { echo "FAIL  kernel panic"; fail=1; }
  [ "$fail" = 0 ] || { tail -30 "$W/log4-mit-c"; exit 1; }
  echo "ok    PRUEFSUMME: head found, /data through the marks, changed block $L refused and counted (QEMU)"
  # damaged marks instead of data (OFFEN-PLAN 7.34): the block put right again, both marks of its entry changed - it is refused
  # like a changed block, the rest of /data reads and writes; then the head changed - /data stays closed, the system runs
  kippen() { # <image> <byte offset>...
    python3 - "$@" <<'PY'
import sys
with open(sys.argv[1], "r+b") as f:
    for at in map(int, sys.argv[2:]):
        f.seek(at); b = f.read(1); f.seek(at); f.write(bytes([b[0] ^ 0x20]))
PY
  }
  M=$(( 1048576 + OFF + (1 + L / 16 * 17 + 16) * 512 + L % 16 * 32 ))
  kippen "$W/d-mit.img" "$P" "$((M + 3))" "$((M + 19))"
  run4 "$W/d-mit.img" "$W/log4-mit-d" "/bin/cat /data/probe.txt" "/bin/busybox dd if=/dev/zero of=/data/neben bs=4096 count=3 conv=fsync" \
    "/bin/busybox wc -c /data/neben" "/bin/cat /proc/ultar/integritaet"
  grep -aq "\[integritaet\] /data: Block $L veraendert" "$W/log4-mit-d" && ! grep -aq "ultar luks probe" "$W/log4-mit-d" \
    && grep -aq "^12288 /data/neben" "$W/log4-mit-d" || { echo "FAIL  damaged marks: block $L not refused, or the rest of /data not usable"; tail -12 "$W/log4-mit-d"; fail=1; }
  kippen "$W/d-mit.img" "$((M + 3))" "$((M + 19))" "$((1048576 + OFF + 17))"
  run4 "$W/d-mit.img" "$W/log4-mit-e" "/bin/cat /sys/kernel/ultar/crypt" "/bin/cat /data/probe.txt"
  grep -aq "Kopf der Pruefsummen ungueltig" "$W/log4-mit-e" && grep -aq "^locked" "$W/log4-mit-e" && ! grep -aq "ultar luks probe" "$W/log4-mit-e" \
    || { echo "FAIL  damaged head: /data was opened, or not said why"; tail -12 "$W/log4-mit-e"; fail=1; }
  # put right again, everything reads: nothing was lost by the refusals
  kippen "$W/d-mit.img" "$((1048576 + OFF + 17))"
  run4 "$W/d-mit.img" "$W/log4-mit-f" "/bin/cat /data/probe.txt"
  grep -aq "ultar luks probe" "$W/log4-mit-f" || { echo "FAIL  /data after the damage was undone"; fail=1; }
  [ "$fail" = 0 ] || exit 1
  echo "ok    PRUEFSUMME: damaged marks refuse only their block, a damaged head keeps /data closed (QEMU)"
elif [ "${PRUEFSUMME:-1}" = 1 ]; then
  echo "SKIP  PRUEFSUMME: no /bin/busybox in the image (scripts/static-busybox.sh) – part 4 did not run"
fi
