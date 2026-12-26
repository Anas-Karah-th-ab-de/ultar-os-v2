#!/usr/bin/env bash
# Disks that fail under the kernel's own NVMe and AHCI drivers (OFFEN-PLAN 7.18, docs/archiv/integration/treiber-sicherheit.md):
# an unreadable sector, a drive that does not answer in time, and a data disk whose journal cannot be written.
# IMG=<start image> (out/ultar-kern-esp.img), OUT=<log>. Needs mke2fs, debugfs, e2fsck. Verdict: PLATTEN-FEHLER: ALLES OK.
set -uo pipefail
cd "$(dirname "$0")/../.."
LOG="${OUT:-out/platten-fehler.log}"; mkdir -p "$(dirname "$LOG")"
W=$(mktemp -d "${TMPDIR:-/tmp}/platten-fehler.XXXXXX"); trap 'rm -rf "$W"' EXIT
cp "${IMG:-out/ultar-kern-esp.img}" "$W/esp.img"
if timeout 600 python3 tools/kern-test/platten-fehler.py "$W/esp.img" "$W" "$LOG"; then echo "PLATTEN-FEHLER: ALLES OK"
else echo "PLATTEN-FEHLER: FEHLER ($LOG)"; exit 1; fi
