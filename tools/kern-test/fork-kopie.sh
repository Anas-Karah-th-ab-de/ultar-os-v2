#!/usr/bin/env bash
# fork shares its pages and copies them at the first write (OFFEN-PLAN 3.16, kernel/ultar-kern/src/paging/cow.rs):
# `forktest` on several processors – both directions, nested, beside writing threads, through system calls and
# signals, mprotect/munmap/mremap/madvise/brk, files, futexes, 300 children at once, a full memory group –, the
# same with KPTI forced, and the time of a fork of 500 MiB; `abbildtest`: files a process writes through a shared
# mapping before it ends (filemap.rs). Needs the image from `IMG=1 scripts/build-kern.sh`.
# LOGS=<dir> keeps the logs. Verdict: FORK-KOPIE: ALLES OK
set -uo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
S=$(mktemp -d "${TMPDIR:-/tmp}/fork-kopie.XXXXXX"); trap 'rm -rf "$S"' EXIT
L="${LOGS:-$S}"; mkdir -p "$L"
fail=0
# (the status first: a `$(…)` in the text would set `$?` anew)
check() { if [ "$1" = 0 ]; then echo "ok    fork-kopie: $2"; else echo "FAIL  fork-kopie: $2"; fail=1; fi; }
cp "$IMG" "$S/ohne.img"; cp "$IMG" "$S/kpti.img"
echo an > "$S/an"; mmd -i "$S/kpti.img" ::/ultar 2>/dev/null; mcopy -o -i "$S/kpti.img" "$S/an" ::/ultar/kpti
for art in ohne kpti; do
  SMP="${SMP:-4}" MEM=1536 WAIT=400 timeout 600 python3 tools/kern-test/qtest.py "$S/$art.img" "cat /proc/ultar/kpti" "/bin/forktest" "/bin/abbildtest" "/bin/forktest messen 500" > "$L/fork-$art.log" 2>&1
  tr -d '\r' < "$L/fork-$art.log" > "$S/log"
  grep -a "^FEHLER\|^FAIL\|PANIK\|panicked" "$S/log" | head -20
  grep -aq "^FORKTEST: ALLES OK" "$S/log"; check $? "KPTI $art: forktest ($(grep -ac '^ok ' "$S/log") checks)"
  grep -aq "^ABBILDTEST: ALLES OK" "$S/log"; check $? "KPTI $art: abbildtest"
  ! grep -aqiE "kernel panic|PANIK|AUSNAHME im Kern" "$S/log"; check $? "KPTI $art: the kernel runs on"
  grep -aq "^FORKTEST-MESSUNG: 500 MiB: fork [0-9]* us" "$S/log"; check $? "KPTI $art: $(grep -a '^FORKTEST-MESSUNG' "$S/log" | head -1)"
done
grep -aq "^kpti an" "$S/log"; check $? "the second run really had KPTI on"
# a copy of 500 MiB took 100 ms and more; sharing them takes a few
us=$(sed -n 's/^FORKTEST-MESSUNG: 500 MiB: fork \([0-9]*\) us.*/\1/p' "$S/log" | head -1)
[ -n "$us" ] && [ "$us" -lt 40000 ]; check $? "the fork of 500 MiB shares them (${us:-?} us, at most 40000)"
[ "$fail" = 0 ] && { echo "FORK-KOPIE: ALLES OK"; exit 0; }
echo "FORK-KOPIE: FEHLER"; exit 1
