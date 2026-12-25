#!/usr/bin/env bash
# The mesh's scripts for a device, first in the emulator (OFFEN-PLAN 6.1, 6.3c, 6.5, 6.10): geraet-verbund.sh (the tests of
# launcher and mesh against the image's programs, on a data disk) and geraet-gegenstelle.sh (the stand-in for a second device,
# here beside another stand-in in the place of the person's mesh). On the host then: e2fsck of the data disk, nothing left on it.
# IMG=<esp image> from `IMG=1 scripts/build-kern.sh`; MESH_BIN=<dir> with static ultar-mesh and ultar-launcher and
# VERBUND_PROBEN=<archive of verbund-proben.sh>: not built here.
set -uo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
LOG="${GERAET_LOG:-$T/log}"
if [ -z "${MESH_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-mesh -p ultar-launcher --bins \
    --target x86_64-unknown-linux-gnu || { echo "FAIL  GERAET-VERBUND (build)"; exit 1; }
  MESH_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
[ -n "${VERBUND_PROBEN:-}" ] || { VERBUND_PROBEN=$T/verbund-proben.tgz; bash tools/kern-test/verbund-proben.sh "$VERBUND_PROBEN" || exit 1; }
truncate -s 384M "$T/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$T/esp.img" >/dev/null
mkdir "$T/inhalt"; mcopy -s -n -i "$IMG" "::/*" "$T/inhalt/"; mcopy -s -i "$T/esp.img" "$T/inhalt"/* ::/
cp "$MESH_BIN/ultar-mesh" "$MESH_BIN/ultar-launcher" "$T/"; strip "$T/ultar-mesh" "$T/ultar-launcher" 2>/dev/null
cp "$VERBUND_PROBEN" "$T/verbund-proben.tgz" 2>/dev/null
mcopy -o -i "$T/esp.img" "$T/ultar-mesh" "$T/ultar-launcher" "$T/verbund-proben.tgz" tools/kern-test/geraet-verbund.sh \
  tools/kern-test/geraet-gegenstelle.sh tools/kern-test/gegenstelle-probe.sh ::/bin/ || { echo "FAIL  GERAET-VERBUND (image)"; exit 1; }
mke2fs -q -t ext4 "$T/daten" 1500M
python3 tools/kern-test/gptimg.py "$T/daten.img" "ultar-data:linux:$T/daten" >/dev/null
QARGS="-drive file=$T/daten.img,if=none,id=d,format=raw -device virtio-blk-pci,drive=d" SMP="${SMP:-4}" MEM="${MEM:-3072}" \
  WAIT="${WAIT:-900}" timeout 2000 python3 tools/kern-test/qtest.py "$T/esp.img" \
  "/bin/busybox env PROGRAMME=/bin /bin/busybox sh /bin/geraet-verbund.sh /bin" \
  "/bin/busybox sh /bin/gegenstelle-probe.sh /bin /bin /data" "/bin/busybox sync" "/bin/busybox sleep 2" > "$LOG" 2>&1 || true
fail=0
grep -aE "^OK  |^FEHLER" "$LOG" | tr -d '\r' | sed 's/^/      /'
for s in GERAET-VERBUND GEGENSTELLE; do
  if grep -aq "^$s: ALLES OK" "$LOG"; then echo "ok    $s in the emulator"; else echo "FAIL  $s"; fail=1; fi
done
grep -aqiE "kernel panic|PANIK" "$LOG" && { echo "FAIL  kernel panic"; fail=1; }
python3 -c 'import sys; f=open(sys.argv[1],"rb"); f.seek(2048*512); open(sys.argv[2],"wb").write(f.read(int(sys.argv[3])))' "$T/daten.img" "$T/teil" $((1500 << 20))
e2fsck -y -E journal_only "$T/teil" >/dev/null 2>&1
e2fsck -fn "$T/teil" > "$T/fsck" 2>&1 && ! debugfs -R "ls /" "$T/teil" 2>/dev/null | grep -qE "geraet-|gegenstelle|handy|tisch" \
  && echo "ok    data disk: e2fsck clean, nothing left of the scripts" || { echo "FAIL  data disk"; tail -5 "$T/fsck"; fail=1; }
[ $fail = 0 ] && echo "GERAET-VERBUND: ALLES OK" || { echo "--- log (end) ---"; tail -60 "$LOG"; }
exit $fail
