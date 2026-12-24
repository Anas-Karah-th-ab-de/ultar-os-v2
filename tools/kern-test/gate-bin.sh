# shellcheck shell=bash
# The static programs a gate copies into its image (the test image has no C library); sourced by the gates.
#   gate_bin <gate> <target directory> <cargo package arguments…>   builds them there and sets BIN to their folder;
#   with GATE_BIN=<folder> (vorbau.sh programme) they are built already
gate_bin() {
  local tor=$1 ziel=$2; shift 2
  if [ -n "${GATE_BIN:-}" ]; then BIN=$GATE_BIN; return; fi
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked --target x86_64-unknown-linux-gnu --target-dir "$ziel" "$@" \
    || { echo "FAIL  $tor: build of $*"; exit 1; }
  # shellcheck disable=SC2034 # read by the gate
  BIN=$ziel/x86_64-unknown-linux-gnu/release
}
