#!/usr/bin/env bash
# The desktop session at rest, measured: starts the session like desktop-e2e.sh (16 processors, KVM),
# unlocks it, and lets a script inside the machine print /proc/stat, /proc/ultar/gruppen,
# /proc/ultar/rechenzeit and /proc/ultar/zeitplan every 20 s. leerlauf-auswertung.py turns two
# samples of the quiet desktop into rates per second (idle share, wake-ups, system calls, kernel
# time of ultar-busd and ultar-logd, events by source).
#   IMG=<esp image> DESK_BIN=<dir with the static session programs> LOG=<file> tools/kern-test/leerlauf-mess.sh
# Sample i is taken (i+1)*20 s after the start; the desktop is unlocked before sample 4. After sample 7
# `/bin/weckziel stoerer` runs for 75 s: 2000 events a second on an object nobody waits for (what a
# sound stream, a Bluetooth controller or network traffic are on a real machine).
# Environment: SMP (16), MEM (2048), SAMPLES (12), NOISE_HZ (1000, 0: none), EXTRA=<files> programs
# copied to /bin/ and EXTRA_CMD=<lines> run after the last sample (load tests beside the session).
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
DESK_BIN="${DESK_BIN:-${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release}"
LOG="${LOG:-/tmp/leerlauf-mess.log}"
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
truncate -s 512M "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mkdir -p "$WORK/content"; mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"
mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
for b in ultar-init ultar-busd ultar-logd ultar-devd-seat ultar-authd ultar-compositor ultar-lock \
         ultar-sysdialog ultar-desktop examples/desktoptest ${EXTRA:-}; do
  src="$b"; [ -f "$src" ] || src="$DESK_BIN/$b"
  cp "$src" "$WORK/$(basename "$b")"; strip "$WORK/$(basename "$b")" 2>/dev/null || true
  mcopy -o -i "$WORK/esp.img" "$WORK/$(basename "$b")" ::/bin/
done
cat > "$WORK/leerlauf.sh" <<SCRIPT
/bin/desktoptest --bin /bin --work /tmp/dt --group-root /sys/fs/cgroup --hold 3000 &
i=0
while [ \$i -lt ${SAMPLES:-12} ]; do
  if [ \$i -eq 8 ] && [ ${NOISE_HZ:-1000} -gt 0 ]; then /bin/weckziel stoerer ${NOISE_HZ:-1000} 75 & fi
  /bin/busybox sleep 20
  echo "MESS-ANFANG \$i"
  /bin/busybox cat /proc/uptime /proc/stat /proc/ultar/gruppen /proc/ultar/rechenzeit /proc/ultar/zeitplan
  echo "MESS-SCHLUSS \$i"
  i=\$((i+1))
done
${EXTRA_CMD:-}
echo "MESS-ANFANG nach"
/bin/busybox cat /proc/uptime /proc/stat /proc/ultar/gruppen /proc/ultar/rechenzeit /proc/ultar/zeitplan
echo "MESS-SCHLUSS nach"
echo MESS-ENDE
SCRIPT
mcopy -o -i "$WORK/esp.img" "$WORK/leerlauf.sh" ::/bin/leerlauf.sh
COMMAND="/bin/busybox sh /bin/leerlauf.sh" AFTER="MESS-ENDE" AFTER_WAIT="${AFTER_WAIT:-600}" \
SMP="${SMP:-16}" MEM="${MEM:-2048}" ACCEL=kvm timeout 1800 python3 tools/kern-test/desktop-qemu.py "$WORK/esp.img" "$WORK/shot" \
  > "$LOG" 2>&1 || true
grep -a "^DESKTOP: \|MESS-ENDE" "$LOG" | tr -d '\r' | tail -3
