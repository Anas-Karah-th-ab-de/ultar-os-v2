#!/usr/bin/env bash
# `cargo test` with the test programs side by side (OFFEN-PLAN 1.11; docs/archiv/integration/ci.md "Testprogramme nebeneinander").
# cargo runs its about thousand test programs one after the other, most of them waiting for a clock or a process of their
# own: 1100 to 1500 seconds of the job `test`. Here cargo still starts each one with the folder and the environment it always
# has, but through a runner (CARGO_TARGET_<triple>_RUNNER, the second half of this file): it takes one of TEST_NEBEN places,
# lets the program go on by itself and lets cargo start the next. A program that fails runs once more alone, which is how it
# ran before; it is red when it fails there too, and named as a warning when it does not.
#   testlauf.sh [cargo test argument…]      e.g. --locked --workspace --exclude ultar-shell
#   testlauf.sh --selbsttest                the rules with stand-in programs
# TEST_NEBEN: programs at once (a third of the processors, at least 1); TEST_FRIST: seconds one may take (900).
# Protocols: out/testlauf/<number>-<program>.log (TESTLAUF_ORT: another folder); the job's log gets one line per program, the
# whole text of a red one.
# Documentation tests run in the foreground as always. A crate that does not compile keeps cargo from running any test: every
# error is shown then, and the tests of the other crates run all the same – one red run says everything. Exit 1 when cargo or a
# program failed.
set -uo pipefail

