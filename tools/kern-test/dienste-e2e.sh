#!/usr/bin/env bash
# The system services behind the desktop shell on the Ultar kernel: ultar-init (not PID 1) starts the
# shipped logd, bus, authd, accountd, sessiond, powerd, notifyd, calendard and audiod definitions, each as its own
# user; dienstetest plays the shell, the lock screen and two apps: logd confirming a record on the helper's
# socket as stored, synced and chained (SECURITY-AUDIT S-06), a sign-in through the credential store,
# notification buttons back to their sender only, calendar events of the person in front, "no device"
# for sound and sleep where QEMU has none, a killed service restarted by init, signing out behind the
# lock screen and power off through init.power; the helper's routines page (agent.flows*) and the folder
# watch telling a new file by the folder's id (OFFEN-PLAN 5.10); the test mode for one's own applications
# against the practice target, its tool without right and network (OFFEN-PLAN 5.16); the cell the Code-Werkstatt runs tests
# in, which may only compute (OFFEN-PLAN 11.21); the task service woken with the load of every processor (OFFEN-PLAN 11.22).
# Services that nobody needs go to rest by themselves and come back with the next call (OFFEN-PLAN 3.6; 10 s instead of a minute).
# On the Ultar kernel /proc/ultar/rechte shows no root process but dienstetest and ultar-init, and every service with the user,
# kernel rights and system call filter of its shipped file (SECURITY-AUDIT S-09, plan 5.6). Verdict line: "DIENSTE: ALLES OK".
# IMG=<esp image> to use a built kernel image (else scripts/build-kern.sh builds one);
# DIENSTE_BIN=<dir> with static builds of the programs and examples/dienstetest (else they are built here).
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/kern-test/dienste-bild.sh
services_build
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
services_image "$WORK/esp.img"
LOG="${LOG:-$WORK/dienste-e2e.log}"
SMP="${SMP:-2}" MEM="${MEM:-1024}" WAIT="${WAIT:-300}" timeout 900 python3 tools/kern-test/qtest.py "$WORK/esp.img" \
  "/bin/dienstetest --bin /bin --work /tmp/dienste --group-root /sys/fs/cgroup" > "$LOG" 2>&1 || true
# every service ends with code 0 (power off through init.power ends them in order)
clean=1
for s in logd bus authd accountd sessiond powerd notifyd calendard audiod mediad netd btd volumed agentd folderwatch apptestd taskd; do
  grep -aqE "exit $s pid=[0-9]+ code=0 " "$LOG" || clean=0
done
# a refused system call of a filtered service (PRE-PRODUCTION-READY P1.3) fails the run; the test cell of the Code-Werkstatt is
# refused on purpose (dienstetest asks it what is left to it)
refused=$(grep -a "\[filter\].*verweigert" "$LOG" | grep -av "/ultar-codewerk-zelle: " | head -5 || true)
if [ -n "$refused" ]; then echo "$refused"; echo "Systemaufruf verweigert (Filter)"; fi
if grep -aq "DIENSTE: ALLES OK" "$LOG" && [ "$clean" = 1 ] && ! grep -aqiE "kernel panic|PANIK" "$LOG" && [ -z "$refused" ]; then
  echo "ok    DIENSTE: ALLES OK (system services behind the shell, every service ended with code 0)"
  if [ "${VERBOSE:-0}" = 1 ]; then grep -aE "^DIENSTE" "$LOG"; fi
else
  echo "FAIL  DIENSTE"; grep -aE "DIENSTE|ultar-init|refused|exit " "$LOG" | tail -40
  # (a message of several lines: its rest)
  grep -aA40 "[A-Z]: FEHLER" "$LOG" | tail -n +2; exit 1
fi
