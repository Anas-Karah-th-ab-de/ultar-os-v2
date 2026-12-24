#!/usr/bin/env bash
# Test of run.sh with stand-ins for cargo, rustc and the targets (job `gate`): several run at once, and a finding, a
# regression, an end without input and a target that was not built each make the run red.
set -euo pipefail
cd "$(dirname "$0")/../.."
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
mkdir -p "$W/path" "$W/bin"
printf '#!/bin/sh\ncase "$*" in *vV*) echo "host: x86_64-unknown-linux-gnu" ;; esac\n' > "$W/path/rustc"; cp "$W/path/rustc" "$W/path/cargo"; chmod +x "$W"/path/*
ziel() { # <name> <what it does with its findings folder $f>
  cat > "$W/bin/$1" <<ZIEL
#!/bin/bash
f=\$(printf '%s\n' "\$@" | sed -n 's/^-artifact_prefix=//p')
echo "\$(date +%s%N) an" >> $W/zeiten; sleep 0.4; echo "\$(date +%s%N) aus" >> $W/zeiten
echo "#1 cov: 7 ft: 9"; echo "stat::number_of_executed_units: 12"; echo "stat::average_exec_per_sec: 3"
$2
ZIEL
  chmod +x "$W/bin/$1"
}
lauf() { PATH="$W/path:$PATH" FUZZ_BIN=$W/bin FUZZ_OUT=$W/aus FUZZ_SECONDS=1 FUZZ_NEBEN=3 bash tools/fuzz/run.sh "$@"; }
erwarte() { grep -qF -- "$1" <<<"$aus" || { echo "FAIL  run.sh: no \"$1\" in"; echo "$aus"; exit 1; }; }
for t in ext4 exfat ntfs lvm bus; do ziel "$t" "exit 0"; done
aus=$(lauf ext4 exfat ntfs lvm bus) || { echo "FAIL  run.sh: a clean run is red"; echo "$aus"; exit 1; }
erwarte "FUZZING: no findings (5 target(s), 1 s each)"; erwarte "ext4             1         12        3      7  clean"
[ "$(sort -n "$W/zeiten" | awk '{n += $2 == "an" ? 1 : -1; if (n > m) m = n} END {print m}')" = 3 ] || { echo "FAIL  run.sh: not three at once"; exit 1; }
[ "$(sed 1d "$W/aus/summary.txt" | awk '{printf "%s ", $1}')" = "ext4 exfat ntfs lvm bus " ] || { echo "FAIL  run.sh: order of the summary"; exit 1; }
rm -rf "$W/aus"; ziel ext4 'echo "thread panicked at x.rs:1"; echo x > "${f:-/dev/null}crash-1"; exit 77'; ziel ntfs 'exit 9'; ziel lvm 'kill -9 $PPID'
aus=$(lauf ext4 exfat ntfs lvm gibtsnicht) && { echo "FAIL  run.sh: findings and the run is green"; exit 1; }
erwarte "FUZZING: "; erwarte "ext4: $W/aus/findings/ext4/crash-1"; erwarte "ext4: thread panicked at x.rs:1"
erwarte "ntfs: exit 9 without input"; erwarte "gibtsnicht: not built"; erwarte "lvm: ended without a result"
echo "FUZZ-LAUF-TEST: ALLES OK"
