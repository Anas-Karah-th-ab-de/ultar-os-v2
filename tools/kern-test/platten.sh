#!/usr/bin/env bash
# Whole disks and encrypted drives on the Ultar kernel (OFFEN-PLAN 9.9a, 9.9b, 9.9c, 9.13). The drive service's own
# code (`system/services/ultar-volumed/examples/platten.rs`, as its user 828) works on a built-in NVMe disk, a built-in
# ATA disk and a USB stick – all image files of this script, all empty at first:
#  1. a new table, partitions with ext4, exFAT and FAT32, a file by a person on each, one enlarged with its files,
#     one renamed, one deleted; the disk the system runs from is refused, a disk with an open file is left as it is;
#     the stick gets an encrypted partition that is open at once and takes a file;
#  2. after a restart: the partition is still written, the same one without this system's mark is only read; the stick
#     opens with its password alone; the NVMe disk erases itself (Format), the ATA disk is overwritten;
#  3. the script a person runs on a device, geraet-laufwerke.sh, with the stick that carries its marker (on it a partition
#     cryptsetup encrypted with its own defaults, where it is there) – beside it one without, which stays as it is.
# On the host: sgdisk -v, e2fsck, fsck.exfat, fsck.fat, debugfs, cryptsetup (each where it is there), and the bytes.
# Needs: qemu, OVMF, mtools, python3, the image from `IMG=1 scripts/build-kern.sh`. PLATTEN=<static example `platten`>:
# not built here. Writes only below a folder of its own.
set -uo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
T="$(mktemp -d "${TMPDIR:-/tmp}/platten-XXXXXX")"; trap 'rm -rf "$T"' EXIT
LOG="${PLATTEN_LOG:-$T/log}"
WORT="Sommer-in-Aleppo"
fail=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; fail=1; }
if [ -z "${PLATTEN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-volumed --example platten \
    --target x86_64-unknown-linux-gnu || { bad "PLATTEN (build)"; exit 1; }
  PLATTEN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release/examples/platten"
fi
truncate -s 1G "$T/nvme.img"; truncate -s 96M "$T/ata.img"; truncate -s 512M "$T/stick.img"
cat > "$T/kopf.sh" <<'EOS'
b=/bin/busybox; p=/bin/platten
nach() { $b sed -n "s/^platte \($1[^ ]*\) .*/\1/p" /sys/kernel/ultar/platten | $b head -n 1; }
n=$(nach nvme); u=$(nach usb); s=$($b sed -n 's/^platte \([^ ]*\) .* system$/\1/p' /sys/kernel/ultar/platten | $b head -n 1)
a=$($b sed -n 's/^platte \([^ ]*\) .* fest frei$/\1/p' /sys/kernel/ultar/platten | $b grep -v nvme | $b head -n 1)
zeit() { # <folder>: whether its time follows an entry made, renamed and removed (3.27, "Files" looks at it)
  local d="$1/zeit" a r= t n
  $b mkdir "$d"; a=$($b stat -c %Y "$d")
  for t in "touch $d/x" "mv $d/x $d/y" "mkdir $d/z" "rm $d/y"; do
    $b sleep 1; $b $t; n=$($b stat -c %Y "$d"); [ "$n" -gt "$a" ] && r="$r ja" || r="$r nein"; a=$n
  done
  $b rm -r "$d"; echo "ORDNERZEIT $1$r"
}
$b cat /sys/kernel/ultar/platten
EOS
cat "$T/kopf.sh" - > "$T/eins.sh" <<EOS
\$p liste
\$p tabelle \$s
\$p tabelle \$n
\$p anlegen \$n 1 128 ext4 Bilder
\$p anlegen \$n 400 64 exfat Reise
\$p anlegen \$n 500 64 fat32 ALT
\$b grep /media/ /proc/mounts
\$p person /media/\$n-2048 eins
\$p person /media/\$n-819200 zwei
\$p person /media/\$n-1024000 drei
for d in /media/\$n-2048 /media/\$n-819200 /media/\$n-1024000 /tmp; do zeit \$d; done
\$p wachsen \$n 1 399
\$p umbenennen \$n 400 Urlaub
\$p weg \$n 500
\$p liste
exec 3< /media/\$n-2048/person.txt
\$p umbenennen \$n 1 Offen
exec 3<&-
\$p person /media/\$n-2048 vier
\$p tabelle \$u
\$p anlegen \$u 1 256 ext4 Geheim $WORT
\$p person /media/\$u-2048 fuenf
\$b grep /media/ /proc/mounts
\$b sync
echo EINS FERTIG
EOS
cat "$T/kopf.sh" - > "$T/zwei.sh" <<EOS
\$p liste
\$b grep /media/ /proc/mounts
\$p person /media/\$n-2048 sechs
\$p person /media/\$n-819200 acht
\$p entsperren \$u-2048 falsch
\$p entsperren \$u-2048 $WORT
\$b cat /media/\$u-2048/person.txt; echo
\$p person /media/\$u-2048 sieben
\$p loeschen \$n bloecke
\$p loeschen \$a ueberschreiben
\$p loeschen \$a bloecke
\$p liste
\$b sync
echo ZWEI FERTIG
EOS
cat > "$T/drei.sh" <<'EOS'
# (an installed device has /data; without its data disk it is not there, and nothing can be copied to it)
/bin/busybox mkdir -p /data
for d in /media/*; do [ -f $d/ultar-probestick-ganz ] && m=$d; done
/bin/busybox sh $m/geraet-laufwerke.sh $m
sync
echo DREI FERTIG
EOS
cp "$IMG" "$T/esp.img"
for f in eins zwei drei; do mcopy -o -i "$T/esp.img" "$T/$f.sh" "::/bin/$f.sh" || { bad "image"; exit 1; }; done
mcopy -o -i "$T/esp.img" "$PLATTEN" ::/bin/platten || { bad "image"; exit 1; }
fest="-drive file=$T/nvme.img,if=none,id=n1,format=raw -device nvme,drive=n1,serial=muster -drive file=$T/ata.img,if=none,id=a1,format=raw -device ide-hd,drive=a1,bus=ide.0"
usb="-device qemu-xhci,id=xhci -drive file=$T/stick.img,if=none,id=s1,format=raw -device usb-storage,bus=xhci.0,drive=s1"
lauf() { # <name> <disks> <command>: starts the kernel with the disks and runs it
  QARGS="$2" SMP="${SMP:-4}" MEM="${MEM:-3072}" WAIT="${WAIT:-900}" timeout 1800 python3 tools/kern-test/qtest.py "$T/esp.img" \
    "/bin/busybox sleep 4" "$3" > "$LOG.$1" 2>&1 || true
  tr -d '\r' < "$LOG.$1" > "$T/ohne-cr" && mv "$T/ohne-cr" "$LOG.$1"
  grep -aqiE "kernel panic|PANIK" "$LOG.$1" && bad "$1: kernel panic"
  grep -aqi "^$1 FERTIG" "$LOG.$1" && ok "$1: the guest came to its end" || { bad "$1: the guest did not end"; tail -30 "$LOG.$1"; }
}
sagt() { grep -aqE "$2" "$LOG.$1" && ok "$3" || { bad "$3"; grep -aE "PLATTEN|PLATTE |  teil|  zustand|  loeschen|/media/" "$LOG.$1" | tail -40; }; }
stueck() { # <disk image> <first MiB> <MiB> <file>: the bytes of a partition
  python3 - "$@" <<'PY'
import sys
d, first, mib, out = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
with open(d, "rb") as f, open(out, "wb") as o:
    f.seek(first << 20)
    for i in range(mib):
        b = f.read(1 << 20)
        o.seek(i << 20)
        if b.count(0) != len(b): o.write(b)
    o.truncate(mib << 20)
PY
}
tabelle() { command -v sgdisk >/dev/null || { echo "note  no sgdisk here"; return; }
  # (an empty disk has no problems either: the table must have been read from it)
  sgdisk -v "$1" > "$T/sgdisk" 2>&1; ! grep -qi "creating new gpt" "$T/sgdisk" && grep -q "No problems found" "$T/sgdisk" \
    && ok "$2: sgdisk -v finds nothing" || { bad "$2: sgdisk"; head "$T/sgdisk"; }; }

lauf eins "$fest $usb" "/bin/busybox sh /bin/eins.sh"
sagt eins "^PLATTEN: tabelle [^ ]+ Err\(System\)" "the disk the system runs from is refused"
sagt eins "^PLATTE nvme.* Disk 1024 frei None \[QEMU NVMe Ctrl\]" "the NVMe disk says what it is called"
sagt eins "^  zustand Good" "and that it is well"
sagt eins "^PLATTEN: anlegen nvme[^ ]+ 1 128 ext4 Bilder Ok\(Done\)" "a partition with ext4"
sagt eins "^PLATTEN: person /media/nvme[^ ]+-2048 eins Ok\(\"eins\"\)" "a person writes on it, on a built-in disk"
sagt eins "^PLATTEN: person /media/nvme[^ ]+-819200 zwei Ok\(\"zwei\"\)" "on exFAT too"
sagt eins "^PLATTEN: person /media/nvme[^ ]+-1024000 drei Ok\(\"drei\"\)" "on FAT32 too"
for d in "/media/nvme[^ ]+-2048" "/media/nvme[^ ]+-819200" "/media/nvme[^ ]+-1024000" /tmp; do
  sagt eins "^ORDNERZEIT $d ja ja ja ja" "a folder's time follows what is made, renamed and removed in it ($d)"
done
sagt eins "^PLATTEN: wachsen nvme[^ ]+ 1 399 Ok\(Done\)" "it is enlarged"
sagt eins "^PLATTEN: umbenennen nvme[^ ]+ 1 Offen Ok\(InUse\)" "with an open file nothing is changed"
sagt eins "^PLATTEN: person /media/nvme[^ ]+-2048 vier Ok\(\"vier\"\)" "and its files are there again"
sagt eins "^PLATTEN: anlegen usb[^ ]* 1 256 ext4 Geheim $WORT Ok\(Done\)" "an encrypted partition on the stick"
sagt eins "^PLATTEN: person /media/usb[^ ]+ fuenf Ok\(\"fuenf\"\)" "it is open at once"
tabelle "$T/nvme.img" "NVMe"; tabelle "$T/stick.img" "stick"
stueck "$T/nvme.img" 1 399 "$T/bilder.img"; stueck "$T/nvme.img" 400 64 "$T/reise.img"
# (its journal first, as at every mount: the changes of the last two seconds may stand only there, and debugfs does not look)
e2fsck -y -E journal_only "$T/bilder.img" > /dev/null 2>&1 || true
e2fsck -fn "$T/bilder.img" > "$T/fsck" 2>&1 && ok "e2fsck finds nothing in the enlarged ext4" || { bad "e2fsck"; tail -8 "$T/fsck"; }
[ "$(debugfs -R 'cat /person.txt' "$T/bilder.img" 2>/dev/null)" = vier ] && ok "the person's file is in it" || bad "the file in ext4"
dumpe2fs -h "$T/bilder.img" 2>/dev/null | grep -q "^Block count: *102144" && ok "it has all of the partition" || bad "its size: $(dumpe2fs -h "$T/bilder.img" 2>/dev/null | grep '^Block count')"
if command -v fsck.exfat >/dev/null; then fsck.exfat -n "$T/reise.img" > "$T/fsck" 2>&1 && ok "fsck.exfat finds nothing" || { bad "fsck.exfat"; tail -5 "$T/fsck"; }; fi
if command -v sgdisk >/dev/null; then
  names="$(sgdisk -p "$T/nvme.img" | awk '$1 ~ /^[0-9]+$/ {print $NF}' | paste -sd' ')"
  [ "$names" = "Bilder Urlaub" ] && ok "one renamed, one deleted" || bad "the names: $names"
fi
stueck "$T/stick.img" 1 256 "$T/geheim.img"
if command -v cryptsetup >/dev/null; then
  auf() { printf %s "$1" | cryptsetup open --test-passphrase --key-file - "$T/geheim.img" 2>/dev/null; }
  auf "$WORT" && ! auf falsch && ok "cryptsetup opens the stick with its password only" || bad "cryptsetup"
fi
grep -aq "fuenf" "$T/stick.img" && bad "the person's word stands on the stick in the clear" || ok "the word is nowhere on the stick in the clear"

# the exFAT partition without this system's mark: as another system would have made it (not the ext4: without the A/B
# start of an installed system an unknown ext4 of a built-in disk becomes the root, `fs::mount`)
python3 - "$T/nvme.img" <<'PY'
import struct, sys, zlib
f = open(sys.argv[1], "r+b"); size = f.seek(0, 2); last = size // 512 - 1
def le(b, o, n): return int.from_bytes(b[o:o + n], "little")
for lba in (1, last):
    f.seek(lba * 512); h = bytearray(f.read(512))
    n, sz, at = le(h, 80, 4), le(h, 84, 4), le(h, 72, 8)
    f.seek(at * 512); t = bytearray(f.read(n * sz))
    [one] = [i for i in range(n) if le(t, i * sz + 32, 8) == 819200]
    t[one * sz + 48:one * sz + 56] = bytes(8)
    h[88:92] = struct.pack("<I", zlib.crc32(bytes(t))); h[16:20] = bytes(4)
    h[16:20] = struct.pack("<I", zlib.crc32(bytes(h[:le(h, 12, 4)])))
    f.seek(at * 512); f.write(t); f.seek(lba * 512); f.write(h)
PY
tabelle "$T/nvme.img" "NVMe without the mark"
lauf zwei "$fest $usb" "/bin/busybox sh /bin/zwei.sh"
sagt zwei "^ultar /media/nvme[^ ]+-2048 ext4 rw" "what this system made is still written"
sagt zwei "^ultar /media/nvme[^ ]+-819200 exfat ro" "what another one made is only read"
sagt zwei "^PLATTEN: person /media/nvme[^ ]+-2048 sechs Ok" "a person writes on the first"
sagt zwei "^PLATTEN: person /media/nvme[^ ]+-819200 acht Err" "and not on the second"
sagt zwei "^PLATTEN: entsperren usb[^ ]+ falsch Err\(Password\)" "a wrong password opens nothing"
sagt zwei "^PLATTEN: entsperren usb[^ ]+ $WORT Ok\(\"Geheim\"\)" "the right one opens the stick after the restart, and it has its name"
sagt zwei "^fuenf" "and the file from before is there"
sagt zwei "^PLATTEN: loeschen nvme[^ ]+ bloecke Ok\(Done\)" "the NVMe disk erases itself"
sagt zwei "^PLATTEN: loeschen [^ ]+ ueberschreiben Ok\(Done\)" "the ATA disk is overwritten"
sagt zwei "^PLATTEN: loeschen [^n ][^ ]* bloecke Err\(Unsupported\)" "a disk that cannot erase itself says so"
grep -aqE "person.txt|sechs|zwei|Bilder" "$T/nvme.img" && bad "something is left on the NVMe disk" || ok "nothing is left on the NVMe disk"
tabelle "$T/nvme.img" "the erased NVMe disk"; tabelle "$T/ata.img" "the overwritten ATA disk"

# the script for a device, everything it needs on the stick itself (sticks as shops sell them: one FAT32 partition)
laden() { # <image> <file …>
  local img=$1; shift
  truncate -s 128M "$T/fs"; mkfs.fat -F 32 "$T/fs" > /dev/null && mcopy -i "$T/fs" "$@" ::/ && truncate -s 512M "$img" || { bad "stick"; return; }
  python3 - "$T/fs" "$img" <<'PY'
import struct, sys
mbr = bytearray(512)
mbr[446:462] = struct.pack("<B3sB3sII", 0, b"\0\0\0", 0x0C, b"\0\0\0", 2048, 128 << 11)
mbr[510:512] = b"\x55\xaa"
f = open(sys.argv[2], "r+b"); f.write(mbr); f.seek(1 << 20); f.write(open(sys.argv[1], "rb").read())
PY
}
: > "$T/ultar-probestick-ganz"; echo wichtig > "$T/wichtig.txt"; cp "$PLATTEN" "$T/platten"
fremd=(); if command -v cryptsetup > /dev/null; then
  tools/kern-test/fremd-luks.sh "$T/fremd.img" Fremdes-Wort-1 && fremd=("$T/fremd.img") || bad "fremd-luks.sh"; fi
rm -f "$T/stick.img"; laden "$T/stick.img" "$T/platten" "$T/ultar-probestick-ganz" tools/kern-test/geraet-laufwerke.sh "${fremd[@]}"
laden "$T/anderer.img" "$T/wichtig.txt"; cp "$T/anderer.img" "$T/vorher.img"
DEV="nvme,serial=system" lauf drei "$usb -drive file=$T/anderer.img,if=none,id=s2,format=raw -device usb-storage,bus=xhci.0,drive=s2" \
  "/bin/busybox sh /bin/drei.sh"
sagt drei "^GERAET-LAUFWERKE: ALLES OK" "geraet-laufwerke.sh: $(grep -ac '^OK  ' "$LOG.drei") lines OK"
grep -a "^FEHLER" "$LOG.drei"
[ ${#fremd[@]} = 0 ] && echo "note  no cryptsetup here" || sagt drei "^OK +9.6a ihre Datei ist lesbar" "what cryptsetup encrypted opens with its password"
cmp -s "$T/anderer.img" "$T/vorher.img" && ok "the stick beside it: not one byte changed" || bad "the stick beside it was written"
tabelle "$T/stick.img" "the stick afterwards"; stueck "$T/stick.img" 1 509 "$T/rest.img"
if command -v fsck.exfat > /dev/null; then fsck.exfat -n "$T/rest.img" > "$T/fsck" 2>&1 && ok "fsck.exfat finds nothing on it" || { bad "fsck.exfat"; tail -5 "$T/fsck"; }; fi
[ $fail = 0 ] && echo "PLATTEN: ALLES OK" || echo "PLATTEN: FEHLER"
exit $fail
