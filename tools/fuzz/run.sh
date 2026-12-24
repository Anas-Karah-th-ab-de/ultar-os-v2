#!/usr/bin/env bash
# Coverage-guided fuzzing of the parsers that read hostile bytes (PRE-PRODUCTION-REMEDIATION-PLAN 6.1,
# SECURITY-AUDIT K-10). The targets and what they run: tools/fuzz/src/lib.rs.
#
#   bash tools/fuzz/run.sh [target ...]      every target (or the named ones), FUZZ_SECONDS each
#
# Needs the nightly toolchain and cargo-fuzz the CI job "Fuzzing" pins:
#   rustup toolchain install nightly-2026-12-01 --profile minimal
#   cargo install cargo-fuzz --version 0.13.2 --locked
# Variables: FUZZ_SECONDS (60) per target, FUZZ_TIMEOUT (10) seconds one input may take, FUZZ_TOOLCHAIN,
# FUZZ_OUT (out/fuzz) with corpus/<target> (the seeds the target writes itself, then what the fuzzer kept),
# findings/<target> (crash-*, timeout-*, oom-*) and logs/<target>.log. A corpus already there is used again.
#
# First every input in tools/fuzz/regressions/<target>/ runs once (each was a finding, fixed since), then the
# fuzzer. Ends with 1 and names each finding (input file, panic location) when a target found something.
set -uo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT" || exit 2
TOOLCHAIN=${FUZZ_TOOLCHAIN:-nightly-2026-12-01}
SECONDS_EACH=${FUZZ_SECONDS:-60}
TIMEOUT=${FUZZ_TIMEOUT:-10}
OUT=${FUZZ_OUT:-out/fuzz}
TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}/fuzz
TRIPLE=$(rustc +"$TOOLCHAIN" -vV | sed -n 's/^host: //p')
ALL=(ext4 exfat ntfs lvm loader verity pkg netproto rar bus usb netlink tcp)
if [ $# -gt 0 ]; then TARGETS=("$@"); else TARGETS=("${ALL[@]}"); fi
mkdir -p "$OUT/logs"
OUT=$(cd "$OUT" && pwd)

# -a: debug assertions and overflow checks (an overflow is a finding); AddressSanitizer (cargo-fuzz default)
echo "== build (${TOOLCHAIN}, cargo-fuzz $(cargo +"$TOOLCHAIN" fuzz --version 2>/dev/null | awk '{print $2}'))"
if ! CARGO_INCREMENTAL=0 cargo +"$TOOLCHAIN" fuzz build -a --fuzz-dir tools/fuzz --target-dir "$TARGET_DIR"; then
  echo "FUZZING: the targets do not build"; exit 1
fi
BIN=$TARGET_DIR/$TRIPLE/release
FOUND=()
SUMMARY=$OUT/summary.txt
printf '%-9s %8s %10s %8s %6s  %s\n' target seconds runs runs/s cov result > "$SUMMARY"

report() { # target, log: the finding's input and panic location
  local t=$1 log=$2
  for f in "$OUT/findings/$t"/*; do [ -e "$f" ] && FOUND+=("$t: $f"); done
  grep -m3 -E "panicked at|ERROR: AddressSanitizer|ERROR: libFuzzer|SUMMARY:" "$log" | sed "s/^/  $t: /"
}

for t in "${TARGETS[@]}"; do
  bin=$BIN/$t
  if [ ! -x "$bin" ]; then echo "no target $t (one of: ${ALL[*]})"; FOUND+=("$t: not built"); continue; fi
  corpus=$OUT/corpus/$t findings=$OUT/findings/$t log=$OUT/logs/$t.log
  mkdir -p "$corpus" "$findings"
  regressions=(tools/fuzz/regressions/"$t"/*)
  if [ -e "${regressions[0]}" ]; then
    echo "== $t: ${#regressions[@]} regression input(s)"
    if ! "$bin" -timeout="$TIMEOUT" -rss_limit_mb=2048 "${regressions[@]}" > "$OUT/logs/$t.regressions.log" 2>&1; then
      FOUND+=("$t: regression input fails again (log $OUT/logs/$t.regressions.log)")
      report "$t" "$OUT/logs/$t.regressions.log"
    fi
  fi
  echo "== $t: fuzzing ${SECONDS_EACH} s"
  ULTAR_FUZZ_SEEDS=$corpus "$bin" "$corpus" -max_total_time="$SECONDS_EACH" -timeout="$TIMEOUT" \
    -rss_limit_mb=2048 -malloc_limit_mb=512 -max_len=262144 -print_final_stats=1 \
    -artifact_prefix="$findings/" > "$log" 2>&1
  code=$?
  runs=$(sed -n 's/^stat::number_of_executed_units: *//p' "$log" | tail -1)
  rate=$(sed -n 's/^stat::average_exec_per_sec: *//p' "$log" | tail -1)
  cov=$(grep -oE 'cov: [0-9]+' "$log" | tail -1 | awk '{print $2}')
  result=clean
  if [ "$code" -ne 0 ] || [ -n "$(ls -A "$findings")" ]; then
    result="FINDING (exit $code)"
    report "$t" "$log"
    [ -n "$(ls -A "$findings")" ] || FOUND+=("$t: exit $code without input (log $log)")
  fi
  printf '%-9s %8s %10s %8s %6s  %s\n' "$t" "$SECONDS_EACH" "${runs:-?}" "${rate:-?}" "${cov:-?}" "$result" | tee -a "$SUMMARY"
done

echo
cat "$SUMMARY"
if [ ${#FOUND[@]} -gt 0 ]; then
  echo
  echo "FUZZING: ${#FOUND[@]} finding(s) – reproduce with: $BIN/<target> <input>; keep a fixed one in tools/fuzz/regressions/<target>/"
  printf '  %s\n' "${FOUND[@]}"
  exit 1
fi
echo "FUZZING: no findings (${#TARGETS[@]} target(s), ${SECONDS_EACH} s each)"
