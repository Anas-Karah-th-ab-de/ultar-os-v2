#!/usr/bin/env bash
# Test of sperrdateien.sh (job `gate`): two crates of its own, one gets a dependency the other's lock file does not know.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
hier=$PWD; W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
for k in oben unten; do
  mkdir -p "$W/$k/src"; touch "$W/$k/src/lib.rs"
  printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\n' "$k" > "$W/$k/Cargo.toml"
done
echo 'unten = { path = "../unten" }' >> "$W/oben/Cargo.toml"
(cd "$W/oben" && cargo metadata --offline --format-version 1 >/dev/null 2>&1) || { echo "FAIL  the crates of the test"; exit 1; }
bash "$hier/tools/ci/sperrdateien.sh" "$W" | grep -qx "SPERRDATEIEN: ALLES OK (1)" || { echo "FAIL  a lock file that fits"; exit 1; }
mkdir -p "$W/neu/src"; touch "$W/neu/src/lib.rs"; printf '[package]\nname = "neu"\nversion = "0.1.0"\nedition = "2021"\n' > "$W/neu/Cargo.toml"
echo 'neu = { path = "../neu" }' >> "$W/unten/Cargo.toml"
aus=$(bash "$hier/tools/ci/sperrdateien.sh" "$W") && { echo "FAIL  a lock file that does not fit was taken: $aus"; exit 1; }
grep -q "^FAIL  oben/Cargo.lock does not fit its Cargo.toml" <<<"$aus" || { echo "FAIL  the message: $aus"; exit 1; }
echo "SPERRDATEIEN-TEST: ALLES OK"
