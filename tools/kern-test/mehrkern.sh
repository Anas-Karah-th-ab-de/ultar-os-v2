#!/usr/bin/env bash
# Threads of one program on several cores (OFFEN-PLAN 3.8): `mehrkern` computes with 4 threads on
# 4 processors and must gain more than x2.5 over one thread; threads map, protect and unmap memory
# side by side; a page one thread took away must be gone for a thread on another core when the
# call returns; execve and exit work while sibling threads run. Then `schlaftest` (3.2): a group
# is held, the kernel tells that data arrived for it, it goes on, it is ended while held. Needs the image from
# `IMG=1 scripts/build-kern.sh` and KVM (without it the processors share one host thread's speed).
set -euo pipefail
cd "$(dirname "$0")/../.."
L="$(mktemp)"; trap 'rm -f "$L"' EXIT
SMP=4 MEM=1024 WAIT="${WAIT:-300}" timeout 600 python3 tools/kern-test/qtest.py out/ultar-kern-esp.img "/bin/mehrkern 4" "/bin/fadentest 50" "/bin/schlaftest" "cat /proc/ultar/gruppen" > "$L" 2>&1 || true
fail=0
grep -aq "MEHRKERN: ALLES OK" "$L" || { echo "FAIL  MEHRKERN"; grep -a "MEHRKERN\|\[proc\]\|\[smp\]" "$L" | tail -12; fail=1; }
grep -aq "faeden: .* kB verloren" "$L" || { echo "FAIL  fadentest after mehrkern"; fail=1; }
grep -aq "SCHLAFTEST: ALLES OK" "$L" || { echo "FAIL  SCHLAFTEST (light sleep of a group)"; grep -a "SCHLAFTEST" "$L" | tail -8; fail=1; }
grep -aqiE "kernel panic|PANIK" "$L" && { echo "FAIL  kernel panic"; fail=1; }
[ "$fail" = 0 ] || { tail -25 "$L"; exit 1; }
echo "ok    $(grep -a "MEHRKERN: 1 Faden" "$L" | tr -d '\r' | head -1); stale translations, execve and exit beside running threads; SCHLAFTEST: a group held, told about data, resumed, ended"
