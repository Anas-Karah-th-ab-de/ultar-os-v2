#!/usr/bin/env bash
# Once a day in the job `own-crates` (docs/archiv/integration/ci.md): what runs minutes long against the real account server –
# rolling it out, its backup and its watch (server/ultraos-server/deploy/test-betrieb.sh), and the device mesh while
# devices crash, cables are pulled and the relay dies (tools/verbund-chaos/chaos.sh, OFFEN-PLAN 11.16).
# The devices of the mesh live in network spaces of their own: without root where the computer lets a user make such
# spaces, else through `sudo -n`. Nothing of the computer's own network is touched.
# Protocols: out/eigene-kisten/{betrieb,verbund-chaos}.log. Verdict line: "NACHTS-SERVER: ALLES OK".
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
ziel=${CARGO_TARGET_DIR:-$PWD/target} ort=out/eigene-kisten rot=()
mkdir -p "$ort"
CARGO_TARGET_DIR=$ziel/eigene cargo build --release --locked --manifest-path server/ultraos-server/Cargo.toml &&
  cargo build --release --locked -p ultar-mesh --bins --examples || { echo "NACHTS-SERVER: FEHLER (build)"; exit 1; }
srv=$ziel/eigene/release/ultraos-server

echo "== the server's operation"
BIN=$srv bash server/ultraos-server/deploy/test-betrieb.sh > "$ort/betrieb.log" 2>&1 || rot+=(betrieb)
tail -n 40 "$ort/betrieb.log"

echo "== the device mesh under faults"
for c in ip tc nsenter curl python3; do command -v "$c" >/dev/null || { echo "::error::$c is missing"; exit 1; }; done
raum=(); [ "$(id -u)" = 0 ] || unshare -rn true 2>/dev/null || raum=(sudo -n)
"${raum[@]}" env "PATH=$PATH" BIN="$ziel/release" SRV="$srv" bash tools/verbund-chaos/chaos.sh > "$ort/verbund-chaos.log" 2>&1 || rot+=(verbund-chaos)
grep -v "Killed" "$ort/verbund-chaos.log" | tail -n 50

[ ${#rot[@]} = 0 ] || { echo "NACHTS-SERVER: FEHLER (${rot[*]})"; exit 1; }
echo "NACHTS-SERVER: ALLES OK"
