#!/usr/bin/env bash
# Crash loop of a driver process under the service manager on the Ultar kernel (OFFEN-PLAN 7.27,
# docs/archiv/integration/treiber-sicherheit.md): ultar-init runs ultar-zufallsquelle as a service with its shipped rights;
# the device writes outside its domain at every start, the kernel ends the driver and resets the device, init starts it
# again with growing pauses and gives up after ten short runs (about 80 s). Meanwhile a second service goes on
# without a restart; afterwards the device is free and healthy (a good driver takes it)
# IMG=<start image>, INIT_BIN=<dir with static ultar-init and ultar-zufallsquelle> (else built).
# Verdict: INIT-SCHLEIFE: ALLES OK.
set -uo pipefail
cd "$(dirname "$0")/../.."
W=$(mktemp -d "${TMPDIR:-/tmp}/init-schleife.XXXXXX"); trap 'rm -rf "$W"' EXIT
LOG="${OUT:-out/init-schleife.log}"; mkdir -p "$(dirname "$LOG")"
if [ -z "${INIT_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked --target x86_64-unknown-linux-gnu -p ultar-init -p ultar-zufallsquelle \
    || { echo "INIT-SCHLEIFE: FEHLER (build)"; exit 1; }
  INIT_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
cp "${IMG:-out/ultar-kern-esp.img}" "$W/esp.img"
mdel -i "$W/esp.img" ::/bin/ultar-compositor ::/bin/ultar-compositor-testclient 2>/dev/null || true
mmd -i "$W/esp.img" ::/ultar ::/schleife ::/schleife/dienste 2>/dev/null
printf '1af4:1044\n' > "$W/treiberprozess"
# the shipped service file under its own name (only named driver services may keep the right device_handle), only its
# program and the fault are the test's
{ echo 'args = ["--dma-fehler", "2000"]'; sed 's#^exec = .*#exec = "/bin/ultar-zufallsquelle"#' rootfs/etc/ultar/services/zufallsquelle.toml; } > "$W/zufallsquelle.toml"
cat > "$W/herz.toml" <<'T'
exec = "/bin/busybox"
args = ["sh", "-c", "while :; do /bin/busybox sleep 1; done"]
user = 855
restart = "on-failure"
T
cat > "$W/init.toml" <<'T'
shutdown_grace_ms = 3000
service_dirs = ["/schleife/dienste"]
launcher = "/bin/ultar-init"
T
cat > "$W/lauf.sh" <<'S'
/bin/ultar-init --config /schleife/init.toml &
i=$!
/bin/busybox sleep 110
echo "SCHLEIFE-ENDE"
/bin/busybox kill -TERM $i
wait $i
echo "INIT-CODE $?"
S
mcopy -o -i "$W/esp.img" "$W/treiberprozess" ::/ultar/ && mcopy -o -i "$W/esp.img" "$W/init.toml" "$W/lauf.sh" ::/schleife/ \
  && mcopy -o -i "$W/esp.img" "$W/zufallsquelle.toml" "$W/herz.toml" ::/schleife/dienste/ \
  && mcopy -o -i "$W/esp.img" "$INIT_BIN/ultar-init" "$INIT_BIN/ultar-zufallsquelle" ::/bin/ || { echo "INIT-SCHLEIFE: FEHLER (image)"; exit 1; }
MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
  DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" SMP="${SMP:-2}" WAIT=200 \
  QARGS="-device pcie-root-port,id=rp1,bus=pcie.0,chassis=1 -device virtio-rng-pci,bus=rp1,disable-legacy=on,iommu_platform=on" \
  timeout 500 python3 tools/kern-test/qtest.py "$W/esp.img" "zeige /proc/ultar/pci-griffe" "info" "/bin/busybox sh /schleife/lauf.sh" \
  "zeige /proc/ultar/pci-griffe" "treiberprozess /bin/ultar-zufallsquelle 1af4:1044" "?zufallsquelle: runde 1" > "$LOG" 2>&1
fail=0
want() { # <what> <condition as exit code>
  if [ "$2" = 0 ]; then echo "ok    init-schleife: $1"; else echo "FAIL  init-schleife: $1"; fail=1; fi
}
starts=$(grep -aoE "exit zufallsquelle pid=[0-9]+ signal=9" "$LOG" | sort -u | wc -l)
want "the kernel ended the driver $starts times (ten short runs are the limit)" "$([ "$starts" = 10 ]; echo $?)"
grep -aq "failed zufallsquelle reason=crash_loop" "$LOG"; want "init gave up on it and said so" $?
[ "$(grep -ac "\] start herz " "$LOG")" = 1 ] && grep -aqE "exit herz .*signal=15 ran_ms=1[0-9]{5}" "$LOG"; want "the other service went on without a restart" $?
[ "$(grep -ac "freigegeben: bus-master aus, meldungen aus, flr" "$LOG")" -ge 10 ]; want "every time the device was quiet and reset" $?
grep -aq "INIT-CODE 0" "$LOG"; want "init ended in order" $?
sed '1,/INIT-CODE/d' "$LOG" | grep -aq "zufallsquelle: runde 1"; want "afterwards a good driver takes the device" $?
grep -aqiE "kernel panic|PANIK|AUSNAHME" "$LOG"; want "no kernel stop" "$([ $? != 0 ]; echo $?)"
if [ "$fail" = 0 ]; then echo "INIT-SCHLEIFE: ALLES OK"; else grep -aE "failed |start |exit |zufallsquelle|iommu|refused|SCHLEIFE" "$LOG" | tail -30; echo "INIT-SCHLEIFE: FEHLER"; exit 1; fi
