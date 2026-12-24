#!/bin/sh
# Publication lock (docs/archiv/PRE-PRODUCTION-REMEDIATION-PLAN.md 2.2, finding B-08): refuses a file that must never leave
# the builder signed: a private VMware machine (*PRIVATE* in the name: laboratory loader, verity-labor kernel,
# preset account), a laboratory loader (ULTAR-KENNUNG:LADER=LABOR, kernel/ultar-loader/src/sig.rs) and a laboratory
# kernel (ULTAR-KENNUNG:VERITY=LABOR, kernel/ultar-kern/src/verity.rs) or test kernel (ULTAR-KENNUNG:KONSOLE=AN,
# kernel/ultar-kern/src/shell.rs) – also inside an .xz, .gz or .zip (every
# member; the VMware disks are monolithicSparse, their data blocks lie uncompressed in the member).
#   release-guard.sh <file>...    exit 0: every file may be signed and published; exit 1: refused, with the reason
# publish-release.sh, publish-update.sh and sign-verity.sh call it before they sign anything. There is no switch to
# turn it off: a laboratory build is published by building a release build.
set -eu
fail() { echo "RELEASE-GUARD: FEHLER ($*)" >&2; exit 1; }
[ $# -gt 0 ] || fail "no file"
LADER='ULTAR-KENNUNG:LADER=LABOR'
VERITY='ULTAR-KENNUNG:VERITY=LABOR'
KONSOLE='ULTAR-KENNUNG:KONSOLE=AN'

# marks: the bytes of a file on stdin; prints the laboratory marks found (one per line)
marks() {
  LC_ALL=C grep -a -o -F -e "$LADER" -e "$VERITY" -e "$KONSOLE" | sort -u
}

for f in "$@"; do
  [ -f "$f" ] || fail "not a file: $f"
  n=$(basename "$f")
  case "$n" in *PRIVATE*|*private*) fail "$n: a private build (PRIVATE) is never published" ;; esac
  case "$n" in
  *.xz)
    xz -tq -- "$f" || fail "$n: damaged xz"
    found=$(xz -dc -- "$f" | marks) ;;
  *.gz)
    gzip -tq -- "$f" || fail "$n: damaged gzip"
    found=$(gzip -dc -- "$f" | marks) ;;
  *.zip)
    command -v unzip >/dev/null || fail "unzip missing (needed to look into $n)"
    unzip -tqq -- "$f" >/dev/null || fail "$n: damaged zip"
    found=$(unzip -p -- "$f" | marks) ;;
  *) found=$(marks <"$f") ;;
  esac
  case "$found" in
  *"$LADER"*) fail "$n: contains a laboratory loader (LADER=LABOR)" ;;
  esac
  case "$found" in
  *"$VERITY"*) fail "$n: contains a laboratory kernel (VERITY=LABOR)" ;;
  esac
  case "$found" in
  *"$KONSOLE"*) fail "$n: contains a test kernel with the kernel console (KONSOLE=AN)" ;;
  esac
  echo "RELEASE-GUARD: OK ($n)"
done
