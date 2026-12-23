#!/usr/bin/env bash
# Long-run load on the Ultar kernel (dauerlast, kernel/ultar-kern/user/dauerlast.c): TCP streams, listeners that close with
# connections nobody accepted, datagrams through the network card, fork/execve, files and shared memory, all at once,
# while MemAvailable, sockets, processes and descriptors are read every minute; nothing may grow.
#   MINUTEN=30 IMG=<esp image> bash tools/kern-test/dauerlast.sh      Verdict line: "DAUERLAST: ALLES OK"
# Not part of ci.sh (its time); before a release and after changes to sockets, processes or memory.
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}" MINUTEN="${MINUTEN:-30}"
LOG="${DAUERLAST_LOG:-out/dauerlast.log}"; mkdir -p "$(dirname "$LOG")"
SMP="${SMP:-4}" MEM="${MEM:-1024}" WAIT=$((MINUTEN * 60 + 240)) timeout $((MINUTEN * 60 + 420)) \
  python3 tools/kern-test/qtest.py "$IMG" "/bin/dauerlast $MINUTEN ${SCHRITT:-60}" > "$LOG" 2>&1 || true
grep -aE "^(DAUERLAST|KERN|ok |FEHLER|\[mem\])" "$LOG" | tr -d '\r'
grep -aq "^DAUERLAST: ALLES OK" "$LOG" && ! grep -aqiE "kernel panic|PANIK" "$LOG" || { echo "FAIL  DAUERLAST (log: $LOG)"; exit 1; }
