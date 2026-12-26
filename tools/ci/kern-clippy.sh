#!/usr/bin/env bash
# Clippy for the code in ring 0 and before it (OFFEN-PLAN 7.36): the kernel, the loader and the crates of drivers/kernel have
# lock files of their own, so `cargo clippy` on the workspace never saw them.
#   kern-clippy.sh [kern] [lader] [treiber] [fuzz]     these parts side by side; the first three when none is named
#   kern-clippy.sh --selbsttest                        the rules with a stand-in for cargo
# kern: as it is shipped, as the test kernel (only there the lints for unused code are on, src/main.rs), with every feature
# at once, the laboratory's too, and without those that are on by default (the USB controllers are polled then). lader: the programs for the firmware, and the part the host tests; release and laboratory.
# treiber: every folder of drivers/kernel with its tests (a new one is in by itself). fuzz: the workspace tools/fuzz, in the
# job that builds it.
# Everything is looked at, also after a finding; one is enough for exit 1 (build.warnings = deny, as in the job's other Clippy
# step). Protocols: out/kern-clippy/<name>.log. Verdict line: "KERN-CLIPPY: ALLES OK (<n> runs)".
# Needs the toolchain of rust-toolchain.toml with clippy and rust-src (the firmware's target builds core itself).
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 2

if [ "${1:-}" = --selbsttest ]; then
  w=$(mktemp -d); trap 'rm -rf "$w"' EXIT
  # shellcheck disable=SC2016 # for the stand-in
  printf '%s\n' '#!/usr/bin/env bash' 'echo "$PWD $*" >> "$RUFE"' '[ "${CARGO_BUILD_WARNINGS:-}" = deny ] || exit 0' \
    'case "$PWD $*" in $ROT) echo "warning: a finding"; exit 101 ;; esac' > "$w/cargo"; chmod +x "$w/cargo"
  kisten=$(printf '%s\n' drivers/kernel/*/Cargo.toml | wc -l) schlecht=0
  soll() { # <what> <pattern of the red calls> <expected code> <expected calls> <text> [part…]
    local was=$1 rot=$2 rc=$3 rufe=$4 text=$5 aus ist=0; shift 5; : > "$w/rufe"
    aus=$(PATH=$w:$PATH RUFE=$w/rufe ROT=$rot KERN_CLIPPY_ORT=$w/ort bash tools/ci/kern-clippy.sh "$@" 2>&1) || ist=$?
    if [ "$ist" = "$rc" ] && [ "$(wc -l < "$w/rufe")" = "$rufe" ] && grep -qF -- "$text" <<<"$aus"; then echo "ok    $was"
    else echo "FAIL  $was: code $ist, $(wc -l < "$w/rufe") calls: $aus"; schlecht=1; fi
  }
  soll "nothing found" "none" 0 $((8 + kisten)) "KERN-CLIPPY: ALLES OK ($((8 + kisten)) runs)"
  soll "a finding in the test kernel only" "*/ultar-kern *--release --features konsole*" 1 4 "warning: a finding" kern
  soll "a finding in the loader: the other parts are looked at too" "*ultar-loader*labor*" 1 $((8 + kisten)) "FEHLER (lader)"
  soll "a finding in one driver crate" "*/nat/Cargo.toml*" 1 "$kisten" "FAIL  treiber-nat" treiber
  soll "a finding in the fuzz targets" "*/fuzz/Cargo.toml --workspace*" 1 1 "FEHLER (fuzz)" fuzz
  soll "no such part" "none" 2 0 "no part kernel" kernel
  exit "$schlecht"
fi

[ $# -gt 0 ] || set -- kern lader treiber
for t in "$@"; do case $t in kern | lader | treiber | fuzz) ;; *) echo "kern-clippy.sh: no part $t (kern, lader, treiber, fuzz)"; exit 2 ;; esac; done
export ORT=${KERN_CLIPPY_ORT:-$PWD/out/kern-clippy} CARGO_BUILD_WARNINGS=deny CARGO_INCREMENTAL=0 CARGO_TERM_COLOR=never
unset CARGO_TARGET_DIR   # each keeps its own target folder, as its builds and tests do
rm -rf "$ORT"; mkdir -p "$ORT"

lauf() { # <name> <folder> <argument of cargo clippy…>: one run; when it is red, what it found
  local name=$1 ort=$2 t0=$SECONDS; shift 2
  if (cd "$ort" && cargo clippy --locked --keep-going "$@") > "$ORT/$name.log" 2>&1 < /dev/null; then echo "ok    $name [$((SECONDS - t0)) s]"; return 0; fi
  echo "FAIL  $name [$((SECONDS - t0)) s]"$'\n'"$(grep -vE '^ *(Compiling|Checking|Download(ed|ing)) ' "$ORT/$name.log")"; return 1
}
kern() {
  local rot=0
  # startplatte: the driver program the kernel would carry; any file will do, nothing is linked
  export RUSTC_BOOTSTRAP=1 ULTAR_BLOCKTREIBER=$PWD/LICENSE
  lauf kern kernel/ultar-kern --release || rot=1
  lauf kern-konsole kernel/ultar-kern --release --features konsole || rot=1
  lauf kern-alles kernel/ultar-kern --release --all-features || rot=1
  lauf kern-ohne kernel/ultar-kern --release --no-default-features --features konsole || rot=1
  return "$rot"
}
lader() {
  local rot=0 toml=kernel/ultar-loader/Cargo.toml
  # from here its .cargo/config.toml (the firmware's target) does not apply
  lauf lader-rechner . --manifest-path "$toml" --lib --tests || rot=1
  lauf lader-rechner-labor . --manifest-path "$toml" --lib --tests --features labor || rot=1
  export RUSTC_BOOTSTRAP=1
  lauf lader kernel/ultar-loader --release --features probe || rot=1
  lauf lader-labor kernel/ultar-loader --release --all-features || rot=1
  return "$rot"
}
treiber() {
  export -f lauf
  printf '%s\n' drivers/kernel/*/Cargo.toml | cut -d/ -f3 \
    | xargs -P $((($(nproc) + 1) / 2)) -I{} bash -c 'lauf treiber-{} . --manifest-path drivers/kernel/{}/Cargo.toml --all-targets'
}
fuzz() { lauf fuzz . --manifest-path tools/fuzz/Cargo.toml --workspace --all-targets --target-dir target/fuzz-clippy; }

declare -A pid; rot=()
for t in "$@"; do "$t" > "$ORT/$t.txt" 2>&1 & pid[$t]=$!; done
for t in "$@"; do wait "${pid[$t]}" || rot+=("$t"); cat "$ORT/$t.txt"; done
[ ${#rot[@]} = 0 ] || { echo "KERN-CLIPPY: FEHLER (${rot[*]})"; exit 1; }
echo "KERN-CLIPPY: ALLES OK ($(cat "$ORT"/*.txt | grep -c '^ok ') runs)"
