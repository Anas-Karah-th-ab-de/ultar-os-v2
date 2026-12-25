#!/usr/bin/env bash
# Test of lizenztexte.sh (job `gate`): a stand-in for lieferkette.py that gives texts, or fails as with a lock file that does
# not fit. A missing text stops the image; only LICENCE_TEXTS=0 lets it go on.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
printf '#!/bin/bash\nmkdir -p "$2/kiste" && echo text > "$2/kiste/LICENSE"\n' > "$W/gut"
printf '#!/bin/bash\necho "error: cannot update the lock file x/Cargo.lock because --locked was passed to prevent this" >&2; exit 1\n' > "$W/schlecht"
chmod +x "$W/gut" "$W/schlecht"; mkdir -p "$W/doc/libc6" "$W/common"; echo c > "$W/doc/libc6/copyright"; echo l > "$W/common/LGPL-2.1"
export DOC=$W/doc COMMON=$W/common; unset LICENCE_TEXTS
rot=0
soll() { # <what> <code> <text> <command…>
  local was=$1 rc=$2 text=$3 aus ist=0; shift 3
  aus=$("$@" 2>&1) || ist=$?
  if [ "$ist" = "$rc" ] && grep -qF -- "$text" <<<"$aus"; then echo "ok    $was"; else echo "FAIL  $was: code $ist (expected $rc): $aus"; rot=1; fi
}
soll "every text is there" 0 "lizenztexte: 4 files" env LIEFERKETTE="$W/gut" bash tools/vm/lizenztexte.sh "$W/a"
soll "a lock file that does not fit stops the image" 1 "FEHLER: Lizenztexte der fremden" env LIEFERKETTE="$W/schlecht" bash tools/vm/lizenztexte.sh "$W/b"
soll "its reason is said" 1 "cannot update the lock file" env LIEFERKETTE="$W/schlecht" bash tools/vm/lizenztexte.sh "$W/b"
soll "asked for: a warning" 0 "WARNUNG: Lizenztexte der fremden" env LICENCE_TEXTS=0 LIEFERKETTE="$W/schlecht" bash tools/vm/lizenztexte.sh "$W/c"
soll "the C library's text is missing" 1 "FEHLER: Lizenztext von glibc" env DOC="$W/leer" LIEFERKETTE="$W/gut" bash tools/vm/lizenztexte.sh "$W/d"
echo b > "$W/common/GPL-2"; mkdir -p "$W/doc/busybox-static"; echo b > "$W/doc/busybox-static/copyright"
soll "one more program of the build computer" 0 "" bash tools/vm/lizenztexte.sh "$W/a" busybox busybox-static GPL-2
[ -s "$W/a/busybox/GPL-2" ] && [ -s "$W/a/busybox/copyright" ] || { echo "FAIL  its two files"; rot=1; }
soll "its licence is missing" 1 "FEHLER: Lizenztext von busybox" bash tools/vm/lizenztexte.sh "$W/a" busybox busybox-static GPL-9
[ "$rot" = 0 ] && echo "LIZENZTEXTE-TEST: ALLES OK" || { echo "LIZENZTEXTE-TEST: FEHLER"; exit 1; }
