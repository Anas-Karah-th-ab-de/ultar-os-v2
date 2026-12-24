#!/usr/bin/env bash
# Test of tools/ci/reste-beenden.sh: the script of a job that is gone is ended together with its child, and its EXIT trap runs;
# a process that ignores TERM is killed; this job's own processes, another workspace's and those without a job stay.
set -uo pipefail
cd "$(dirname "$0")/../.."
T=$(mktemp -d); alle=(); trap 'kill -9 "${alle[@]}" 2>/dev/null; rm -rf "$T"' EXIT
rot=0
pruefe() { if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; rot=1; fi; }
lebt() { kill -0 "$1" 2>/dev/null; }
tot() { ! kill -0 "$1" 2>/dev/null; }
starte() {   # <tracking id> <workspace> <script>: pid in $!
  if [ -n "$1" ]; then env RUNNER_TRACKING_ID="$1" GITHUB_WORKSPACE="$2" bash -c "$3" >/dev/null 2>&1 &
  else env -u RUNNER_TRACKING_ID -u GITHUB_WORKSPACE bash -c "$3" >/dev/null 2>&1 & fi
  alle+=($!)
}
# as vergleich.sh: a trap that cleans up, a long child in the foreground
starte alt "$T/ws" "trap 'touch $T/aufgeraeumt' EXIT; sleep 300; touch $T/weitergelaufen; sleep 300"; alt=$!
starte alt "$T/ws" "trap '' TERM; while :; do sleep 0.2; done"; stur=$!
starte neu "$T/ws" "sleep 300; :"; eigen=$!
starte alt "$T/anderer" "sleep 300; :"; anderer=$!
starte "" "" "cd $T; sleep 300; :"; ohne=$!
disown -a
sleep 0.5
pruefe "outside a runner nothing is ended" env -u RUNNER_TRACKING_ID bash tools/ci/reste-beenden.sh "$T/ws"
pruefe "the earlier job runs before the test" lebt "$alt"
RESTE_FRIST=3 RUNNER_TRACKING_ID=neu bash tools/ci/reste-beenden.sh "$T/ws" >"$T/log"; rc=$?
pruefe "verdict 0" [ "$rc" = 0 ]
pruefe "the earlier job's script is ended" tot "$alt"
pruefe "its trap ran" [ -e "$T/aufgeraeumt" ]
pruefe "it did not go on to its next command" [ ! -e "$T/weitergelaufen" ]
pruefe "a process that ignores TERM is killed" tot "$stur"
pruefe "this job's own process stays" lebt "$eigen"
pruefe "another workspace's process stays" lebt "$anderer"
pruefe "a process without a job stays" lebt "$ohne"
[ "$rot" = 0 ] && echo "RESTE-BEENDEN: ALLES OK" || { cat "$T/log"; echo "RESTE-BEENDEN: FEHLER"; exit 1; }
