#!/usr/bin/env bash
# What the checksums per block cost (OFFEN-PLAN 7.34 d): the same work (schreibtempo.c) on an encrypted /data
# with and without marks, behind an NVMe controller whose flush is a real one on the host's disk (cache=none).
# Not a gate: it prints a table; only a run that does not finish is an error. RUNDEN=3 (the median is printed),
# KERN_ESP=<image>: another kernel. Put tools/kern-test/kvm-shim into PATH for KVM (TCG says nothing about speed).
set -euo pipefail
cd "$(dirname "$0")/../.."
W="$(mktemp -d)"; trap 'rm -rf "$W"' EXIT
PASS="kern-test-passwort"
RUSTFLAGS="-C target-feature=+crt-static" cargo build --release -q --target x86_64-unknown-linux-gnu -p ultar-luks
TOOL=${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release/ultar-luks
gcc -O2 -static -o "$W/schreibtempo" tools/kern-test/schreibtempo.c
mke2fs -q -t ext4 -b 4096 "$W/plain.img" 400M
cp "${KERN_ESP:-out/ultar-kern-esp.img}" "$W/esp.img"
mdel -i "$W/esp.img" ::/bin/ultar-compositor-testclient 2>/dev/null || true
mcopy -o -i "$W/esp.img" "$TOOL" "$W/schreibtempo" ::/bin/
for v in ohne mit; do
  truncate -s 480M "$W/v.img"
  if [ $v = mit ]; then echo "$PASS" | "$TOOL" format "$W/v.img" "$W/plain.img" --test --pruefsumme
  else echo "$PASS" | "$TOOL" format "$W/v.img" "$W/plain.img" --test; fi
  python3 tools/kern-test/gptimg.py "$W/rein-$v.img" "ultar-data:linux:$W/v.img" >/dev/null; rm "$W/v.img"
done
boot() { # log, command
  QARGS="-drive file=$W/d.img,if=none,id=c,format=raw,cache=none -device nvme,drive=c,serial=tempo" SMP=2 MEM=1024 WAIT=8 \
    timeout 600 python3 tools/kern-test/qtest.py "$W/esp.img" "/bin/ultar-luks unlock" "@$PASS" "%5000" "$2" >> "$1" 2>&1 || true
}
for r in $(seq 1 "${RUNDEN:-3}"); do for v in ohne mit; do
  cp --sparse=never "$W/rein-$v.img" "$W/d.img"
  boot "$W/log-$v" "/bin/schreibtempo"; boot "$W/log-$v" "/bin/schreibtempo lesen"
done; done
for v in ohne mit; do
  [ "$(grep -ac "^TEMPO-FERTIG" "$W/log-$v")" = "${RUNDEN:-3}" ] || { echo "FAIL  schreibtempo ($v)"; tail -15 "$W/log-$v"; exit 1; }
done
python3 - "$W/log-ohne" "$W/log-mit" <<'PY'
import re, statistics, sys
def lies(p):
    d = {}
    for m in re.finditer(r"TEMPO (\S+) ([0-9.]+) (\S+)", open(p, errors="replace").read()):
        d.setdefault((m[1], m[3]), []).append(float(m[2]))
    return {k: statistics.median(v) for k, v in d.items()}
a, b = lies(sys.argv[1]), lies(sys.argv[2])
print(f"{'':10} {'ohne':>8} {'mit':>8}")
for k in a:
    print(f"{k[0]:10} {a[k]:8.2f} {b[k]:8.2f} {k[1]}")
PY
