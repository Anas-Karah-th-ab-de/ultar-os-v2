#!/usr/bin/env bash
# What programs of other systems (dpkg, apt, perl, GTK apps, terminals) need from the Ultar kernel
# (docs/archiv/integration/ultar-foreign.md), with fremdtest (kernel/ultar-kern/user/fremdtest.c): execve resets
# caught signal handlers and keeps ignored ones; rmdir of a file is ENOTDIR and unlink of a directory EISDIR
# (dpkg tells files from directories that way); a directory named with a trailing slash lists its entries;
# close_range, sync_file_range, msync, fchdir; pseudo-terminals: /dev/ptmx and /dev/pts/N with the line
# discipline (canonical lines, echo, ICRNL, ONLCR, raw mode), TIOCGPTPEER, only the owner opens the slave.
# The room below 2 GiB (OFFEN-PLAN 3.16, 3.22) in three machines: a small one (252 MiB in one piece, a heap of 64 MiB
# for the Android runtime), one with 6 GiB (1276 MiB, 256 MiB) and one with 2 GiB and KPTI forced, where a program has
# its pages there in its own view (1276 MiB; the heap stays small, for Android asks for 4 GiB of memory).
# IMG=<esp image> (else scripts/build-kern.sh builds one). Verdict line: "FREMD-KERN: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
LOG="${FREMD_KERN_LOG:-$(mktemp)}"
S=$(mktemp -d "${TMPDIR:-/tmp}/fremd-kern.XXXXXX"); trap 'rm -rf "$S"' EXIT
bad=0
# run <log> <image> <MiB> <expected text>…: one start with fremdtest
run() {
  local log=$1 img=$2 mem=$3 t; shift 3
  SMP="${SMP:-2}" MEM=$mem WAIT="${WAIT:-180}" timeout 600 python3 tools/kern-test/qtest.py "$img" "/bin/fremdtest" > "$log" 2>&1 || true
  for t in "FREMDTEST: ALLES OK" "$@"; do
    grep -aq -- "$t" "$log" || { echo "FEHLER $mem MiB: not in the log: $t"; bad=1; }
  done
  if grep -aqiE "kernel panic|PANIK" "$log"; then echo "FEHLER $mem MiB: the kernel stopped"; bad=1; fi
  grep -aE "^FEHLER " "$log" || true
}
run "$LOG" "$IMG" 1024 "2 x 64 MiB" "piece below 2 GiB: 252 MiB of 252 MiB"
grep -aE "^ok " "$LOG" || true
run "$S/large" "$IMG" 6144 "2 x 256 MiB" "piece below 2 GiB: 1276 MiB of 1276 MiB"
cp "$IMG" "$S/kpti.img"; echo an > "$S/an"
mmd -i "$S/kpti.img" ::/ultar 2>/dev/null || true
mcopy -o -i "$S/kpti.img" "$S/an" ::/ultar/kpti
run "$S/kpti" "$S/kpti.img" 2048 "2 x 64 MiB" "piece below 2 GiB: 1276 MiB of 252 MiB room, own view"
grep -haE "^ok +(heap of|largest piece|[0-9]+ mappings)" "$S/large" "$S/kpti" || true
if [ "$bad" = 0 ]; then
  echo "FREMD-KERN: ALLES OK"
else
  tail -30 "$LOG"
  echo "FREMD-KERN: FEHLER"
  exit 1
fi
