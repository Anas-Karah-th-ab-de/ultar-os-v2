#!/usr/bin/env bash
# The installed system when nothing can be stored on /data: its file system has a feature nobody here knows, or a journal that
# is damaged (daten-nur-lesen.py). The person signs in as before and is told, every service stays, the disk stays as it was.
# VMDK=<disk of tools/vm/make-vmware.sh>, VM_PASSWORD_FILE=<its account's password>, OUT=<folder of the logs and pictures>.
# Needs debugfs, qemu-img and tesseract with the Arabic data. Verdict line: DATEN-NUR-LESEN: ALLES OK.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=${OUT:-out/daten-nur-lesen}; mkdir -p "$OUT"
W=$(mktemp -d "${TMPDIR:-/tmp}/daten-nur-lesen.XXXXXX"); trap 'rm -rf "$W"' EXIT
PASSWORD_FILE=${VM_PASSWORD_FILE:?} timeout 1500 python3 tools/kern-test/daten-nur-lesen.py "${VMDK:?}" "$W" "$OUT/lauf"
