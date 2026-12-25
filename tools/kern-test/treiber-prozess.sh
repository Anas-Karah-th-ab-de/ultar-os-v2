#!/usr/bin/env bash
# Drivers as processes, class by class, under the service manager as PID 1 (OFFEN-PLAN 7.24, rule
# drivers/kernel/ringe/src/prozess.rs, docs/integration/pci-griff.md): the switch \ultar\treiberprozess names the
# classes `ton zufall usb`; QEMU has an HDA card, virtio-rng, xHCI and an e1000e (a process by default).
#  - ton: its service works, then its process is killed for good: told once, the kernel never takes the card (whoever
#    can crash a driver from outside must not bring its device into ring 0);
#  - zufall: its process dies at every start (DMA faults): after a minute the kernel's driver has the device;
#  - e1000e: no service is there: the same;
#  - usb: its service works to the end.
# START=1 prints when each process had its device, against the start of the service manager and of the kernel.
# IMG=<start image of a test kernel>, TREIBER_BIN=<dir with the static programs> (else built).
# Verdict: TREIBER-PROZESS: ALLES OK. Log: $OUT (default out/treiber-prozess.log).
set -uo pipefail
cd "$(dirname "$0")/../.."
W=$(mktemp -d "${TMPDIR:-/tmp}/treiber-prozess.XXXXXX"); trap 'rm -rf "$W"' EXIT
LOG="${OUT:-out/treiber-prozess.log}"; mkdir -p "$(dirname "$LOG")"
PROGS="ultar-init ultar-tontreiber ultar-usbtreiber ultar-zufallsquelle"
if [ -z "${TREIBER_BIN:-}" ]; then
  # shellcheck disable=SC2046
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked --target x86_64-unknown-linux-gnu $(printf -- '-p %s ' $PROGS) \
    || { echo "TREIBER-PROZESS: FEHLER (build)"; exit 1; }
  TREIBER_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
cp "${IMG:-out/ultar-kern-esp.img}" "$W/esp.img"
mdel -i "$W/esp.img" ::/bin/ultar-compositor ::/bin/ultar-compositor-testclient 2>/dev/null || true
mmd -i "$W/esp.img" ::/ultar ::/etc ::/etc/ultar ::/dienste 2>/dev/null
printf 'ton zufall usb\n' > "$W/treiberprozess"
printf 'shutdown_grace_ms = 3000\nservice_dirs = ["/dienste"]\nlauncher = "/bin/ultar-init"\n' > "$W/init.toml"
mkdir "$W/d"
# the shipped service files (their rights, windows and users); only where the program lies is the test's
for s in tontreiber usbtreiber zufallsquelle; do sed 's#^exec = "/usr/bin/#exec = "/bin/#' "rootfs/etc/ultar/services/$s.toml" > "$W/d/$s.toml"; done
sed -i 's/^restart = .*/restart = "never"/' "$W/d/tontreiber.toml"
sed -i '1i args = ["--dma-fehler", "2000"]' "$W/d/zufallsquelle.toml"
cat > "$W/d/pruefer.toml" <<'T'
exec = "/bin/busybox"
args = ["sh", "-c", "/bin/busybox sleep 140; /bin/busybox cat /proc/ultar/pci-griffe /sys/kernel/ultar/devices > /dev/console; echo PRUEFER-ENDE > /dev/console"]
restart = "never"
T
mcopy -o -i "$W/esp.img" "$W/treiberprozess" ::/ultar/ && mcopy -o -i "$W/esp.img" "$W/init.toml" ::/etc/ultar/ \
  && mcopy -o -i "$W/esp.img" "$W"/d/*.toml ::/dienste/ && for p in $PROGS; do mcopy -o -i "$W/esp.img" "$TREIBER_BIN/$p" ::/bin/ || exit 1; done \
  || { echo "TREIBER-PROZESS: FEHLER (image)"; exit 1; }
RP="-device pcie-root-port,bus=pcie.0"
MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
  DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" SMP="${SMP:-2}" WAIT="${WAIT:-260}" \
  QARGS="$RP,id=rp1,chassis=1 -device virtio-rng-pci,bus=rp1,disable-legacy=on,iommu_platform=on $RP,id=rp2,chassis=2 -device e1000e,bus=rp2 \
 $RP,id=rp3,chassis=3 -device qemu-xhci,bus=rp3 -audiodev none,id=snd -device intel-hda -device hda-duplex,audiodev=snd" \
  timeout 600 python3 tools/kern-test/qtest.py "$W/esp.img" "testfehler in 60000 geraet 8086:2668 toetet" \
  "@init /bin/ultar-init" "?PRUEFER-ENDE" > "$LOG" 2>&1
fail=0
want() { # <what> <condition as exit code>
  if [ "$2" = 0 ]; then echo "ok    treiber-prozess: $1"; else echo "FAIL  treiber-prozess: $1"; fail=1; fi
}
has() { grep -aqE -- "$1" "$LOG"; }
name() { grep -aoE "pci 0000:[0-9a-f:.]+ $1 .*" "$LOG" | tail -1; }
[ "$(grep -acE "(8086:2668|1af4:1044|8086:10d3|1b36:000d) -> benutzermodus" "$LOG")" = 4 ]; want "the switch gives three classes to processes, the e1000e goes there by itself" $?
has "PRUEFER-ENDE"; want "the services ran to the end" $?
has "kein treiberprozess nach 60 s, kerntreiber gen-intel-eth uebernimmt"; want "no service for the e1000e: the kernel took it" $?
name 8086:10d3 | grep -q "gen-intel-eth bound ok"; want "the e1000e works with the kernel's driver" $?
[ "$(grep -acE "exit zufallsquelle pid=[0-9]+ signal=9" "$LOG")" -ge 3 ] && has "kerntreiber virtio-rng uebernimmt"; want "a process that dies every time: the kernel took the device" $?
name 1af4:1044 | grep -q "virtio-rng bound ok"; want "virtio-rng works with the kernel's driver" $?
has "sein treiberprozess ist seit 60 s weg"; want "a driver that worked and is gone: said so" $?
name 8086:2668 | grep -q " benutzermodus " && ! has "kerntreiber gen-hda uebernimmt"; want "and the kernel did not take its device" $?
grep -aqE "^treiberprozess 0000:[0-9a-f:.]+ arbeitet ab [1-9]" "$LOG"; want "the USB driver worked all the time" $?
has "kernel panic|PANIK|AUSNAHME"; want "no kernel stop" "$([ $? != 0 ]; echo $?)"
[ "${START:-0}" = 1 ] && grep -aE "^dienste ab|^treiberprozess 0000|bereit nach" "$LOG" | tr -d '\r' | sed 's/^/      /'
if [ "$fail" = 0 ]; then echo "TREIBER-PROZESS: ALLES OK"; else grep -aE "treiberprozess|\[treiber\]|failed |exit |refused|FEHLER" "$LOG" | tail -40; echo "TREIBER-PROZESS: FEHLER"; exit 1; fi
