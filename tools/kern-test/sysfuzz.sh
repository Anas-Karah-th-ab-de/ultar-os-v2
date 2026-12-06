#!/usr/bin/env bash
# Fuzzing of the whole system call entry (OFFEN-PLAN P4.7, kernel/ultar-kern/user/sysfuzz.c): random numbers –
# assigned, unassigned, negative, arbitrary 64-bit – with random and edge-case arguments (0, -1, huge lengths,
# unaligned, read-only, unmapped, the end of the user half, kernel addresses) as nobody without rights in a
# pid namespace of its own, once unfiltered and once under the system call filter profile "app"; clone,
# fork and vfork with random flags through a trampoline. One boot, three runs:
#   1. a fixed seed (SYSFUZZ_FIX, default 4711) – the same calls every time (regression),
#   2. a new seed per run (SYSFUZZ_SEED, default: the time) – new calls every time; the seed is printed,
#   3. the new seed under the filter.
# The kernel must not stop or hang, no batch may survive SIGKILL, and the parent checks afterwards that the
# kernel still answers (file, mmap, fork). Before the batches (unfiltered runs) sysfuzz tries the edge cases
# once that a random call meets only by chance: a return to an address that is not canonical (signal handler,
# rt_sigreturn, program entry) and CLONE_SETTLS outside the user half; and no user fault may show an
# instruction pointer outside the user half (TCG lets such a return through, a real processor stops). A failure names the seed; `sysfuzz <seed> <batches> <calls>
# frei laut` in the kernel console repeats it and prints every call before it is made.
# SYSFUZZ_RUNS=<batches> (default 500) x SYSFUZZ_CALLS=<calls> (default 500): about half a minute per run under TCG; the boot is ended after 290 s at the latest.
# Prints "SYSFUZZ: ALLES OK". LOG=<file> keeps the console log.
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
FIX="${SYSFUZZ_FIX:-4711}"
SEED="${SYSFUZZ_SEED:-$(date +%s)}"
RUNS="${SYSFUZZ_RUNS:-500}"; CALLS="${SYSFUZZ_CALLS:-500}"
L="${LOG:-$(mktemp)}"
echo "info  seeds $FIX (fixed) and $SEED (this run): SYSFUZZ_SEED=$SEED repeats this run"
SMP="${SMP:-2}" WAIT="${WAIT:-240}" timeout 290 python3 tools/kern-test/qtest.py "$IMG" \
  "/bin/sysfuzz $FIX $RUNS $CALLS" "/bin/sysfuzz $SEED $RUNS $CALLS" "/bin/sysfuzz $SEED $RUNS $CALLS filter" > "$L" 2>&1 || true
fail=0
n=$(grep -ac "^SYSFUZZ: ALLES OK" "$L" || true)
[ "$n" = 2 ] || { echo "FAIL  SYSFUZZ unfiltered: $n of 2 runs ALLES OK"; fail=1; }
grep -aq "^SYSFUZZ-FILTER: ALLES OK" "$L" || { echo "FAIL  SYSFUZZ under the filter"; fail=1; }
# a user fault with the instruction pointer outside the user half: the kernel returned to an address that is
# not canonical – QEMU's TCG lets that fault in user mode, a real processor (and KVM, as on the CI runner)
# raises #GP at the kernel's iretq and stops the core (CI run 47696793166, rt_sigreturn of sysfuzz 4242012728)
NONCANON_RE='^\[proc\] .*\(pid [0-9]+\): [^,]* 0x([89a-f][0-9a-f]{11}|[0-9a-f]{13,16}), '
if grep -aqE "$NONCANON_RE" "$L"; then
  echo "FAIL  return to user mode at an address that is not canonical"; grep -aE "$NONCANON_RE" "$L" | head -5; fail=1
fi
# an exception in the kernel stops only the core it hit; the others go on
STOP_RE="kernel panic|PANIK|heap object freed twice|kernel stack overflow|AUSNAHME im Kern|KERNEL EXCEPTION"
if grep -aqiE "$STOP_RE" "$L"; then
  echo "FAIL  kernel stop"; grep -aiE -B3 -A8 "$STOP_RE" "$L" | head -40; fail=1
fi
if [ "$fail" != 0 ]; then
  grep -aE "^(FEHLER|ok     |info   Saat|SYSFUZZ)" "$L" | tail -20; tail -15 "$L"; exit 1
fi
grep -aE "^ok     ([0-9]+ Durchgänge|Grenzfälle)" "$L" | sed 's/^ok     /ok    /'
echo "SYSFUZZ: ALLES OK"
