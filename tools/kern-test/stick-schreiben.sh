#!/usr/bin/env bash
# Removable drives written by the Ultar kernel (OFFEN-PLAN 9.10c, 9.9d): boots the kernel with three USB
# sticks (QEMU `usb-storage` behind `qemu-xhci`, the kernel's own driver names them usb<n>): FAT32 (mkfs.fat),
# exFAT (mkfs.exfat) and ext4 (mkfs.ext4). They must be mounted writable below /media ("rw" in
# /proc/mounts); on each a program writes a small file, a folder in a folder, a 3 MiB file of random bytes
# (its MD5 sum printed in the machine), reads a large file while it is removed and replaced, renames files (a large one by
# its name alone, also while it grows), a folder, a folder with sockets in it (they lie in the kernel's memory and go along)
# and removes a file. On the host:
# fsck.fat -n, fsck.exfat -n and e2fsck -fn find nothing, and the files read back (mounted read-only,
# MD5 byte for byte).
# Then the hard stop: a second boot writes files of 4 MiB to all three in turn, renames each, and QEMU is killed in the
# middle of the fourth round. A third boot mounts them again (FAT and exFAT: marked dirty, repaired at the
# mount, "repaired" in the log); afterwards fsck finds nothing, the files of the first boot are there and the renamed whole.
# Needs: root (loop mounts), mkfs.fat, mkfs.exfat, mkfs.ext4, fsck.fat, fsck.exfat, e2fsck, python3, the
# image from `IMG=1 scripts/build-kern.sh`. Verdict line: STICK-SCHREIBEN: ALLES OK.
set -uo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${STICK_LOG:-out/stick-schreiben.log}"
T="$(mktemp -d)"; mkdir -p "$T/m"; trap 'umount "$T/m" 2>/dev/null; rm -rf "$T"' EXIT
mkdir -p "$(dirname "$LOG")"
truncate -s 400M "$T/fat.img" "$T/exfat.img" "$T/ext4.img"
mkfs.fat -F 32 -n FATSTICK "$T/fat.img" >/dev/null
mkfs.exfat -L EXSTICK "$T/exfat.img" >/dev/null
mkfs.ext4 -q -F -O ^metadata_csum_seed,^orphan_file -L EXTSTICK "$T/ext4.img"
USB="-device qemu-xhci,id=xhci"
for k in fat exfat ext4; do USB="$USB -drive file=$T/$k.img,if=none,id=s$k,format=raw -device usb-storage,bus=xhci.0,drive=s$k"; done
boot() { # log, until (empty: to the end), command
  # with UNTIL qtest waits for that text after the first command: the writing command alone
  if [ -n "$2" ]; then
    UNTIL="$2" QARGS="$USB" SMP="${SMP:-2}" MEM=1536 WAIT="${WAIT:-600}" timeout 1200 python3 tools/kern-test/qtest.py "$IMG" \
      "$3" > "$1" 2>&1 || true
  else
    QARGS="$USB" SMP="${SMP:-2}" MEM=1536 WAIT="${WAIT:-600}" timeout 1200 python3 tools/kern-test/qtest.py "$IMG" \
      "cat /proc/mounts" "$3" > "$1" 2>&1 || true
  fi
}
SH1='for d in /media/usb1-0 /media/usb2-0 /media/usb3-0; do echo "ORT $d"; /bin/fdtest zeit-merken "$d" && echo "ZEITEN $d"; /bin/fdtest dosen "$d" && echo "DOSEN $d"; /bin/grossdatei held "$d"; echo "hallo von $d" > "$d/hallo.txt" && mkdir -p "$d/ordner/tief" && echo tief > "$d/ordner/tief/datei.txt" && dd if=/dev/urandom of="$d/gross.bin" bs=65536 count=48 2>/dev/null && echo "SUMME $(md5sum < "$d/gross.bin" | cut -c1-32)" && mv "$d/hallo.txt" "$d/umbenannt.txt" && mv "$d/ordner" "$d/verschoben" && echo weg > "$d/weg.txt" && rm "$d/weg.txt" && dd if=/dev/urandom of="$d/film.bin" bs=1M count=150 2>/dev/null && echo "FILM $(md5sum < "$d/film.bin" | cut -c1-32)" && echo angehaengt >> "$d/film.bin" && mv "$d/film.bin" "$d/der ganze film.bin" && sync && ls "$d" && echo "GESCHRIEBEN $d"; done; echo FERTIG'
boot "$LOG.1" "" "/bin/busybox sh -c '$SH1'"
fail=0
check() { grep -aq -- "$1" "$3" || { echo "FAIL  $2"; fail=1; }; }
[ "$(grep -ac ' /media/usb[0-9-]* \(vfat\|exfat\|ext4\) rw ' "$LOG.1")" = 3 ] && echo "ok    three sticks mounted writable" || { echo "FAIL  /proc/mounts does not list three writable sticks"; grep -a "/media/" "$LOG.1" | head; fail=1; }
[ "$(grep -ac '^GESCHRIEBEN ' "$LOG.1")" = 3 ] && echo "ok    written on all three" || { echo "FAIL  writing on the sticks"; grep -a "ORT\|GESCHRIEBEN\|Read-only\|error\|Fehler" "$LOG.1" | head -20; fail=1; }
[ "$(grep -ac 'GROSSDATEI: GEHALTEN OK' "$LOG.1")" = 3 ] && echo "ok    a large file removed or replaced while it is read stays what the reader opened, on all three" || { echo "FAIL  large files held open (removed, replaced, fstat)"; grep -a "GROSSDATEI: FAIL" "$LOG.1" || grep -a "GROSSDATEI" "$LOG.1" | tail -15; fail=1; }
[ "$(grep -ac '^ZEITEN ' "$LOG.1")" = 3 ] && echo "ok    files and folders were given times, also by an app, on all three" || { echo "FAIL  giving times on the sticks"; grep -a "ORT\|FEHLER" "$LOG.1" | head -20; fail=1; }
[ "$(grep -ac '^DOSEN ' "$LOG.1")" = 3 ] && echo "ok    a folder with sockets in it was renamed with them, on all three" || { echo "FAIL  renaming a folder with sockets on the sticks"; grep -a "ORT\|FEHLER" "$LOG.1" | head -20; fail=1; }
fstype() { case $1 in fat) echo vfat ;; *) echo "$1" ;; esac; }
fsck_all() { # what
  fsck.fat -n "$T/fat.img" > "$T/f1" 2>&1 && echo "ok    fsck.fat -n $1" || { echo "FAIL  fsck.fat -n $1"; tail -8 "$T/f1"; fail=1; }
  fsck.exfat -n "$T/exfat.img" > "$T/f2" 2>&1 && echo "ok    fsck.exfat -n $1" || { echo "FAIL  fsck.exfat -n $1"; tail -8 "$T/f2"; fail=1; }
  e2fsck -y -E journal_only "$T/ext4.img" >/dev/null 2>&1 || true   # its journal first, as at every mount (7.35 a)
  e2fsck -fn "$T/ext4.img" > "$T/f3" 2>&1 && echo "ok    e2fsck -fn $1" || { echo "FAIL  e2fsck -fn $1"; tail -8 "$T/f3"; fail=1; }
}
fsck_all "after writing"
sums="$(grep -a '^SUMME ' "$LOG.1" | cut -d' ' -f2)"
# 150 MiB: more than the kernel holds of a file in memory here (64 MiB) - written piece by piece, then grown
films="$(grep -a '^FILM ' "$LOG.1" | cut -d' ' -f2)"
for k in fat exfat ext4; do
  mount -t "$(fstype $k)" -o loop,ro "$T/$k.img" "$T/m" || { echo "FAIL  mount $k on the host"; fail=1; continue; }
  ok=1
  [ -f "$T/m/umbenannt.txt" ] && grep -q "hallo von /media/usb" "$T/m/umbenannt.txt" || ok=0
  [ "$(cat "$T/m/verschoben/tief/datei.txt" 2>/dev/null)" = tief ] || ok=0
  [ ! -e "$T/m/hallo.txt" ] && [ ! -e "$T/m/weg.txt" ] && [ ! -e "$T/m/ordner" ] || ok=0
  echo "$sums" | grep -q "$(md5sum < "$T/m/gross.bin" | cut -c1-32)" || ok=0
  film="$T/m/der ganze film.bin"; [ ! -e "$T/m/film.bin" ] || ok=0
  echo "$films" | grep -q "$(head -c 157286400 "$film" | md5sum | cut -c1-32)" || ok=0
  [ "$(tail -c +157286401 "$film")" = angehaengt ] || ok=0
  # as Linux reads it: FAT has steps of 2 s
  [ "$(stat -c %Y "$T/m/zeit-datei")" = 1299215168 ] && [ $(($(stat -c %Y "$T/m/zeit-ordner") / 2)) = 649607583 ] || { echo "FAIL  $k: the times on the host"; stat -c "%n %Y %y" "$T/m"/zeit-*; ok=0; }
  umount "$T/m"
  [ $ok = 1 ] && echo "ok    $k: files, folders, times, renames, removal, the 3 MiB file and the 150 MiB one read back on the host" || { echo "FAIL  $k: content on the host"; fail=1; }
