#!/usr/bin/env bash
# sb-pc.sh – sb.sh in Git Bash on a Windows PC (docs/archiv/integration/secure-boot.md, "Beelink G1: keys on the PC").
#   sb-pc.sh keys  <keys-dir>                 PK, KEK, db with a passphrase (asked twice on this terminal)
#   sb-pc.sh enrol <keys-dir> <out-dir> [<db.crt>]  .cer/.esl for setup mode (no efitools on Windows: no .auth)
# Git Bash only finds "python", not "python3": a shim in a private directory points python3 at it.
# Paths relative to the current directory are the safest (native openssl and python read them as they are).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
shim=$(mktemp -d "${TMPDIR:-/tmp}/sb-pc.XXXXXX"); trap 'rm -rf "$shim"' EXIT
if ! python3 -c 'import sys' 2>/dev/null; then
  command -v python >/dev/null || { echo "sb-pc: python missing" >&2; exit 1; }
  printf '#!/bin/sh\nexec python "$@"\n' >"$shim/python3"; chmod +x "$shim/python3"; PATH="$shim:$PATH"
fi
bash "$here/sb.sh" "$@"
