#!/usr/bin/env bash
# Waiting per object (docs/archiv/architecture/adr-warten-je-objekt.md): `weckziel` lets 48 and then 200
# threads wait for objects of their own (blocking read, poll, epoll_wait, select on pipes,
# eventfds and Unix sockets) and wakes one at a time; every thread must get its data in time,
# close/shutdown, epoll_ctl and timerfd_settime from another thread must end a wait, a writer
# at a full pipe must go on - and the kernel's own count must show about one wake-up per message
# (a kernel that wakes every waiter for every event shows one per thread). Needs the image from
# `IMG=1 scripts/build-kern.sh`; KVM for honest time limits. Verdict line: "ok    WECKZIEL ...".
set -euo pipefail
cd "$(dirname "$0")/../.."
L="$(mktemp)"; trap 'rm -f "$L"' EXIT
SMP="${SMP:-8}" MEM=1024 WAIT="${WAIT:-120}" timeout 400 python3 tools/kern-test/qtest.py "${IMG:-out/ultar-kern-esp.img}" \
  "/bin/weckziel 48 300" "/bin/weckziel 200 400" "/bin/weckziel netz 48 300" > "$L" 2>&1 || true
if [ "$(grep -ac "WECKZIEL: ALLES OK" "$L")" = 2 ] && grep -aq "WECKZIEL-NETZ: ALLES OK" "$L" && ! grep -aqiE "kernel panic|PANIK" "$L"; then
  echo "ok    WECKZIEL: ALLES OK ($(grep -a "Kern-Weckungen" "$L" | tr -d '\r' | sed 's/.*: //' | paste -sd, -))"
else
  echo "FAIL  WECKZIEL"; grep -a "weckziel\|WECKZIEL\|PANIK" "$L" | tail -20; exit 1
fi
