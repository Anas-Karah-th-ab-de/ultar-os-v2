#!/bin/sh
# The linker of aarch64-unknown-linux-gnu (.cargo/config.toml): scripts/statisch-linken.sh with the cross compiler.
ULTAR_LINK_CC=${ULTAR_LINK_CC:-aarch64-linux-gnu-gcc} exec sh "$(dirname "$0")/statisch-linken.sh" "$@"
