#!/usr/bin/env bash
# /data on a disk that was used before. The installer copies the medium's small file system through the checksums per block
# and grows it to the disk (ultar-ext4grow); what nobody writes keeps the bytes of its former life – random ones here –, and
# behind the checksums such a block cannot be read. The kernel must depend on none of them: more files, folders and links than
# the medium's four groups have inodes (32 768) are made, the machine stops hard, starts again and finds them all, no block is
# refused (`manipuliert 0`: people read that line as an attack), and e2fsck has no finding. A new disk reads as zeros in these
# places, so no other gate saw it: an installed device could make no new file on /data after 32 768 (G1, 25.12.2026).
# KERN_ESP=<image>: another kernel (counter-check with an older one). N=41000: entries made in the first start. FRIST=900: the
# seconds each command may take.
# Needs: mke2fs, e2fsck, python3, QEMU, the image from `IMG=1 scripts/build-kern.sh`. Verdict: GEBRAUCHT: ALLES OK.
set -euo pipefail
cd "$(dirname "$0")/../.."
W="$(mktemp -d)"; trap 'rm -rf "$W"' EXIT
trap 'echo "FAIL  gebraucht.sh line $LINENO: $BASH_COMMAND (rc $?)"' ERR
PASS="kern-test-passwort"; N=${N:-41000}
source tools/kern-test/gate-bin.sh; gate_bin GEBRAUCHT "${CARGO_TARGET_DIR:-target}" -p ultar-luks
# HOST_BIN=<folder> (vorbau.sh programme): programs for this computer, already built
[ -n "${HOST_BIN:-}" ] || { cargo build --locked --release -q -p ultar-luks --example laufwerk; HOST_BIN=${CARGO_TARGET_DIR:-target}/release/examples; }
# as on the medium (tools/vm/make-vmware.sh, the installer's engine/write.rs and engine/grow.rs)
mke2fs -q -t ext4 -b 4096 -N 32768 "$W/plain.img" 512M
head -c 900M /dev/urandom > "$W/luks.img"
echo "$PASS" | "$BIN/ultar-luks" format "$W/luks.img" "$W/plain.img" --test --pruefsumme
BYTES=$(echo "$PASS" | "$HOST_BIN/laufwerk" wachsen "$W/luks.img")
[ "$BYTES" -gt 800000000 ] || { echo "FAIL  GEBRAUCHT: not grown ($BYTES bytes)"; exit 1; }
python3 tools/kern-test/gptimg.py "$W/disk.img" "ultar-data:linux:$W/luks.img"; rm "$W/luks.img" "$W/plain.img"
cp "${KERN_ESP:-out/ultar-kern-esp.img}" "$W/esp.img"
mdel -i "$W/esp.img" ::/bin/ultar-compositor-testclient 2>/dev/null || true
gcc -O2 -static -o "$W/growtest" kernel/ultar-kern/user/growtest.c   # an older image has it without `viele`
mcopy -o -i "$W/esp.img" "$BIN/ultar-luks" "$W/growtest" ::/bin/
fail=0
# lauf <verdicts of growtest> <command>…: a start; /data unlocked, the commands, what the checksums say. A cut of the power is
# not the matter here (stromausfall.sh): the host keeps what it was given (cache=unsafe)
lauf() {
  local log=$W/log soll=$1; shift
  QARGS="-drive file=$W/disk.img,if=none,id=c,format=raw,cache=unsafe -device nvme,drive=c,serial=gebraucht" SMP=2 MEM=1536 WAIT=10 \
    timeout 2400 python3 tools/kern-test/qtest.py "$W/esp.img" "/bin/ultar-luks unlock" "@$PASS" "%${FRIST:-900}" "$@" \
    "/bin/cat /proc/ultar/integritaet" > "$log" 2>&1 || true
  tr -d '\r' < "$log" | grep -aE "^(ok  |FEHLER)|^manipuliert|^\[integritaet\]|^\[ext4\]" | cut -c1-160 | head -12 | sed 's/^/      /'
  grep -aqiE "kernel panic|PANIK" "$log" && { echo "FAIL  GEBRAUCHT: kernel panic"; fail=1; }
  if [ "$(grep -ac "^GROWTEST: ALLES OK" "$log")" != "$soll" ] || ! grep -aq "^manipuliert 0" "$log"; then
    echo "FAIL  GEBRAUCHT: $*"; tr -d '\r' < "$log" | grep -avE '^\s*$' | tail -15; fail=1
  fi
}
# most of them in a folder that is not finished: `close` does not wait there (ofile/late.rs); the last thousand as usual
lauf 2 "/bin/growtest /data/vorrat.new viele $N" "/bin/growtest /data/danach viele 1000"
lauf 3 "/bin/growtest /data/vorrat.new lesen $N" "/bin/growtest /data/danach lesen 1000" "/bin/growtest /data/neustart viele 1000"
dd if="$W/disk.img" of="$W/luks.img" bs=1M skip=1 count=900 status=none; rm "$W/disk.img"
echo "$PASS" | "$BIN/ultar-luks" decrypt "$W/luks.img" "$W/plain.img" "$BYTES" --weiter > "$W/reste"
grep -q "^unlesbar" "$W/reste" || { echo "FAIL  GEBRAUCHT: every block can be read – this was no used disk"; fail=1; }
e2fsck -y -E journal_only "$W/plain.img" >/dev/null 2>&1 || true   # its journal first, as at every mount (7.35 a)
e2fsck -fn "$W/plain.img" > "$W/fsck" 2>&1 || { echo "FAIL  GEBRAUCHT: e2fsck"; tail -12 "$W/fsck"; fail=1; }
[ "$fail" = 0 ] || exit 1
echo "GEBRAUCHT: ALLES OK ($((N + 2000)) files, folders and links on a disk that was used before, no block refused)"
