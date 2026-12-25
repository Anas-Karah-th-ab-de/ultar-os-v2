#!/usr/bin/env bash
# The tests that neither the workspace's run (job `test`) nor a gate of tools/kern-test/ci.sh holds: crates with a lock file of
# their own, and crates of the workspace whose tests need other features (docs/archiv/integration/ci.md "Kein Test ohne Lauf";
# OFFEN-PLAN 7.28). Until 25.12.2026 no job ran them; tools/ci/testdeckung.py is red when a test is in no list again.
# Those with a lock file of their own go through Clippy first, which the workspace's run cannot do either (7.36).
#   eigene-kisten.sh [NAME…]     all of them, or those named
# Every call of cargo goes through testlauf.sh (its programs side by side, a red one once more alone); protocols in
# out/eigene-kisten/<name>/. Verdict line: "EIGENE-KISTEN: ALLES OK (<n>)".
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
# name, then the arguments of cargo test (betroffen.py reads the folder or the package for the choice of the job)
liste() {
  sed 's/ *#.*//' <<'L'
server          --manifest-path server/ultraos-server/Cargo.toml     # accounts, store, signalling, updates
cloud-e2e       --manifest-path server/cloud-e2e/Cargo.toml          # the same server with the device's client
browser-engine  --manifest-path external/wpe-host/Cargo.toml         # the host of WebKit, without WebKit
paketbau        --manifest-path tools/ultar-paketbau/Cargo.toml      # recipes of the runtime packages
model-service   -p ultar-llm --no-default-features                   # without llama.cpp: the stand-in engine
model-packs     -p ultar-modelpack --features net                    # packs from a server that breaks off
L
}
rot=() n=0
while read -r name args; do
  [ $# = 0 ] || case " $* " in *" $name "*) ;; *) continue ;; esac
  n=$((n + 1)); ziel=${CARGO_TARGET_DIR:-$PWD/target}
  echo "== $name"
  case "$args" in --manifest-path*)
    ziel=$ziel/eigene     # shared by the crates outside, away from the workspace's
    # shellcheck disable=SC2086 # a list of words
    CARGO_TARGET_DIR=$ziel cargo clippy -q --locked --all-targets $args -- -D warnings < /dev/null && echo "ok    Clippy" || rot+=("$name: Clippy") ;;
  esac
  # shellcheck disable=SC2086 # a list of words
  CARGO_TARGET_DIR=$ziel TESTLAUF_ORT=$PWD/out/eigene-kisten/$name bash tools/ci/testlauf.sh --locked $args < /dev/null || rot+=("$name")
done < <(liste)
[ "$n" -gt 0 ] || { echo "EIGENE-KISTEN: FEHLER (no such name: $*)"; exit 1; }
[ ${#rot[@]} = 0 ] || { echo "EIGENE-KISTEN: FEHLER (${rot[*]})"; exit 1; }
echo "EIGENE-KISTEN: ALLES OK ($n)"
