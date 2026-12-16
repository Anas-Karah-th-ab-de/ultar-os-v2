#!/usr/bin/env bash
# Fills the payload of the package "files" beyond its program (called by tools/release/build-apps.sh):
#   <payload>/ultar-files                         the app (put there by build-apps.sh)
#   <payload>/ultar-unrar                         the RAR unpacker, a process of its own without rights
#                                                 (src/bin/ultar-unrar.rs); Files finds it beside itself
#   <payload>/assets/licenses/rarchive-MIT.txt    the licence of its decoder (MIT: it travels with the binary)
# Usage: prepare-payload.sh <payload directory> <directory of the static programs>
set -euo pipefail
payload="${1:?payload directory}"; bin="${2:?program directory}"
here="$(cd "$(dirname "$0")" && pwd)"
[ -x "$bin/ultar-unrar" ] || { echo "prepare-payload: ultar-unrar was not built" >&2; exit 1; }
file "$bin/ultar-unrar" | grep -Eq "statically linked|static-pie linked" || { echo "prepare-payload: ultar-unrar is not static" >&2; exit 1; }
install -m 0755 "$bin/ultar-unrar" "$payload/ultar-unrar"
install -D -m 0644 "$here/licenses/rarchive-MIT.txt" "$payload/assets/licenses/rarchive-MIT.txt"
