#!/usr/bin/env bash
# Sticks that come and go while the system runs (OFFEN-PLAN 9.10d): one is put in after the start and is
# mounted below /media; `umount` takes it away (refused while a file on it is open), `mount` brings it back;
# pulled out while mounted it goes from /proc/mounts, and writing there is an error instead of a file in
# memory; put in again it is a new drive with the files written before. fsck finds nothing on both.
# A third disk is prepared to do harm: the chains of its folders run in a circle; it is read all the same, and soon.
# So are two last sticks (stick_falsch.py): one names blocks of 256 bytes, one a configuration of 4 bytes; they are turned
# away and the system goes on. In a second run with one processor a keyboard of 15 interfaces does not answer: it is waited for
# seconds, not minutes. A hub of 120 ports stops answering: it is left alone. In a third run a stick is put in while a slow one is
# written: it is mounted before the slow one is done, and the machine goes on. In a fourth, the keyboard that does not answer is set up by
# a processor with nothing to do: a program that looks at its sockets all the time does not stand still for it (4.23).
# Needs: mkfs.fat, mkfs.ext4, fsck.fat, e2fsck, mtools, debugfs, python3, the image from
# `IMG=1 scripts/build-kern.sh`.
set -uo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
LOG="${WECHSEL_LOG:-$T/log}"
truncate -s 64M "$T/fat.img" "$T/ext4.img"
mkfs.fat -F 32 -n FATSTICK "$T/fat.img" >/dev/null
mkfs.ext4 -q -F -L EXTSTICK "$T/ext4.img"
truncate -s 64M "$T/kreis.img"; mkfs.fat -F 32 "$T/kreis.img" >/dev/null
echo rund > "$T/rund.txt"; mmd -i "$T/kreis.img" ::/KREIS; mcopy -i "$T/kreis.img" "$T/rund.txt" ::/KREIS/DATEI.TXT
python3 - "$T/kreis.img" <<'PY'
import struct, sys
with open(sys.argv[1], "r+b") as f:
    b = f.read(512)
    reserved, fats, size = struct.unpack("<H", b[14:16])[0], b[16], struct.unpack("<I", b[36:40])[0]
    for n in range(fats):
        for cluster in (2, 3):  # the root folder and KREIS: each is its own successor
            f.seek((reserved + n * size) * 512 + cluster * 4)
            f.write(struct.pack("<I", cluster))
PY
python3 tools/kern-test/stick_falsch.py "$T/falsch" 256 & sticks=$!
python3 tools/kern-test/stick_falsch.py "$T/kurz" 512 4 & sticks="$sticks $!"
python3 tools/kern-test/stick_falsch.py "$T/stumm" hub 120 > "$T/hub" & sticks="$sticks $!"
python3 tools/kern-test/stick_falsch.py "$T/tasten" tastatur 15 > "$T/tastatur" & sticks="$sticks $!"
python3 tools/kern-test/stick_falsch.py "$T/tasten2" tastatur 15 > "$T/tastatur2" & sticks="$sticks $!"
trap 'kill $sticks 2>/dev/null; rm -rf "$T"' EXIT
for _ in {1..50}; do [ -S "$T/falsch" ] && [ -S "$T/kurz" ] && [ -S "$T/stumm" ] && [ -S "$T/tasten" ] && break; sleep 0.1; done
Q="-monitor unix:$T/mon,server,nowait -device qemu-xhci,id=xhci -drive file=$T/kreis.img,if=none,id=k,format=raw -device virtio-blk-pci,drive=k"
Q="$Q -chardev socket,id=falsch,path=$T/falsch -chardev socket,id=kurz,path=$T/kurz"
for k in fat ext4; do Q="$Q -blockdev driver=file,node-name=f$k,filename=$T/$k.img -blockdev driver=raw,node-name=s$k,file=f$k"; done
# the drives are named after their place in the list of disks: found by pattern
cat > "$T/a.sh" <<'EOS'
b=/bin/busybox
d=$($b grep -o "/media/usb[0-9]*-0" /proc/mounts | $b tail -n 1)
echo "ORT $d"
case $1 in
schreiben)
  echo "inhalt $2" > $d/datei.txt && echo "GESCHRIEBEN $2"
  exec 3< $d/datei.txt
  $b umount $d 2>/dev/null && echo "FALSCH: ausgehaengt mit offener datei" || echo "BELEGT $2"
  exec 3<&-
  $b umount $d && echo "AUSGEHAENGT $2"
  $b grep -q " $d " /proc/mounts && echo "FALSCH: noch in /proc/mounts"
  echo x > $d/nachher.txt 2>/dev/null && echo "FALSCH: in den speicher geschrieben" || echo "KEIN-ORT $2"
  $b mount -t vfat none $d && echo "WIEDER $2 $($b cat $d/datei.txt)"
  echo "zweite" > $d/zweite.txt; echo $d > /tmp/ort ;;
