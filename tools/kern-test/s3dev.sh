#!/usr/bin/env bash
# Developer loop on a real machine running Ultar (server3): build the kernel here, write it into the
# running slot over SSH and restart straight into it (BootNext = BootCurrent) – no other system in
# between, about a minute per round.
#
#   s3dev.sh [check command ...]      e.g.  s3dev.sh "grep -a wachhund /proc/ultar/protokoll"
#
# Environment: HOST (192.168.100.70), PORT (2222), KEY (/root/s3ssh/vmkey), NOBUILD=1 (use the last build).
# Needs on the machine: developer SSH on, the file /data/ultar/entwickler/kern-schreiben (this script
# creates it) and a kernel that knows both (from commit "s3dev" on). Safety nets stay: the hardware
# watchdog restarts a hanging kernel, and the firmware then starts its first boot entry.
# Since SECURITY-AUDIT S-03 (plan 5.1) an SSH session is user 851 without kernel rights: it can neither
# create kern-schreiben in the folder of 850, write the kernel partition nor restart the machine, so this
# loop stops at its first write. Write the kernel at the machine's console or through a signed update.
set -uo pipefail
cd "$(dirname "$0")/../.."
HOST=${HOST:-192.168.100.70}; PORT=${PORT:-2222}; KEY=${KEY:-/root/s3ssh/vmkey}
S="ssh -p $PORT -i $KEY -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5 root@$HOST"
EFI=kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi
NU=kernel/ultar-kern/user/neustart-ultar
t0=$(date +%s); say() { echo "[$(( $(date +%s) - t0 ))s] $*"; }
if [ -z "${NOBUILD:-}" ]; then
  [ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
  bash scripts/build-kern.sh > /tmp/s3dev.build 2>&1 || { tail -20 /tmp/s3dev.build; exit 1; }
fi
[ -x "$NU" ] || make -s -C kernel/ultar-kern/user neustart-ultar || exit 1
if false; then :
fi
[ -f "$EFI" ] && [ -x "$NU" ] || { echo "S3DEV: FEHLER (no kernel or neustart-ultar built)"; exit 1; }
size=$(stat -c %s "$EFI"); sum=$(sha256sum "$EFI" | cut -c1-12)
say "kernel $sum ($size bytes)"
$S true || { echo "S3DEV: FEHLER ($HOST:$PORT not reachable)"; exit 1; }
$S "mkdir -p /data/ultar/entwickler && : > /data/ultar/entwickler/kern-schreiben && cat > /tmp/neustart-ultar && chmod 755 /tmp/neustart-ultar" < "$NU" \
  || { echo "S3DEV: FEHLER (preparing the machine)"; exit 1; }
$S "cat > /dev/ultar/part/ultar-kernel-a && sync" < "$EFI" || { echo "S3DEV: FEHLER (writing the kernel partition refused)"; exit 1; }
back=$($S "head -c $size /dev/ultar/part/ultar-kernel-a | sha256sum" | cut -c1-12)
[ "$back" = "$sum" ] || { echo "S3DEV: FEHLER (read back $back, expected $sum)"; exit 1; }
say "written and read back"
$S "/tmp/neustart-ultar" > /dev/null 2>&1 &
for _ in $(seq 1 30); do sleep 1; $S true 2>/dev/null || break; done
say "restarting"
up=""
for _ in $(seq 1 120); do sleep 2; if $S true 2>/dev/null; then up=1; break; fi; done
[ -n "$up" ] || { echo "S3DEV: FEHLER (no SSH after the restart – watchdog/firmware will bring up the first boot entry)"; exit 1; }
say "SSH up again"
$S "cat /proc/uptime; grep -a 'Ultar-Kern 0' /proc/ultar/protokoll | head -1"
for c in "$@"; do echo "\$ $c"; $S "$c"; done
say "S3DEV: OK"
