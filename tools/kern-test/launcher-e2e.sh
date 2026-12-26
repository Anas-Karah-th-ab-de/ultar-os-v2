#!/usr/bin/env bash
# The app launcher on the Ultar kernel: ultar-init (not PID 1) starts the shipped logd, bus and launcher
# definitions; launchtest installs signed packages over the bus, starts apps in their cells (own user ids,
# mount + pid namespaces, memory groups apps/<app>, no kernel rights) and lets a malicious app attack its
# cell: another app's data, process, environment and memory, the processes it can see, the person's files and
# autostart, a service on the loopback, root, kernel rights, namespaces, mounts, the system's files,
# privileged sockets, memory and processes beyond its group's limits (the same program and list run as an
# ordinary program on Ubuntu in tools/angriffstest/vergleich.sh). Verdict line: "LAUNCHER: ALLES OK".
# Then a second boot with a data disk: packages of 80 and 160 MiB, larger than the launcher's memory group of 64 MiB
# (rootfs/etc/ultar/services/launcher.toml), are installed by the same launcher in that group, which never runs into
# its limit; the second needs no more than the first (OFFEN-PLAN 2.4; on a device: geraet-paket.sh).
# IMG=<esp image> to use a built kernel image (else scripts/build-kern.sh builds one);
# LAUNCH_BIN=<dir> with static ultar-init, ultar-busd, ultar-logd, ultar-launcher, ultar-launcher-testapp and
# examples/launchtest (else they are built here).
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if [ -z "${LAUNCH_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --target x86_64-unknown-linux-gnu \
    -p ultar-init -p ultar-busd -p ultar-logd -p ultar-launcher --bins --examples
  LAUNCH_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
# A larger copy of the image: the static programs do not fit the 64 MiB test image.
truncate -s 256M "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mkdir -p "$WORK/content"; mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"
mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
for b in ultar-init ultar-busd ultar-logd ultar-launcher ultar-launcher-testapp examples/launchtest; do
  cp "$LAUNCH_BIN/$b" "$WORK/$(basename "$b")"; strip "$WORK/$(basename "$b")" 2>/dev/null || true
  mcopy -o -i "$WORK/esp.img" "$WORK/$(basename "$b")" ::/bin/
done
LOG="${LOG:-$WORK/launcher-e2e.log}"
SMP="${SMP:-2}" MEM="${MEM:-1024}" WAIT="${WAIT:-300}" timeout 900 python3 tools/kern-test/qtest.py "$WORK/esp.img" \
  "/bin/launchtest --bin /bin --work /tmp/lt --groups" > "$LOG" 2>&1 || true
if grep -aq "LAUNCHER: ALLES OK" "$LOG" && ! grep -aqiE "kernel panic|PANIK" "$LOG"; then
  echo "ok    LAUNCHER: ALLES OK"
  if [ "${VERBOSE:-0}" = 1 ]; then grep -aE "^LAUNCHER" "$LOG"; fi
else
  echo "FAIL  LAUNCHER"; grep -aE "LAUNCHER|ultar-init|refused|exit " "$LOG" | tail -40
  # (a message of several lines: its rest)
  grep -aA40 "[A-Z]: FEHLER" "$LOG" | tail -n +2; exit 1
fi
rm -f "$WORK/data.ext4"; mke2fs -q -t ext4 "$WORK/data.ext4" 900M
python3 tools/kern-test/gptimg.py "$WORK/data.img" "ultar-data:linux:$WORK/data.ext4" >/dev/null
QARGS="-drive file=$WORK/data.img,if=none,id=c,format=raw -device virtio-blk-pci,drive=c" SMP="${SMP:-2}" MEM=1536 \
  WAIT="${WAIT:-900}" timeout 1200 python3 tools/kern-test/qtest.py "$WORK/esp.img" \
  "/bin/launchtest --bin /bin --work /tmp/lt --groups --gross /data/lt" > "$LOG.gross" 2>&1 || true
if grep -aq "LAUNCHER: ALLES OK" "$LOG.gross" && ! grep -aqiE "kernel panic|PANIK" "$LOG.gross"; then
  echo "ok    LAUNCHER, packages larger than its memory group"; grep -ao "package of .*" "$LOG.gross" | tr -d '\r' | sed 's/^/      /'
else
  echo "FAIL  LAUNCHER, large package"; grep -aE "LAUNCHER|ultar-init|refused|exit " "$LOG.gross" | tail -40
  grep -aA40 "[A-Z]: FEHLER" "$LOG.gross" | tail -n +2; exit 1
fi