done
# the hard stop in the middle of writing
SH2='i=0; while :; do for d in /media/usb1-0 /media/usb2-0 /media/usb3-0; do dd if=/dev/urandom of="$d/stop-$i.bin" bs=65536 count=64 2>/dev/null; mv "$d/stop-$i.bin" "$d/fertig-$i.bin"; done; echo "RUNDE $i"; i=$((i+1)); done'
boot "$LOG.2" "RUNDE 2" "/bin/busybox sh -c '$SH2'"
check "RUNDE 2" "the second boot did not write (no hard stop in the middle)" "$LOG.2"
dirty=0
fsck.fat -n "$T/fat.img" >/dev/null 2>&1 || dirty=$((dirty+1))
fsck.exfat -n "$T/exfat.img" >/dev/null 2>&1 || dirty=$((dirty+1))
echo "note  after the hard stop $dirty of the FAT/exFAT sticks were not clean (the mount repairs them)"
boot "$LOG.3" "" "/bin/busybox sh -c 'for d in /media/usb1-0 /media/usb2-0 /media/usb3-0; do ls \$d >/dev/null && echo DA \$d; /bin/fdtest zeit-pruefen \$d; done; echo FERTIG'"
[ "$(grep -ac '^DA ' "$LOG.3")" = 3 ] && echo "ok    all three mounted again" || { echo "FAIL  mounting after the hard stop"; fail=1; }
[ "$(grep -ac 'FDTEST: ALLES OK' "$LOG.3")" = 3 ] && echo "ok    the times are there after the hard stop: $(grep -a '^ZEIT' "$LOG.3" | tr -d '\r' | tr '\n' ' ')" || { echo "FAIL  the times after the hard stop"; grep -a "ZEIT\|FEHLER" "$LOG.3" | head; fail=1; }
[ "$dirty" = 0 ] || [ "$(grep -ac 'writable, repaired' "$LOG.3")" -ge "$dirty" ] && echo "ok    the dirty sticks were repaired at the mount" || { echo "FAIL  no repair at the mount"; grep -a "\[fs\]" "$LOG.3"; fail=1; }
fsck_all "after the hard stop and the next mount"
for k in fat exfat ext4; do
  mount -t "$(fstype $k)" -o loop,ro "$T/$k.img" "$T/m" || { echo "FAIL  mount $k on the host"; fail=1; continue; }
  [ "$(cat "$T/m/verschoben/tief/datei.txt" 2>/dev/null)" = tief ] && echo "ok    $k: the first boot's files are still there" || { echo "FAIL  $k: files of the first boot lost"; fail=1; }
  # a name is given when the file is whole, and a stop in the middle of that leaves the old one or the new one
  n="$(find "$T/m" -maxdepth 1 -name 'fertig-*' | wc -l)"; half="$(find "$T/m" -maxdepth 1 -name 'fertig-*' ! -size 8192 | wc -l)"
  least=3; [ $k = ext4 ] && least=1   # (its journal reaches the disk a little later, the last ones have their old names)
  [ "$n" -ge $least ] && [ "$half" = 0 ] && echo "ok    $k: $n renamed files, every one whole" || { echo "FAIL  $k: $half of $n renamed files are not whole"; ls -la "$T/m"; fail=1; }
  umount "$T/m"
done
if cat "$LOG.1" "$LOG.2" "$LOG.3" | grep -aqiE "kernel panic|PANIK"; then echo "FAIL  kernel panic"; fail=1; fi
[ $fail = 0 ] && echo "STICK-SCHREIBEN: ALLES OK" || echo "STICK-SCHREIBEN: FEHLER (logs: $LOG.1 .2 .3)"
exit $fail