weg)
  d=$($b cat /tmp/ort)
  $b grep -q " $d " /proc/mounts && echo "FALSCH: noch in /proc/mounts nach dem abziehen" || echo "WEG $2"
  echo x > $d/verloren.txt 2>/dev/null && echo "FALSCH: nach dem abziehen geschrieben" || echo "FEHLER-STATT-SPEICHER $2" ;;
lesen) echo "DA $2 $($b cat $d/datei.txt) $($b cat $d/zweite.txt)" ;;
kreis) echo "KREIS $($b ls /media/vdb-0/KREIS | $b sort -u) $($b cat /media/vdb-0/KREIS/DATEI.TXT)" ;;
hub)
  t=$($b date +%s)
  for i in 1 2 3 4 5 6 7 8; do $b sleep 1; done
  echo "HUB $(($($b date +%s) - t))" ;;
vorher) $b date +%s > /tmp/vorher ;;
nachher) echo "STUMM $(($($b date +%s) - $($b cat /tmp/vorher)))" ;;
doppelt)
  $b dd if=/dev/zero of=$d/gross bs=1M count=24 conv=fsync 2> /dev/null &
  $b sleep 2; echo "SCHREIBT"
  for i in 1 2 3 4 5 6 7 8 9 10; do $b sleep 1; n=$($b grep -c " /media/usb" /proc/mounts); [ $n = 2 ] && break; done
  $b kill -0 $! && echo "ZU-ZWEIT $n"
  wait; echo "GROSS $($b wc -c < $d/gross) BEIDE-DA" ;;
esac
EOS
cp "$IMG" "$T/esp.img"; mcopy -o -i "$T/esp.img" "$T/a.sh" ::/bin/wechsel.sh
steps=("/bin/busybox sh /bin/wechsel.sh kreis")
for k in fat ext4; do
  steps+=("!device_add usb-storage,id=u$k,bus=xhci.0,drive=s$k" "?nachtraeglich" "/bin/busybox sh /bin/wechsel.sh schreiben $k"
    "/bin/busybox sleep 4" "!device_del u$k" "?abgezogen - ausgehaengt" "/bin/busybox sh /bin/wechsel.sh weg $k")
done
# the first one again: a new disk with the files of before
steps+=("!device_add usb-storage,id=u3,bus=xhci.0,drive=sfat" "?nachtraeglich" "/bin/busybox sh /bin/wechsel.sh lesen fat" "/bin/busybox sleep 4"
  "!device_add usb-redir,id=uf,bus=xhci.0,chardev=falsch" "?Sektoren zu 256 Byte" "/bin/busybox echo STEHT-NOCH"
  "!device_add usb-redir,id=uk,bus=xhci.0,chardev=kurz" "?Konfiguration zu kurz" "/bin/busybox echo STEHT-WEITER")
MONITOR="$T/mon" QARGS="$Q" SMP="${SMP:-2}" MEM=1024 WAIT="${WAIT:-60}" timeout 900 python3 tools/kern-test/qtest.py "$T/esp.img" "${steps[@]}" > "$LOG" 2>&1 || true
HUB="-monitor unix:$T/mon2,server,nowait -device qemu-xhci,id=xhci -chardev socket,id=stumm,path=$T/stumm -chardev socket,id=tasten,path=$T/tasten"
MONITOR="$T/mon2" QARGS="$HUB" SMP=1 MEM=1024 WAIT="${WAIT:-60}" timeout 400 python3 tools/kern-test/qtest.py "$T/esp.img" \
  "/bin/busybox sh /bin/wechsel.sh vorher" "!device_add usb-redir,id=ut,bus=xhci.0,chardev=tasten" "?device attached (Tastatur" \
  "/bin/busybox sh /bin/wechsel.sh nachher" \
  "!device_add usb-redir,id=uh,bus=xhci.0,chardev=stumm" "?Hub mit 120" "/bin/busybox sh /bin/wechsel.sh hub" >> "$LOG" 2>&1 || true
truncate -s 64M "$T/langsam.img" "$T/zweiter.img"
for k in langsam zweiter; do mkfs.fat -F 32 "$T/$k.img" > /dev/null; done
ZWEI="-monitor unix:$T/mon3,server,nowait -device qemu-xhci,id=xhci -drive file=$T/zweiter.img,if=none,id=z,format=raw"
ZWEI="$ZWEI -drive file=$T/langsam.img,if=none,id=l,format=raw,throttling.bps-write=1500000 -device usb-storage,bus=xhci.0,drive=l"
MONITOR="$T/mon3" QARGS="$ZWEI" SMP=4 MEM=1024 WAIT="${WAIT:-60}" timeout 400 python3 tools/kern-test/qtest.py "$T/esp.img" \
  "@/bin/busybox sh /bin/wechsel.sh doppelt" "?SCHREIBT" "!device_add usb-storage,id=u4,bus=xhci.0,drive=z" "?BEIDE-DA" >> "$LOG" 2>&1 || true