# ---- the runner: cargo calls it as `testlauf.sh <program> <argument>…` ----
if [ -n "${TESTLAUF:-}" ]; then
  case "$1" in */deps/*) ;; *) exec "$@" ;; esac       # rustdoc's programs are deleted when they end
  # what a test starts itself (cargo in the Code-Werkstatt's tests) is no program of this run
  unset "CARGO_TARGET_${TESTLAUF_ZIEL}_RUNNER"
  d=$TESTLAUF neben=$TESTLAUF_NEBEN; unset TESTLAUF TESTLAUF_NEBEN TESTLAUF_ZIEL
  n=$(printf '%04d' "$(find "$d" -name '*.los' | wc -l)")-$(basename "$1" | sed 's/-[0-9a-f]\{16\}$//')
  { printf 'cd %q || exit 99\n' "$PWD"; export -p; printf 'exec '; printf '%q ' "$@"; echo; } > "$d/$n.los"
  while :; do
    for i in $(seq "$neben"); do
      exec 9>"$d/platz$i"
      flock -n 9 || continue
      # timeout also gives the program its signals back: a shell starts a background command deaf to Ctrl+C
      ( s=$(date +%s%N); timeout -k 20 "${TEST_FRIST:-900}" "$@" 9>&- > "$d/$n.log" 2>&1 < /dev/null
        printf '%s %s\n' "$?" $(( ($(date +%s%N) - s) / 1000000 )) > "$d/$n.neu"; mv "$d/$n.neu" "$d/$n.rc" ) > /dev/null 2>&1 &
      exit 0
    done
    sleep 0.05
  done
fi

cd "$(dirname "$0")/../.." || exit 2
ICH=$PWD/tools/ci/testlauf.sh

zeile() { # <number-name>: how many tests, from the program's own words
  local zahl; zahl=$(grep -aoE '^test result: .* [0-9]+ passed' "$2/$1.log" | grep -oE '[0-9]+ passed' | awk '{s += $1} END {print s + 0}')
  echo "${1#*-}: $zahl tests"
}
sammeln() { # <folder> <code of cargo>
  local d=$1 cargo=$2 n rc ms rot=0 allein=0 zahl=0
  for n in $(cd "$d" && ls ./*.los 2>/dev/null | sed 's,^\./,,; s/\.los$//' | sort); do
    while [ ! -f "$d/$n.rc" ]; do sleep 0.1; done
    read -r rc ms < "$d/$n.rc"; zahl=$((zahl + 1))
    if [ "$rc" = 0 ]; then echo "ok    $(zeile "$n" "$d"), $((ms / 1000)).$(printf '%03d' $((ms % 1000)) | cut -c1) s"; continue; fi
    [ "$rc" != 124 ] || echo "      $n: stopped after ${TEST_FRIST:-900} s" | tee -a "$d/$n.log"
    mv "$d/$n.log" "$d/$n.nebeneinander.log"; rot="$rot $n"
  done
  # alone, when nothing else of this run is left: as each one ran before
  # shellcheck disable=SC2086 # a list of words
  set -- $rot; shift; rot=0
  for n in "$@"; do
    if timeout -k 20 "${TEST_FRIST:-900}" bash "$d/$n.los" > "$d/$n.log" 2>&1 < /dev/null; then
      allein=$((allein + 1)); echo "ok    $(zeile "$n" "$d"), only alone"
      grep -aE "^test .*FAILED|panicked at|stopped after" "$d/$n.nebeneinander.log" | head -8 | sed 's/^/      /'
      echo "::warning title=Test nur allein grün::${n#*-} failed beside other test programs and passed alone (${d#"$PWD"/}/$n.nebeneinander.log)"
    else
      rot=$((rot + 1)); echo "FAIL  ${n#*-}"; tail -n 400 "$d/$n.log"; echo "::error title=Test rot::${n#*-}"
    fi
  done
  [ "$cargo" = 0 ] || echo "FAIL  cargo test ended with $cargo"
  if [ "$rot" = 0 ] && [ "$cargo" = 0 ]; then echo "TESTLAUF: ALLES OK ($zahl programs, $allein only alone)"; return 0; fi
  echo "TESTLAUF: FEHLER ($rot of $zahl programs red)"; return 1
}

# testen <folder> <cargo test argument…>: cargo test through the runner
testen() {
  local d=$1; shift
  env "CARGO_TARGET_${ziel}_RUNNER=$ICH" TESTLAUF="$d" TESTLAUF_NEBEN="$neben" TESTLAUF_ZIEL="$ziel" cargo test "$@" 2> >(grep -vE '^\s+(Running|Doc-tests) ' >&2)
}
# rest <file with cargo's messages> <cargo test argument…>: the arguments without the crates that did not compile and without
# all that need one whose library did not, one per line; nothing when none is left. Says on stderr who is left out
rest() {
  cargo metadata --no-deps --format-version 1 2>/dev/null | python3 -I -c '
import json, re, sys
braucht = {p["name"]: {d["name"] for d in p["dependencies"] if d.get("path")} for p in json.load(sys.stdin)["packages"]}
raus, offen = {}, []
for name, ziel in re.findall(r"could not compile `([^`]+)` \(([^)]*)\)", open(sys.argv[1], errors="replace").read()):
    raus[name] = "does not compile"
    if ziel in ("lib", "build script"):
        offen.append(name)
while offen:
    weg = offen.pop()
    for name in sorted(n for n in braucht if weg in braucht[n] and n not in raus):
        raus[name] = f"not tested, it needs {weg}"
        offen.append(name)
for name, grund in sorted(raus.items()):
    print(f"FAIL  {name}: {grund}\n::error title=Test nicht gelaufen::{name}: {grund}", file=sys.stderr)
worte, aus = sys.argv[2:], []
if "--workspace" in worte:
    aus = worte + [w for name in sorted(raus) if name in braucht for w in ("--exclude", name)]
else:
    paare = list(zip(worte, worte[1:]))
    behalten = [name for w, name in paare if w == "-p" and name not in raus]
    andere = [w for i, w in enumerate(worte) if w != "-p" and (i == 0 or worte[i - 1] != "-p")]
    aus = andere + [w for name in behalten for w in ("-p", name)] if behalten else []
if raus:
    print(*aus, sep="\n", end="\n" if aus else "")' "$@"
}
# alles <folder> <cargo test argument…>: every test that can run; the code of the first cargo
alles() {
  local d=$1 rc=0 a; shift
  testen "$d" "$@" || rc=$?
  [ "$rc" != 0 ] && [ -z "$(find "$d" -name '*.los' -print -quit)" ] || return "$rc"
  echo "testlauf: something does not compile; every error of it, then the tests of the other crates"
  cargo build --keep-going --tests --examples "$@" > "$d/bau.txt" 2>&1 || true
  awk '/^error/ {an = 1} /^[[:space:]]*$/ {an = 0} an' "$d/bau.txt" | head -n 400
  mapfile -t a < <(rest "$d/bau.txt" "$@")
  [ "${#a[@]}" = 0 ] || testen "$d" "${a[@]}" || true
  return "$rc"
}

selbsttest() {
  local d aus; d=$(mktemp -d); trap 'rm -rf "$d"' RETURN
  mkdir -p "$d/deps" "$d/l"
  # each stand-in notes when it starts and ends
  for p in gut-1 gut-2 gut-3 rot-1 nur-1; do
    cat > "$d/deps/$p" <<PROGRAMM
#!/bin/bash
echo "\$(date +%s%N) an" >> $d/zeiten; trap 'echo "\$(date +%s%N) aus" >> $d/zeiten' EXIT
sleep 0.5; [ "\$1" = wort ] && [ "\$EIGEN" = "a b" ] && [ "\$PWD" = "$d" ] || { echo "test x ... FAILED (Umgebung)"; exit 3; }
(( (0x\$(sed -n 's/^SigIgn:[[:space:]]*//p' /proc/self/status) & 6) == 0 )) || { echo "test x ... FAILED (Signale)"; exit 3; }
case $p in rot*) echo "test x ... FAILED"; exit 101 ;; nur*) [ -e $d/zweiter ] || { touch $d/zweiter; echo "test y ... FAILED"; exit 101; } ;; esac
echo "test result: ok. 2 passed; 0 failed"
PROGRAMM
    chmod +x "$d/deps/$p"
  done
  printf '#!/bin/bash\nsleep 60\n' > "$d/deps/hangt"; chmod +x "$d/deps/hangt"
  lauf() { local p; for p in "$@"; do ( cd "$d" && EIGEN="a b" TESTLAUF=$d/l TESTLAUF_NEBEN=2 TESTLAUF_ZIEL=X TEST_FRIST=2 bash "$ICH" "$d/deps/$p" wort ) || return 1; done; }
  lauf gut-1 gut-2 gut-3 nur-1 && aus=$(TEST_FRIST=2 sammeln "$d/l" 0) || { echo "FAIL  green run: $aus"; return 1; }
  grep -q "TESTLAUF: ALLES OK (4 programs, 1 only alone)" <<<"$aus" && grep -q "ok    nur-1: 2 tests, only alone" <<<"$aus" || { echo "FAIL  $aus"; return 1; }
  [ "$(sort -n "$d/zeiten" | awk '{n += $2 == "an" ? 1 : -1; if (n > m) m = n} END {print m}')" = 2 ] || { echo "FAIL  not two at once"; cat "$d/zeiten"; return 1; }
  rm -rf "$d/l"; mkdir "$d/l"
  lauf gut-1 rot-1 hangt; aus=$(TEST_FRIST=2 sammeln "$d/l" 0) && { echo "FAIL  a red program passed: $aus"; return 1; }
  grep -q "TESTLAUF: FEHLER (2 of 3 programs red)" <<<"$aus" || { echo "FAIL  $aus"; return 1; }
  rm -rf "$d/l"; mkdir "$d/l"
  lauf gut-1; aus=$(sammeln "$d/l" 101) && { echo "FAIL  cargo's own failure is lost"; return 1; }
  [ "$(cd "$d" && TESTLAUF=$d/l TESTLAUF_NEBEN=2 TESTLAUF_ZIEL=X bash "$ICH" /bin/echo doc)" = doc ] || { echo "FAIL  a documentation test does not run in the foreground"; return 1; }
  # crates that do not compile: a is fine, b's library is broken, c needs b, d's test is broken, e needs d
  mkdir "$d/ws"; printf '[workspace]\nmembers = ["a", "b", "c", "d", "e"]\nresolver = "2"\n' > "$d/ws/Cargo.toml"
  for p in a b c d e; do
    mkdir -p "$d/ws/$p/src"; printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\n' "$p" > "$d/ws/$p/Cargo.toml"
    printf '#[test]\nfn lief_%s() {}\n' "$p" > "$d/ws/$p/src/lib.rs"
  done
  echo 'b = { path = "../b" }' >> "$d/ws/c/Cargo.toml"; echo 'd = { path = "../d" }' >> "$d/ws/e/Cargo.toml"
  echo 'pub const X: u32 = "x";' >> "$d/ws/b/src/lib.rs"; printf '#[test]\nfn kaputt() { let _: u32 = "x"; }\n' >> "$d/ws/d/src/lib.rs"
  mkdir "$d/o"
  aus=$(cd "$d/ws" && unset CARGO_TARGET_DIR && { alles "$d/o" --offline --workspace; sammeln "$d/o" $?; } 2>&1) && { echo "FAIL  crates that do not compile pass: $aus"; return 1; }
  for p in "ok    a: 1 tests" "ok    e: 1 tests" "FAIL  b: does not compile" "FAIL  c: not tested, it needs b" "FAIL  d: does not compile" "TESTLAUF: FEHLER (0 of 2"; do
    grep -qF "$p" <<<"$aus" || { echo "FAIL  no \"$p\" in: $aus"; return 1; }
  done
  [ "$(cd "$d/ws" && rest "$d/o/bau.txt" --locked -p a -p c -p d 2>/dev/null | paste -sd' ')" = "--locked -p a" ] || { echo "FAIL  the packages named one by one"; return 1; }
  echo "TESTLAUF-SELBSTTEST: ALLES OK"
}
cpus=$(nproc); neben=${TEST_NEBEN:-$(( cpus / 3 > 0 ? cpus / 3 : 1 ))}
ziel=$(rustc -vV | sed -n 's/^host: //p' | tr 'a-z-' 'A-Z_')
[ "${1:-}" != --selbsttest ] || { selbsttest; exit; }

d=${TESTLAUF_ORT:-$PWD/out/testlauf}; rm -rf "$d"; mkdir -p "$d"
echo "testlauf: $neben programs at once, $cpus processors"
rc=0
alles "$d" "$@" || rc=$?
sammeln "$d" "$rc"
