#!/usr/bin/env bash
# Allocation failure injection (OFFEN-PLAN P4.5, kernel/ultar-kern/src/zuteilfehler.rs): the kernel console
# command `zuteilfehler <n> <seed> <program>` makes about one in n refusable memory requests of the program's
# system calls (and its children's) fail, as if the kernel reserve were reached. Two boots:
#   1. /bin/zuteiltest (mmap, fork, posix_spawn, execve, pipe, Unix/UDP/TCP sockets, files, memfd, threads,
#      epoll, /proc, getdents, readv) twice without injection (warm-up and baseline), then with one refusal in
#      9, 4 and 2 requests (fixed seeds), /bin/sysfuzz under one refusal in 200 (a fork copies every page at once: some 400 refusable requests), and once more without:
#      every failure must be ENOMEM (EAGAIN/ENOBUFS), every success must hold the right data, the kernel must
#      not stop, no bad free, and the free pages after the last run may lie at most TOLERANZ pages (default
#      32, while hundreds of requests were refused) below the baseline – no leak;
#   2. the file steps on an ext4 data disk whose directory /voll has 150 entries (more than one block, so
#      reading it can be refused): files written, directories made, renamed and removed under one refusal in 6;
#      on the host afterwards e2fsck is clean, all 150 entries are there and nothing of the test is left.
# Prints "ZUTEILFEHLER: ALLES OK". Needs the image from `IMG=1 scripts/build-kern.sh`; part 2 needs mke2fs,
# debugfs and e2fsck (skipped without them). About 20 s under TCG; each boot is ended after 160 and 120 s. LOG=<file>: keep the console log of boot 1 (boot 2: <file>.ext4);
# ZUTEIL_DISK=<file>: keep the ext4 file system of part 2; ZUTEIL_EXT4="<n> <seed>" (default "6 21") for part 2.
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
TOL="${TOLERANZ:-32}"
L1="${LOG:-$(mktemp)}"; L2="${LOG:+$LOG.ext4}"; L2="${L2:-$(mktemp)}"
D="$(mktemp)"; DISK="$(mktemp)"; trap 'rm -f "$D" "$DISK"' EXIT
fail=0
SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 160 python3 tools/kern-test/qtest.py "$IMG" \
  "zuteilfehler 0 1 /bin/zuteiltest 3" \
  "zuteilfehler 0 1 /bin/zuteiltest 3" \
  "zuteilfehler 9 11 /bin/zuteiltest 8" \
  "zuteilfehler 4 7 /bin/zuteiltest 8" \
  "zuteilfehler 2 8 /bin/zuteiltest 8" \
  "zuteilfehler 200 9 /bin/sysfuzz 4242 20 300" \
  "zuteilfehler 0 1 /bin/zuteiltest 3" > "$L1" 2>&1 || true
mapfile -t reports < <(grep -a "^\[zuteilfehler\]" "$L1")
verdicts=$(grep -ac "^ZUTEILTEST: ALLES OK" "$L1" || true)
if [ "${#reports[@]}" != 7 ] || [ "$verdicts" != 6 ] || ! grep -aq "^SYSFUZZ: ALLES OK" "$L1"; then
  echo "FAIL  ZUTEILFEHLER: ${#reports[@]} of 7 runs reported, $verdicts of 6 ZUTEILTEST verdicts ALLES OK"
  grep -aE "^(FEHLER|ZUTEILTEST|SYSFUZZ|\[zuteilfehler\])" "$L1" | tail -30; fail=1
fi
# an exception in the kernel stops only the core it hit; the others go on (the run then just stops reporting)
STOP_RE="kernel panic|PANIK|heap object freed twice|AUSNAHME im Kern|KERNEL EXCEPTION"
# a user fault with the instruction pointer outside the user half: the kernel returned to an address that is
# not canonical – QEMU's TCG lets that fault in user mode, a real processor (and KVM, as on the CI runner)
# raises #GP at the kernel's iretq and stops the core (CI run 47696793166, rt_sigreturn of sysfuzz 4242012728)
NONCANON_RE='^\[proc\] .*\(pid [0-9]+\): [^,]* 0x([89a-f][0-9a-f]{11}|[0-9a-f]{13,16}), '
if grep -aqE "$NONCANON_RE" "$L1"; then
  echo "FAIL  return to user mode at an address that is not canonical"; grep -aE "$NONCANON_RE" "$L1" | head -5; fail=1
