#!/usr/bin/env bash
# Threads of one program on several cores (OFFEN-PLAN 3.8): `mehrkern` computes with N threads on N processors (N = host
# processors, 2 to 4). A token goes round among them, which only threads that run at the same time do quickly, and they must
# gain more than x(1 + (N-1)/2) over one thread; threads map, protect and unmap memory side by side; a page one thread took
# away must be gone for a thread on another core when the call returns; execve and exit work while sibling threads run. Then
# `schlaftest` (3.2): a group is held, the kernel tells that data arrived for it, it goes on, it is ended while held;
# `schlaftest wecker` (two minutes): the end of a wait of a minute or more is told, too, that of a short one is not. Needs the
# image from `IMG=1 scripts/build-kern.sh` and KVM (without it the processors share one host thread's speed).
set -euo pipefail
cd "$(dirname "$0")/../.."
L="$(mktemp)"; trap 'rm -f "$L"' EXIT
# as many threads as the host has processors, at most 4, at least 2: on a hosted runner with 2 processors (from
# 12.12.2026) 4 virtual cores share 2 real ones and the gain stops at x1.9 – that measures the host, not the kernel
N=$(nproc); N=$(( N > 4 ? 4 : N < 2 ? 2 : N ))
SMP=$N MEM=1024 WIRT=1 WAIT="${WAIT:-300}" timeout 600 python3 tools/kern-test/qtest.py "${IMG:-out/ultar-kern-esp.img}" "/bin/mehrkern $N" "/bin/fadentest 50" "/bin/schlaftest" "/bin/schlaftest wecker" "cat /proc/ultar/gruppen" > "$L" 2>&1 || true
fail=0
# A host with too much other work gives the machine under test less than its N processors, and the gain measures that (x1.77
# beside 86 programs that wanted one, 25.12.2026). `mehrkern` tells when the gain alone is missing: the threads did run at the
# same time and had a processor of the kernel for 70 % of the time or more. Then as much of the gain is due as the host let
# QEMU have of the time it wanted a processor (wirt.py)
wirt=$(sed -n 's/.*WIRT: QEMU wartete \([0-9]*\) %.*/\1/p' "$L" | tail -1)
gewinn=$(sed -n 's/.*MEHRKERN: 1 Faden .* Gewinn x\([0-9.]*\) .*/\1/p' "$L" | tail -1)
due=$(awk -v n="$N" -v w="${wirt:-0}" 'BEGIN { printf "%.2f", (1 + (n - 1) / 2) * (1 - w / 100) }')
if grep -aq "MEHRKERN: nur der Gewinn fehlt" "$L" && awk -v g="${gewinn:-0}" -v d="$due" 'BEGIN { exit !(g > d) }'; then
  echo "      the threads ran at the same time; the host kept QEMU waiting for a processor $wirt % of the time: x$gewinn, due x$due"
elif ! grep -aq "MEHRKERN: ALLES OK" "$L"; then
  echo "FAIL  MEHRKERN"; grep -a "MEHRKERN\|\[proc\]\|\[smp\]\|WIRT:" "$L" | tail -14; fail=1
fi
grep -aq "faeden: .* kB verloren" "$L" || { echo "FAIL  fadentest after mehrkern"; fail=1; }
grep -aq "SCHLAFTEST: ALLES OK" "$L" || { echo "FAIL  SCHLAFTEST (light sleep of a group)"; grep -a "SCHLAFTEST" "$L" | tail -8; fail=1; }
grep -aq "SCHLAFTEST-WECKER: ALLES OK" "$L" || { echo "FAIL  SCHLAFTEST-WECKER (an alarm of a held group)"; grep -a "WECKER\|SCHLAFTEST" "$L" | tail -8; fail=1; }
grep -aqiE "kernel panic|PANIK" "$L" && { echo "FAIL  kernel panic"; fail=1; }
[ "$fail" = 0 ] || { tail -25 "$L"; exit 1; }
echo "ok    $(grep -a "MEHRKERN: 1 Faden" "$L" | tr -d '\r' | head -1); stale translations, execve and exit beside running threads; SCHLAFTEST: a group held, told about data and alarms, resumed, ended"
