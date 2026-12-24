#!/usr/bin/env bash
# Ends what an earlier job of this runner left running in this workspace. A cancelled job can end while a script
# started by it goes on: on 24.12.2026 the comparison of a cancelled run (tools/angriffstest/vergleich.sh) still
# built and formatted out/ultar-kern-esp.img in the workspace in which the next job built the same file; its mmd
# met a directory that was already there, asks then on the terminal, and ends without one with 1 and no word.
#   bash tools/ci/reste-beenden.sh <workspace>
# A process belongs to another job when it carries GITHUB_WORKSPACE of this workspace and another
# RUNNER_TRACKING_ID than this job (the runner sets one per job). Outside a runner (no RUNNER_TRACKING_ID): nothing.
# TERM first (their traps take down bridges and namespaces), KILL after RESTE_FRIST seconds (default 20).
# Exit 1 when something is still there: two jobs in one workspace spoil each other's files.
set -uo pipefail
ws=${1:?usage: reste-beenden.sh <workspace>}
eigen=${RUNNER_TRACKING_ID:-}
[ -n "$eigen" ] || exit 0

fremde() {
  local e id w v
  for e in /proc/[0-9]*/environ; do
    id="" w=""
    while IFS= read -r -d '' v; do
      case "$v" in RUNNER_TRACKING_ID=*) id=${v#*=} ;; GITHUB_WORKSPACE=*) w=${v#*=} ;; esac
    done 2>/dev/null <"$e"
    if [ "$w" = "$ws" ] && [ -n "$id" ] && [ "$id" != "$eigen" ]; then e=${e#/proc/}; echo "${e%/environ}"; fi
  done 2>/dev/null
}

mapfile -t pids < <(fremde)
[ "${#pids[@]}" -gt 0 ] || exit 0
echo "reste: ${#pids[@]} processes of an earlier job still run in this workspace:"
ps -o pid=,etime=,args= -p "$(IFS=,; echo "${pids[*]}")" | cut -c1-160
kill "${pids[@]}" 2>/dev/null
for _ in $(seq "${RESTE_FRIST:-20}"); do
  mapfile -t pids < <(fremde)
  [ "${#pids[@]}" -gt 0 ] || { echo "reste: ended"; exit 0; }
  sleep 1
  kill "${pids[@]}" 2>/dev/null   # what a script started after its child had ended
done
kill -9 "${pids[@]}" 2>/dev/null; sleep 1
mapfile -t pids < <(fremde)
[ "${#pids[@]}" -eq 0 ] || { echo "reste: still running: ${pids[*]}"; exit 1; }
echo "reste: ended (killed)"
