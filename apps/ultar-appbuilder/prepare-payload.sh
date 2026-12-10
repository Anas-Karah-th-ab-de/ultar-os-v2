#!/usr/bin/env bash
# Adds the App-Builder's second program to its payload (tools/release/build-apps.sh calls this
# with the payload folder and the folder of the static release binaries):
#   <payload>/ultar-appbuilder-agent   the helper's door (appbuilder.* on the bus, [service])
set -euo pipefail
payload="$1"; bin="$2"
[ -x "$bin/ultar-appbuilder-agent" ] || { echo "ultar-appbuilder-agent missing in $bin"; exit 1; }
file "$bin/ultar-appbuilder-agent" | grep -Eq "statically linked|static-pie linked" \
  || { echo "ultar-appbuilder-agent is not static"; exit 1; }
install -m 0755 "$bin/ultar-appbuilder-agent" "$payload/ultar-appbuilder-agent"
