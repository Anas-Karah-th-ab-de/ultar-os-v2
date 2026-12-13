#!/usr/bin/env bash
# Adds the App-Builder's second program to its payload (tools/release/build-apps.sh calls this
# with the payload folder and the folder of the static release binaries):
#   <payload>/ultar-appbuilder-agent   the helper's door (appbuilder.* on the bus, [service])
#   <payload>/ultar-appkit-run         the kit's runtime, copied into every app made from a template
#                                      or a sheet (crate ultar-appkit, feature gui; apps.list)
set -euo pipefail
payload="$1"; bin="$2"
for program in ultar-appbuilder-agent ultar-appkit-run; do
  [ -x "$bin/$program" ] || { echo "$program missing in $bin"; exit 1; }
  file "$bin/$program" | grep -Eq "statically linked|static-pie linked" \
    || { echo "$program is not static"; exit 1; }
  install -m 0755 "$bin/$program" "$payload/$program"
done
