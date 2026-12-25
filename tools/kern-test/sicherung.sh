#!/usr/bin/env bash
# The backup app's work on real drives of the Ultar kernel (OFFEN-PLAN 11.23 b, apps/ultar-backup): two USB sticks (QEMU
# `usb-storage` behind `qemu-xhci`), FAT32 and exFAT, mounted by the kernel below /media. The program sicherungstest does with the
# app's own code on each: a backup, a second version, the first one brought back byte for byte, everything checked, a flipped byte
# noticed, and for all of it no more than seven times the backup read (a hundred times on CI, 25.12.2026: every piece opened its
# file anew). Then the hard stop: on two fresh sticks one version after the other, QEMU is killed in the middle of the fourth;
# on the next boot the passphrase opens both, every version that was told is there and whole, and the next run goes through.
# IMG=<esp image> to use a built kernel image; GATE_BIN=<folder> (vorbau.sh programme). Verdict line: SICHERUNG: ALLES OK
# Needs: mkfs.vfat, mkfs.exfat, fsck.fat, fsck.exfat, mtools, python3, QEMU.
set -euo pipefail
cd "$(dirname "$0")/../.."
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
fail() { echo "FAIL  SICHERUNG: $1"; [ -z "${2:-}" ] || grep -aE "SICHERUNG|ultar-backup:|\[fs\]|\[usb-disk\]|PANIK|panic|usb-storage" "$2" | tail -40; exit 1; }
IMG=${IMG:-out/ultar-kern-esp.img}
[ -f "$IMG" ] || IMG=1 bash scripts/build-kern.sh >/dev/null
source tools/kern-test/gate-bin.sh
# where the kernel tells what a program read from drives and how its memory lies (the program names no path of its own)
ZAEHLER="export ULTAR_READ_COUNTER=/proc/self/io ULTAR_KERNEL_MEMORY=/proc/ultar/gruppen;"
gate_bin SICHERUNG "${CARGO_TARGET_DIR:-target}" -p ultar-backup --example sicherungstest
truncate -s 256M "$W/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$W/esp.img" >/dev/null
mkdir "$W/inhalt"; mcopy -s -n -i "$IMG" "::/*" "$W/inhalt/"; mcopy -s -i "$W/esp.img" "$W/inhalt"/* ::/
cp "$BIN/examples/sicherungstest" "$W/"; strip "$W/sicherungstest" 2>/dev/null || true; mcopy -o -i "$W/esp.img" "$W/sicherungstest" ::/bin/

sticks() { # two fresh ones
  rm -f "$W/fat.img" "$W/exfat.img"; truncate -s 400M "$W/fat.img" "$W/exfat.img"
  mkfs.vfat -F 32 -n FATSTICK "$W/fat.img" >/dev/null; mkfs.exfat -L EXSTICK "$W/exfat.img" >/dev/null
}
lauf() { # <log> <until, or empty: to the end> <command>
  local usb="-device qemu-xhci,id=xhci" k
  for k in fat exfat; do usb="$usb -drive file=$W/$k.img,if=none,id=s$k,format=raw -device usb-storage,bus=xhci.0,drive=s$k"; done
  # with UNTIL qtest waits for that text after the first command
  env ${2:+UNTIL="$2"} QARGS="$usb" SMP="${SMP:-2}" MEM="${MEM:-2048}" WAIT="${WAIT:-900}" timeout 1500 \
    python3 tools/kern-test/qtest.py "$W/esp.img" "$3" >"$1" 2>&1 || true
  ! grep -aqE "kernel panic|PANIK" "$1" || fail "kernel panic" "$1"
  ! grep -aq "SICHERUNG: FAIL" "$1" || fail "${1##*/}" "$1"
}
rein() { # the file systems are whole
  fsck.fat -n "$W/fat.img" >"$W/f1" 2>&1 || { tail -5 "$W/f1"; fail "fsck.fat $1"; }
  fsck.exfat -n "$W/exfat.img" >"$W/f2" 2>&1 || { tail -5 "$W/f2"; fail "fsck.exfat $1"; }
}
beide() { # <what> <arguments after the working folder>: the program on both sticks
  echo "/bin/busybox sh -c '$ZAEHLER /bin/sicherungstest $1 /media/usb1-0 /tmp/s1 $2; /bin/sicherungstest $1 /media/usb2-0 /tmp/s2 ${3:-$2}; echo FERTIG'"
}

sticks
lauf "$W/alles.log" "" "$(beide alles "")"
[ "$(grep -ac "^SICHERUNG: OK 203" "$W/alles.log")" = 2 ] || fail "not both sticks" "$W/alles.log"
rein "after the backup"
gelesen=$(grep -a "^SICHERUNG: .* MB read" "$W/alles.log" | sed 's/^SICHERUNG: //' | paste -sd, | sed 's/,/, /g')
bewegt=$(awk '/^\[usb-disk\]/ { for (i = 2; i <= NF; i++) if ($i == "KiB,") k += $(i - 1) } END { print int(k / 1024) }' "$W/alles.log")
echo "ok    SICHERUNG: two versions, the way back and the check on FAT32 and exFAT; a flipped byte is noticed ($gelesen; the usb-disk lines tell $bewegt MB)"

# the hard stop, in the middle of the fourth version of whichever stick is slower
sticks
lauf "$W/stopp.log" "FASSUNG 4" "/bin/busybox sh -c '$ZAEHLER /bin/sicherungstest immerzu /media/usb1-0 /tmp/s1 | /bin/busybox sed s/^/FAT-/ & /bin/sicherungstest immerzu /media/usb2-0 /tmp/s2 | /bin/busybox sed s/^/EXFAT-/'"
zahl() { grep -ac "^$1-SICHERUNG: FASSUNG" "$W/stopp.log" || true; }
fat=$(zahl FAT) exfat=$(zahl EXFAT)
[ "$fat" -ge 1 ] && [ "$exfat" -ge 1 ] || fail "nothing was written before the stop" "$W/stopp.log"
lauf "$W/danach.log" "" "$(beide danach "$fat" "$exfat")"
[ "$(grep -ac "^SICHERUNG: DANACH OK" "$W/danach.log")" = 2 ] || fail "after the hard stop" "$W/danach.log"
rein "after the hard stop"
echo "ok    SICHERUNG: ALLES OK (after a hard stop with $fat and $exfat versions every one is there and whole, and the next run goes through; QEMU, USB sticks)"