FREI="-monitor unix:$T/mon4,server,nowait -device qemu-xhci,id=xhci -chardev socket,id=tasten,path=$T/tasten2"
MONITOR="$T/mon4" QARGS="$FREI" SMP=2 MEM=1024 WAIT="${WAIT:-60}" timeout 400 python3 tools/kern-test/qtest.py "$T/esp.img" \
  "@/bin/weckziel ruckfrei 20" "!device_add usb-redir,id=ut,bus=xhci.0,chardev=tasten" "?device attached (Tastatur" "?RUCKFREI" > "$T/frei" 2>&1 || true
cat "$T/frei" >> "$LOG"
fail=0
want() { grep -aq -- "^$1" "$LOG" && echo "ok    $2" || { echo "FAIL  $2"; fail=1; }; }
for k in fat ext4; do
  want "GESCHRIEBEN $k" "$k: put in after the start, mounted and written"
  want "BELEGT $k" "$k: umount refused while a file is open"
  want "AUSGEHAENGT $k" "$k: umount"
  want "KEIN-ORT $k" "$k: no file in memory where the drive was"
  want "WIEDER $k inhalt $k" "$k: mounted again with its file"
  want "WEG $k" "$k: pulled out, gone from /proc/mounts"
  want "FEHLER-STATT-SPEICHER $k" "$k: writing after that is an error"
done
want "DA fat inhalt fat zweite" "put in again: its files are there"
want "KREIS DATEI.TXT rund" "folders whose chains run in a circle are read, once"
want ".*Sektoren zu 256 Byte" "a stick with blocks of 256 bytes is turned away"
want "STEHT-NOCH" "the system goes on after it"
want ".*Konfiguration zu kurz" "a stick with a configuration of 4 bytes is turned away"
want "STEHT-WEITER" "the system goes on after that one"
want "HUB [0-9]" "a hub that does not answer is given up, the system goes on"
# (else a device that answers later than the driver waits writes into memory that is somebody else's by then)
n=$(grep -c ZURUECKGENOMMEN "$T/hub")
[ "$n" -ge 3 ] && echo "ok    a request without an answer is taken back" || { echo "FAIL  a request without an answer is taken back ($n)"; fail=1; }
want "HUB \([89]\|1[0-5]\)[^0-9]*$" "afterwards it is asked only now and then: eight seconds take $(grep -aoP '^HUB \K[0-9]+' "$LOG")"
want "STUMM \(1\?[0-9]\|2[0-5]\)[^0-9]*$" "a keyboard of 15 interfaces that does not answer keeps the first processor seconds ($(grep -aoP '^STUMM \K[0-9]+' "$LOG"))"
want "ZU-ZWEIT 2" "a stick that is put in while a slow one is written is mounted before that one is done"
want "GROSS 25165824 BEIDE-DA" "the slow one is written to its end meanwhile"
n=$(sed '/RUCKFREI/q' "$T/frei" | grep -ac "device attached (Tastatur") ms=$(grep -aoP 'WECKZIEL: \K[0-9]+(?= ms am laengsten)' "$T/frei")
[ "$n" = 1 ] && [ "${ms:-99999}" -lt 2000 ] && echo "ok    a program that looks at its sockets does not set it up (longest look ${ms} ms)" \
  || { echo "FAIL  a program that looks at its sockets does not set it up (longest look ${ms:-?} ms, $n set up)"; fail=1; }
grep -aq "FALSCH" "$LOG" && { echo "FAIL  $(grep -a FALSCH "$LOG" | head -3)"; fail=1; }
fsck.fat -n "$T/fat.img" > "$T/f1" 2>&1 && echo "ok    fsck.fat -n" || { echo "FAIL  fsck.fat -n"; tail -5 "$T/f1"; fail=1; }
# (no journal replay first: after a quiet moment the kernel has emptied it)
e2fsck -fn "$T/ext4.img" > "$T/f2" 2>&1 && echo "ok    e2fsck -fn" || { echo "FAIL  e2fsck -fn"; tail -5 "$T/f2"; fail=1; }
[ "$(debugfs -R 'cat /zweite.txt' "$T/ext4.img" 2>/dev/null)" = zweite ] || { echo "FAIL  the ext4 stick's file on the host"; fail=1; }
grep -aqiE "kernel panic|PANIK" "$LOG" && { echo "FAIL  kernel panic"; fail=1; }
[ $fail = 0 ] && echo "STICK-WECHSEL: ALLES OK" || { echo "--- log (end) ---"; tail -60 "$LOG"; }
exit $fail