fi
if grep -aqiE "$STOP_RE" "$L1"; then echo "FAIL  kernel stop"; grep -aiE -A5 "$STOP_RE" "$L1" | head -20; fail=1; fi
if [ "$fail" = 0 ]; then
  for r in "${reports[@]}"; do echo "info  ${r#\[zuteilfehler\] }"; done
  refused=0; for i in 2 3 4 5; do refused=$((refused + $(echo "${reports[$i]}" | sed -E 's/.*: ([0-9]+) von .*/\1/'))); done
  after() { echo "$1" | sed -E 's/.* nachher ([0-9]+) Seiten.*/\1/'; }
  base=$(after "${reports[1]}"); last=$(after "${reports[6]}")
  bad=$(printf '%s\n' "${reports[@]}" | grep -c "Fehlfreigaben [1-9]" || true)
  if [ "$bad" != 0 ]; then echo "FAIL  bad frees reported"; fail=1; fi
  if [ "$refused" -lt 100 ]; then echo "FAIL  only $refused requests refused (injection not effective)"; fail=1; fi
  if [ $((base - last)) -gt "$TOL" ]; then
    echo "FAIL  leak: $((base - last)) pages fewer free after the injected runs (baseline $base, after $last, tolerance $TOL)"; fail=1
  else
    echo "ok    $refused requests refused in 4 runs; free pages baseline $base, after $last (difference $((base - last)), tolerance $TOL); no bad free; every failure ENOMEM, data right"
  fi
fi
# part 2: directories of an ext4 disk changed while their reading is refused
if command -v mke2fs >/dev/null && command -v debugfs >/dev/null && command -v e2fsck >/dev/null; then
  SRC="$(mktemp -d)"; mkdir "$SRC/voll"
  for i in $(seq 1 150); do echo "$i" > "$SRC/voll/vorhandener-eintrag-mit-langem-namen-$i"; done
  mke2fs -q -t ext4 -b 4096 -O ^dir_index -d "$SRC" "$D" 64M; rm -rf "$SRC"
  python3 tools/kern-test/gptimg.py "$DISK" "ultar-data:linux:$D" >/dev/null
  QARGS="-drive file=$DISK,if=none,id=c,format=raw -device virtio-blk-pci,drive=c" SMP="${SMP:-2}" WAIT="${WAIT:-120}" \
    timeout 120 python3 tools/kern-test/qtest.py "$IMG" "zuteilfehler ${ZUTEIL_EXT4:-6 21} /bin/zuteiltest 60 still datei /data/voll" \
    "zuteilfehler 0 1 /bin/zuteiltest 1 still datei /data/voll" "/bin/busybox sync" > "$L2" 2>&1 || true
  dd if="$DISK" of="$D" bs=512 skip=2048 count=$(( $(stat -c %s "$D") / 512 )) conv=notrunc status=none
  e2fsck -y -E journal_only "$D" >/dev/null 2>&1 || true   # its journal first, as at every mount (7.35 a)
  [ -z "${ZUTEIL_DISK:-}" ] || cp "$D" "$ZUTEIL_DISK"   # keep the file system for a look with debugfs
  ok2=1
  [ "$(grep -ac '^ZUTEILTEST: ALLES OK' "$L2" || true)" = 2 ] || { echo "FAIL  ZUTEILTEST on ext4"; grep -aE "^(FEHLER|ZUTEILTEST|\[zuteilfehler\])" "$L2" | tail -20; tail -n 6 "$L2" | cut -c1-200; ok2=0; }
  grep -aqiE "$STOP_RE" "$L2" && { echo "FAIL  kernel stop (ext4)"; ok2=0; }
  e2fsck -fn "$D" >/dev/null 2>&1 || { echo "FAIL  e2fsck after the injected directory changes"; e2fsck -fn "$D" 2>&1 | tail -12; ok2=0; }
  names=$(debugfs -R "ls -l /voll" "$D" 2>/dev/null)
  have=$(echo "$names" | grep -c "vorhandener-eintrag-mit-langem-namen-" || true)
  left=$(echo "$names" | grep -c "zuteiltest-" || true)
  [ "$have" = 150 ] || { echo "FAIL  /voll holds $have of its 150 entries"; ok2=0; }
  [ "$left" = 0 ] || { echo "FAIL  $left entries of the test left in /voll"; ok2=0; }
  refused2=$(grep -a "^\[zuteilfehler\]" "$L2" | head -1 | sed -E 's/.*: ([0-9]+) von .*/\1/' || true)
  if [ "$ok2" = 1 ]; then
    echo "ok    ext4: ${refused2:-0} requests refused while files and directories of /voll changed; e2fsck clean, 150 of 150 entries, nothing left"
  else
    fail=1
  fi
else
  echo "skip  ext4 part (e2fsprogs missing)"
fi
[ "$fail" = 0 ] || exit 1
echo "ZUTEILFEHLER: ALLES OK"
