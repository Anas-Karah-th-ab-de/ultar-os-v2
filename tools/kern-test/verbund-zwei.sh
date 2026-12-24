#!/usr/bin/env bash
# Two Ultar machines find each other in a network, pair with a code and exchange files over the device mesh
# (verbund-zwei.py, OFFEN-PLAN 6.2); the mesh runs as its own user behind the image's firewall and bus policy.
# IMG=<esp image> (else scripts/build-kern.sh builds one); MESH_BIN=<dir> with static ultar-mesh and
# examples/meshpaar (else built here); NETZ_LOG=<prefix> keeps both machines' output.
# Verdict line: "VERBUND-ZWEI: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if [ -z "${MESH_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --locked --release --target x86_64-unknown-linux-gnu \
    -p ultar-mesh --bins --example meshpaar
  MESH_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
cp "$IMG" "$WORK/esp.img"
for b in ultar-mesh examples/meshpaar; do
  cp "$MESH_BIN/$b" "$WORK/$(basename "$b")"; strip "$WORK/$(basename "$b")" 2>/dev/null || true
  mcopy -o -i "$WORK/esp.img" "$WORK/$(basename "$b")" ::/bin/
done
if timeout 1500 python3 tools/kern-test/verbund-zwei.py "$WORK/esp.img" ${NETZ_LOG:+"$NETZ_LOG"}; then
  echo "ok    VERBUND-ZWEI"
else
  echo "FAIL  VERBUND-ZWEI"; exit 1
fi
