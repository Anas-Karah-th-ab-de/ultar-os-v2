#!/usr/bin/env bash
# Builds ultar-llm for processors with AVX2 (x86-64-v3): scripts/build-ultar-llm-avx2.sh [out/llm-avx2]
#
# The ultar-llm of the image must start on every PC and is built for the plain x86-64 (llama.cpp then computes with
# SSE2). This second build is static as well and goes to /usr/lib/ultar/llm-avx2 (tools/vm/make-vmware.sh,
# LLM_AVX2_DIR); the first one hands over to it where processor and kernel support AVX2 (OFFEN-PLAN 3.17,
# system/services/ultar-llm/src/cpubuild.rs). With the graphics unit's build in use it is not needed.
#
# Its own target directory: with other RUSTFLAGS in the same one, each build would undo the other. SOURCE_DATE_EPOCH
# makes llama.cpp take exactly the instruction sets of target-cpu and nothing of the build computer.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=${1:-$ROOT/out/llm-avx2}; mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
T=x86_64-unknown-linux-gnu
cd "$ROOT"
# shellcheck source=scripts/baupfad.sh
. scripts/baupfad.sh; baupfad_umgebung
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}/llm-avx2
RUSTFLAGS="$BAUPFAD_RUSTFLAGS -C target-cpu=x86-64-v3" cargo build --locked --release -p ultar-llm --target "$T"
B=$CARGO_TARGET_DIR/$T/release/ultar-llm
if readelf -dW "$B" | grep -q '(NEEDED)'; then echo "build-ultar-llm-avx2: not static" >&2; exit 1; fi
install -m755 "$B" "$OUT/ultar-llm"
echo "$OUT/ultar-llm: $(stat -c %s "$OUT/ultar-llm") bytes"
