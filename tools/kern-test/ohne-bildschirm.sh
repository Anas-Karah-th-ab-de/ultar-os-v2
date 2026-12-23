#!/usr/bin/env bash
# A computer that starts without a screen (OFFEN-PLAN 3.26, docs/integration/anzeige-treiber.md "Ohne Bildschirm"),
# with ersatzbild (kernel/ultar-kern/user/ersatzbild.c). Three runs, QEMU always with -display none:
#  1. no graphics card at all (-vga none): the kernel sets up a stand-in of 1920x1080 in memory – /dev/fb0 and the
#     input nodes exist, a program's picture can be read back, it has one mode and cannot be mapped;
#  2. a screen comes while a program holds /dev/fb0: virtio-gpu, handed to ultar-anzeigetreiber (needs VT-d in QEMU),
#     starts after the program painted; the screen takes /dev/fb0 over in the same size with the picture (screenshot
#     from outside), `change` for fb0 is sent;
#  3. counter-check with a screen from the start (-vga std): no stand-in.
# SITZUNG=1: also the whole desktop session without a screen (desktop-e2e.sh with DESK_VGA=none: start, sign-in,
# lock, wrong and right password over the USB keyboard, judged by the stand-in's picture); builds the desktop.
# IMG=<esp image of scripts/build-kern.sh>. Verdict line: "OHNE-BILDSCHIRM: ALLES OK".
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
WORK=$(mktemp -d "${TMPDIR:-/tmp}/ohne-bildschirm.XXXXXX"); trap 'rm -rf "$WORK"' EXIT
LOG="${OHNE_BILDSCHIRM_LOG:-out/ohne-bildschirm.log}"; mkdir -p "$(dirname "$LOG")"
fail=0
want() { # <log> <text> <what>
  if grep -aqF -- "$2" "$1"; then echo "ok    ohne-bildschirm: $3"; else echo "FAIL  ohne-bildschirm: $3"; fail=1; grep -a "^FEHLER" "$1" | sed 's/^/      /'; fi
}
q() { SMP="${SMP:-2}" WAIT="${WAIT:-90}" timeout 600 python3 tools/kern-test/qtest.py "$@"; }

QARGS="-vga none" q "$IMG" "/bin/ersatzbild start 1" "zeige /proc/ultar/anzeige" "anzeige" > "$LOG.1" 2>&1 || true
want "$LOG.1" "[anzeige] kein Bildschirm: Ersatzanzeige 1920x1080" "no graphics card: the stand-in is set up"
want "$LOG.1" "ERSATZBILD-START: ALLES OK" "no graphics card: /dev/fb0 works"

RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-anzeigetreiber --target x86_64-unknown-linux-gnu \
  --target-dir "${ANZEIGE_TREIBER_TARGET:-$WORK/target}" || { echo "FAIL  ohne-bildschirm: driver build"; exit 1; }
cp "$IMG" "$WORK/esp.img"; mmd -i "$WORK/esp.img" ::/ultar 2>/dev/null || true
printf '1af4:1050\n' > "$WORK/treiberprozess"
mcopy -o -i "$WORK/esp.img" "$WORK/treiberprozess" ::/ultar/treiberprozess
mcopy -o -i "$WORK/esp.img" "${ANZEIGE_TREIBER_TARGET:-$WORK/target}/x86_64-unknown-linux-gnu/release/ultar-anzeigetreiber" ::/bin/
MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
  DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" MONITOR="$WORK/mon" \
  QARGS="-vga none -device virtio-gpu-pci,iommu_platform=on -monitor unix:$WORK/mon,server,nowait" \
  q "$WORK/esp.img" "/bin/ersatzbild start 300" "treiberprozess /bin/ultar-anzeigetreiber 1af4:1050" "/bin/ersatzbild da treiberprozess" \
  "zeige /proc/ultar/anzeige" "!info version" "!info version" "!screendump $WORK/da.ppm" "!info version" > "$LOG.2" 2>&1 || true
want "$LOG.2" "ERSATZBILD-START: ALLES OK" "a screen comes: starts on the stand-in"
want "$LOG.2" "loest die Ersatzanzeige ab" "a screen comes: it takes /dev/fb0 over"
want "$LOG.2" "ERSATZBILD-DA: ALLES OK" "a screen comes: same size, the picture went along, change event"
if python3 - "$WORK/da.ppm" <<'PY'
import sys
data = open(sys.argv[1], "rb").read().split(b"\n", 3)
w, h = map(int, data[1].split())
at = lambda x, y: data[3][(y * w + x) * 3:(y * w + x) * 3 + 3].hex()
seen = [at(w // 4, h // 4), at(3 * w // 4, h // 4), at(w // 4, 3 * h // 4), at(3 * w // 4, 3 * h // 4)]
print(f"      screenshot {w}x{h}: {seen}")
sys.exit(0 if (w, h) == (1920, 1080) and seen == ["c02040", "20a050", "3060d0", "e0c030"] else 1)
PY
then echo "ok    ohne-bildschirm: the screen shows the program's picture"; else echo "FAIL  ohne-bildschirm: the screen does not show the program's picture"; fail=1; fi

QARGS="-vga std" q "$IMG" "zeige /proc/ultar/anzeige" > "$LOG.3" 2>&1 || true
if grep -aq "^anzeige=" "$LOG.3" && ! grep -aqi "ohne-bildschirm\|Ersatzanzeige" "$LOG.3"; then
  echo "ok    ohne-bildschirm: with a screen there is no stand-in"
else echo "FAIL  ohne-bildschirm: stand-in although there is a screen"; fail=1; fi
if grep -aqiE "kernel panic|PANIK" "$LOG.1" "$LOG.2" "$LOG.3"; then echo "FAIL  ohne-bildschirm: panic"; fail=1; fi

if [ "${SITZUNG:-0}" = 1 ]; then
  DESK_VGA=none DESK_LABEL="without a screen" IMG="$IMG" LOG="$LOG.4" bash tools/kern-test/desktop-e2e.sh || fail=1
  want "$LOG.4" "no screen: stand-in (" "session without a screen: judged by the stand-in"
fi
if [ "$fail" = 0 ]; then echo "OHNE-BILDSCHIRM: ALLES OK"; else echo "OHNE-BILDSCHIRM: FEHLER (log: $LOG.*)"; exit 1; fi
