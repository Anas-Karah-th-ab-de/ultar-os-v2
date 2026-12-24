#!/usr/bin/env bash
# The screen driven by a process (SECURITY-AUDIT V-07, docs/archiv/integration/anzeige-treiber.md): the
# switch \ultar\treiberprozess names QEMU's virtio-gpu 1af4:1050, the kernel binds no driver to it, and
# ultar-anzeigetreiber drives it through /dev/ultar/pci behind VT-d and interrupt remapping; the console
# draws into the kernel's picture memory of the display bridge (kernel/ultar-kern/src/svcdev/pci/anzeige.rs).
#
#  1. virtio-gpu-pci (no VGA part: the picture exists only through the driver): the kernel console starts
#     the driver with the one right device_handle (`treiberprozess`); the console moves onto the
#     picture memory, a screenshot (QEMU monitor `screendump`) of the host's mode carries the console
#     (title bar colours and text); a mode change from the console (`anzeige 1024x768`) reaches the
#     driver and the screen; SIGKILL to the driver: the picture memory and the console stay, the device
#     is free; the driver started again shows the console's mode with what the console drew before;
#  2. virtio-vga (the firmware's VGA picture is replaced by the driver's scanout): the same sequence;
#     QEMU's standard VGA (1234:1111, no DMA: the driver copies the picture memory into BAR 0 and sets
#     the mode in the DISPI registers of BAR 2): the same sequence;
#  3. counter-check without the IOMMU: the kernel cannot isolate the devices and keeps its own virtio-gpu
#     and gen-bochs-vga,
#     the driver process finds nothing to take.
# Needs the image of `IMG=1 bash scripts/build-kern.sh`. Verdict line: ANZEIGE-TREIBER: ALLES OK.
# Log: $ANZEIGE_TREIBER_LOG (default out/anzeige-treiber.log), screenshots next to it (*.ppm) when
# ANZEIGE_TREIBER_KEEP is set. RUNS="pci vga bochs ohne" limits the runs.
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${ANZEIGE_TREIBER_LOG:-out/anzeige-treiber.log}"
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/anzeige-treiber.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
mkdir -p "$(dirname "$LOG")"
SHOTS="${ANZEIGE_TREIBER_KEEP:-$SCRATCH}"; mkdir -p "$SHOTS"
TARGET="${ANZEIGE_TREIBER_TARGET:-$SCRATCH/target}"
# the driver as a static program (the test image has no C library)
RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-anzeigetreiber \
  --target x86_64-unknown-linux-gnu --target-dir "$TARGET" || { echo "FAIL  anzeige-treiber: driver build"; exit 1; }
