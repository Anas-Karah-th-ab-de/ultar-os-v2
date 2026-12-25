#!/usr/bin/env bash
# Every Cargo.lock of the repository fits its Cargo.toml and those of the crates beside it (job `gate`). A new dependency of a
# shared crate changes the lock files of the workspaces outside the main one too (browser engine, server, kernel, fuzzing);
# forgotten, they stop the jobs that build with --locked one after the other (run 51715535760, 25.12.2026).
#   sperrdateien.sh [folder]     the repository, or another folder with lock files (test-sperrdateien.sh)
# Ends with 75 when only the network was missing (umgebung.sh).
set -uo pipefail
source "$(dirname "$0")/umgebung.sh"
cd "${1:-$(dirname "$0")/../..}" || exit 2
if [ -n "${1:-}" ]; then alle=$(find . -name Cargo.lock -printf '%P\n' | sort); else alle=$(git ls-files | grep -E '(^|/)Cargo\.lock$'); fi
rot=0 netz=0 n=0
aus=$(mktemp); trap 'rm -f "$aus"' EXIT
lesen() { (cd "$(dirname "$1")" && cargo metadata --locked --format-version 1 2>"$aus" >/dev/null); }
while read -r l; do
  n=$((n + 1))
  lesen "$l" && continue
  if ! grep -q "because --locked was passed" "$aus"; then
    rc=0; mit_wiederholung "Kisten zu $l" "${KISTEN_ADRESSE:-https://index.crates.io/config.json}" lesen "$l" || rc=$?
    [ "$rc" != 0 ] || continue
    [ "$rc" != 75 ] || { netz=1; continue; }
  fi
  if grep -q "because --locked was passed" "$aus"; then
    echo "FAIL  $l does not fit its Cargo.toml: run \`cargo metadata >/dev/null\` in $(dirname "$l") and commit it"
  else echo "FAIL  $l: $(grep -m1 -E '^error' "$aus" || head -1 "$aus")"; fi
  rot=1
done <<<"$alle"
[ "$rot" = 0 ] || { echo "SPERRDATEIEN: FEHLER"; exit 1; }
[ "$netz" = 0 ] || { echo "SPERRDATEIEN: UMGEBUNG, siehe oben"; exit 75; }
echo "SPERRDATEIEN: ALLES OK ($n)"
