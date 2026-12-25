#!/usr/bin/env bash
# Fills the Code-Werkstatt's payload (tools/release/build-apps.sh calls this with the payload
# folder and the folder of the static release binaries; docs/archiv/integration/ultar-codewerk.md):
#   <payload>/ultar-codewerk-agent   the helper's door (codewerk.act on the bus, [service]); the
#                                    build put it there already as the package's program
#   <payload>/ultar-codewerk-zelle   the cell a test program of a project runs in (code_test)
#   <payload>/rust/                  the Rust toolchain with the app SDK, seen as /app/rust:
#                                    ULTAR_RUST_TOOLCHAIN=<dir made by make-rust-toolchain.sh with
#                                    prefix /app/rust>, or made here (needs network once)
# Without a toolchain (exit 77) the store is built without this package and says so.
set -euo pipefail
payload="$1"; bin="$2"
cd "$(dirname "$0")/../.."
[ -x "$payload/ultar-codewerk-agent" ] || { echo "ultar-codewerk-agent missing in $payload"; exit 1; }
file "$payload/ultar-codewerk-agent" | grep -Eq "statically linked|static-pie linked" \
  || { echo "ultar-codewerk-agent is not static"; exit 1; }
cp "$bin/ultar-codewerk-zelle" "$payload/ultar-codewerk-zelle"; chmod 755 "$payload/ultar-codewerk-zelle"
file "$payload/ultar-codewerk-zelle" | grep -Eq "statically linked|static-pie linked" \
  || { echo "ultar-codewerk-zelle is not static"; exit 1; }
src=${ULTAR_RUST_TOOLCHAIN:-}
if [ -z "$src" ]; then
  src=$(mktemp -d)/rust
  bash tools/werkstatt/make-rust-toolchain.sh "$src" /app/rust \
    || { echo "no Rust toolchain (set ULTAR_RUST_TOOLCHAIN or let make-rust-toolchain.sh fetch it)"; exit 77; }
fi
[ -x "$src/bin/cargo" ] && [ -d "$src/sdk/vendor" ] || { echo "$src is not a toolchain of make-rust-toolchain.sh"; exit 1; }
# the loader must be the one at /app/rust, where the cell sees the package
interp=$(patchelf --print-interpreter "$src/bin/rustc")
[ "$interp" = /app/rust/lib/ld-musl-x86_64.so.1 ] || { echo "toolchain made for $interp, not /app/rust"; exit 1; }
cp -a "$src" "$payload/rust"
echo "codewerk payload: agent + toolchain $(du -sh "$payload/rust" | cut -f1)"