BIN="$TARGET/x86_64-unknown-linux-gnu/release"
cp "$IMG" "$SCRATCH/esp.img"
mcopy -i "$SCRATCH/esp.img" "$BIN/ultar-anzeigetreiber" ::/bin/ || { echo "FAIL  anzeige-treiber: driver not copied into the image"; exit 1; }
mmd -i "$SCRATCH/esp.img" ::/ultar 2>/dev/null || true
printf '1af4:1050 1234:1111\n' > "$SCRATCH/treiberprozess"
mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
START="treiberprozess /bin/ultar-anzeigetreiber 1af4:1050 1234:1111"
SWITCH=1024x768
IOMMU=(MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on"
  DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on")
fail=0
qrun() { # <log> <device> <iommu yes|no> <commands...>
  local log=$1 device=$2 iommu=$3 mon="$SCRATCH/mon"; shift 3
  rm -f "$mon"
  if [ "$iommu" = yes ]; then
    env "${IOMMU[@]}" MONITOR="$mon" QARGS="-vga none -device $device -monitor unix:$mon,server,nowait" SMP="${SMP:-2}" \
      WAIT="${WAIT:-120}" timeout 1200 python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "$@" > "$log" 2>&1 || true
  else
    MONITOR="$mon" QARGS="-vga none -device $device -monitor unix:$mon,server,nowait" SMP="${SMP:-2}" \
      WAIT="${WAIT:-120}" timeout 1200 python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "$@" > "$log" 2>&1 || true
  fi
}
want() { # <log> <count> <text>
  local n; n=$(grep -acF -- "$3" "$1" || true)
  if [ "$n" = "$2" ]; then echo "ok    anzeige-treiber: $3 (x$n)"; else echo "FAIL  anzeige-treiber: $3 (x$n, erwartet $2)"; fail=1; fi
}
# the driver's "zeigt <mode>" lines: the console echoes the next typed command into the same serial output and
# can tear such a line ("anzeigetreiber:  zeigt 1024x7681", bochs, 19.12.2026) ??? counted when torn only by spaces
# or by a character after the mode
want_zeigt() { # <log> <count> <mode>
  local n; n=$(grep -acE -- "anzeigetreiber: +zeigt +$3" "$1" || true)
  if [ "$n" = "$2" ]; then echo "ok    anzeige-treiber: anzeigetreiber: zeigt $3 (x$n)"; else echo "FAIL  anzeige-treiber: anzeigetreiber: zeigt $3 (x$n, erwartet $2)"; fail=1; fi
}
# shot.ppm width height: the size, the gold line and the dark bar of the console's title, and text pixels
picture() {
  python3 - "$1" "$2" "$3" <<'PY'
import sys
path, width, height = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
try:
    data = open(path, "rb").read()
except OSError as e:
    print(f"no screenshot ({e})"); sys.exit(1)
head = data.split(b"\n", 3)
if head[0] != b"P6" or len(head) < 4:
    print("not a PPM screenshot"); sys.exit(1)
w, h = map(int, head[1].split())
pixels = head[3]
count = lambda rgb: sum(1 for i in range(0, len(pixels) - 2, 3) if pixels[i:i + 3] == rgb)
gold, bar = count(bytes.fromhex("C9A227")), count(bytes.fromhex("141821"))
colours = len({pixels[i:i + 3] for i in range(0, len(pixels) - 2, 3)})
ok = (w, h) == (width, height) and gold >= 2 * width and bar >= 8 * width and colours >= 4
print(f"{w}x{h} gold={gold} bar={bar} colours={colours}")
sys.exit(0 if ok else 1)
PY
}
shot() { # <ppm> <mode> <what>
  local r; r=$(picture "$1" "${2%x*}" "${2#*x}")
  if [ $? = 0 ]; then echo "ok    anzeige-treiber: $3 ($r)"; else echo "FAIL  anzeige-treiber: $3 ($r)"; fail=1; fi
}
pause='!info version'
full() { # <name> <device>: driver, picture, mode change, crash, restart
  local name=$1 log="$LOG.$1" mode
  # wait for the driver's first line before typing on: the console echoes typed text into the same
  # serial output, and a line of the driver printed during the echo is torn apart (bochs, 18.12.2026)
  qrun "$log" "$2" yes "$START" "?anzeigetreiber: zeigt " "/bin/tonproz anzeige-warte" "zeige /proc/ultar/anzeige" "$pause" "$pause" \
    "!screendump $SHOTS/$name-1.ppm" "anzeige $SWITCH" "?anzeigetreiber: zeigt $SWITCH" "/bin/tonproz anzeige-warte $SWITCH" "$pause" "$pause" \
    "!screendump $SHOTS/$name-2.ppm" "/bin/tonproz anzeige-absturz" "zeige /proc/ultar/pci-griffe" \
    "$START" "?anzeigetreiber: zeigt $SWITCH" "/bin/tonproz anzeige-warte $SWITCH" "$pause" "$pause" "!screendump $SHOTS/$name-3.ppm" \
    "zeige /proc/ultar/pci-griffe" "zeige /proc/ultar/anzeige"
  mode=$(grep -aoE "anzeigetreiber: zeigt [0-9]+x[0-9]+" "$log" | head -1 | grep -oE "[0-9]+x[0-9]+$" || true)
  [ -n "$mode" ] || { echo "FAIL  anzeige-treiber $name: no first mode in the log"; fail=1; mode=0x0; }
  want "$log" 1 "-> benutzermodus (treiberprozess, /dev/ultar/pci)"
  want "$log" 2 "nur das recht device_handle"
  want "$log" 2 "(treiberprozess, anzeigebruecke), bildspeicher"
  want "$log" 3 "TONPROZ-ANZEIGE-WARTE: ALLES OK"
  want "$log" 1 "TONPROZ-ANZEIGE: ALLES OK"
  want "$log" 1 "anzeige=treiberprozess $mode"
  want "$log" 1 "[anzeige] $SWITCH über treiberprozess"
  want "$log" 1 "anzeige=treiberprozess $SWITCH"
  want_zeigt "$log" 2 "$SWITCH"
  want "$log" 1 "ohne treiber, bildspeicher"
  want "$log" 3 "treiber da, bildspeicher"
  want "$log" 0 "[virtio-gpu] scanout"
  if grep -aqiE "kernel panic|PANIK|anzeigetreiber: FEHLER" "$log"; then echo "FAIL  anzeige-treiber $name: fault in the log"; fail=1; fi
  shot "$SHOTS/$name-1.ppm" "$mode" "$name: the console on the driver's first mode $mode"
  shot "$SHOTS/$name-2.ppm" "$SWITCH" "$name: the console after the mode change"
  shot "$SHOTS/$name-3.ppm" "$SWITCH" "$name: the console again after the driver's crash and restart"
}
for r in ${RUNS:-pci vga bochs ohne}; do
  case "$r" in
    pci) full pci virtio-gpu-pci,iommu_platform=on ;;
    vga) full vga virtio-vga,iommu_platform=on ;;
    bochs) full bochs VGA ;;
    ohne)
      # 3. without the IOMMU: the kernel keeps its own driver, the process ends with nothing to do
      qrun "$LOG.ohne" "virtio-gpu-pci -device VGA" no "$START" "$pause" "$pause" "$pause" "$pause" "zeige /proc/ultar/anzeige"
      want "$LOG.ohne" 0 "-> benutzermodus (treiberprozess, /dev/ultar/pci)"
      want "$LOG.ohne" 1 "[virtio-gpu] scanout"
      want "$LOG.ohne" 1 "[bochs-vga] DISPI"
      want "$LOG.ohne" 1 "der kern behaelt das geraet"
      want "$LOG.ohne" 0 "anzeigebruecke"
      ;;
    *) echo "FAIL  anzeige-treiber: unknown run $r"; fail=1 ;;
  esac
done
[ "$fail" = 0 ] && echo "ANZEIGE-TREIBER: ALLES OK" || { echo "ANZEIGE-TREIBER: FEHLER"; exit 1; }
