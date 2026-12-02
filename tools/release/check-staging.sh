#!/usr/bin/env bash
# Checks a store staging directory (tools/release/build-apps.sh) before it goes to the release
# server: every app is signed with test keys of its role, installed through the real launcher
# code and started (system/core/ultar-launcher/tests/staged_store.rs). A package that fails
# here would be refused on a device – do not publish it.
# Usage: bash tools/release/check-staging.sh [out-dir]
set -euo pipefail
cd "$(dirname "$0")/../.."
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
OUT=$(realpath "${1:-out/store-staging}")
[ -f "$OUT/apps.tsv" ] || { echo "CHECK-STAGING: ERROR (no apps.tsv in $OUT)" >&2; exit 1; }
ULTAR_STORE_STAGING=$OUT cargo test -q --locked -p ultar-launcher --test staged_store -- --ignored --nocapture
echo "CHECK-STAGING: OK $(wc -l <"$OUT/apps.tsv") apps"
