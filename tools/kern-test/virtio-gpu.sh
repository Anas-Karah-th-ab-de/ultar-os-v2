#!/usr/bin/env bash
# virtio-gpu (OFFEN-PLAN 4.6, docs/archiv/integration/virtio-gpu.md): the kernel's own display driver in QEMU.
# Runs (each on the image of ci.sh, booted with OVMF):
#   virtio-gpu-pci   -vga none -device virtio-gpu-pci: no VGA part, the picture exists only through the driver
#   virtio-vga       -vga none -device virtio-vga: the firmware's VGA picture is replaced by the driver's scanout
#   resize           virtio-gpu-pci with a VNC viewer that asks for another size (vnc-resize.py, as when a
#                    viewer's window is resized): the device's "display changed" event must reach the driver,
#                    the new size must be the first of the modes, and setting it must give a picture of it
#   schaden          a program writes the picture a few lines at a time (ersatzbild schaden): the driver compares only
#                    those, and the screenshot shows the four quarters it left
#   zweiter          a second display (max_outputs=2) that a VNC viewer opens and closes: /dev/fb1 comes and goes, a program
#                    paints it and changes its mode, screenshots of the second head show it (ersatzbild zweiter)
# Each run (but schaden and zweiter) must show: the driver bound, the console on it, a screenshot (QEMU monitor `screendump`) of the
# mode's size that carries the console's picture (title bar colours and text), the same after a mode change
# from the console (`anzeige 1024x768`), and `/proc/ultar/anzeige` naming the driver, the mode and frames.
# (`!info version` before each screenshot only lets half a second pass: the driver sends what changed at
# its next look, not at once.)
# RUNS="virtio-gpu-pci" limits the list; VG_KEEP=<dir> keeps logs and screenshots; IMG=<esp image>.
# Needs what ci.sh needs (qemu-system-x86, ovmf, python3).
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
[ -f "$IMG" ] || { IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; }
WORK="${VG_KEEP:-$(mktemp -d)}"; mkdir -p "$WORK"
[ -n "${VG_KEEP:-}" ] || trap 'rm -rf "$WORK"' EXIT
SWITCH="${SWITCH:-1024x768}"
fail=0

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

run() { # name device
  local name=$1 device=$2 log="$WORK/$1.log" mon="$WORK/$1.mon" bad="" mode first second
  rm -f "$WORK/$name"-*.ppm
  MONITOR="$mon" QARGS="-vga none -device $device -monitor unix:$mon,server,nowait" SMP="${SMP:-2}" WAIT="${WAIT:-60}" \
    timeout 600 python3 tools/kern-test/qtest.py "$IMG" "anzeige" "cat /proc/ultar/anzeige" "!info version" "!screendump $WORK/$name-1.ppm" \
    "anzeige $SWITCH" "cat /proc/ultar/anzeige" "!info version" "!screendump $WORK/$name-2.ppm" "cat /proc/ultar/anzeige" > "$log" 2>&1 || true
  grep -aqE "\[treiber\] .* -> virtio-gpu \(hand\) ok" "$log" || bad="$bad [driver not bound]"
  mode=$(grep -aoE "\[virtio-gpu\] scanout [0-9]+ of [0-9]+: [0-9]+x[0-9]+" "$log" | head -1 | grep -oE "[0-9]+x[0-9]+$" || true)
  [ -n "$mode" ] || bad="$bad [no mode in the log]"
  grep -aq "^anzeige=virtio-gpu ${mode:-?}" "$log" || bad="$bad [console not on virtio-gpu ${mode:-?}]"
  grep -aq "\[anzeige\] $SWITCH über virtio-gpu" "$log" || bad="$bad [mode change to $SWITCH]"
  grep -aq "^anzeige=virtio-gpu $SWITCH" "$log" || bad="$bad [/proc/ultar/anzeige after the change]"
  grep -aqE "^virtio-gpu=.* frames [1-9][0-9]*, .*refused 0, ok" "$log" || bad="$bad [no frames, a refusal or stopped]"
  if grep -aqiE "kernel panic|PANIK|\[virtio-gpu\] .*(stops|not shown|not released)" "$log"; then bad="$bad [fault in the log]"; fi
  first=$(picture "$WORK/$name-1.ppm" "${mode%x*}" "${mode#*x}") || bad="$bad [screenshot 1: $first]"
  second=$(picture "$WORK/$name-2.ppm" "${SWITCH%x*}" "${SWITCH#*x}") || bad="$bad [screenshot 2: $second]"
  if [ -z "$bad" ]; then
    echo "ok    VIRTIO-GPU $name: bound, $mode ($first), then $SWITCH ($second)"
  else
    echo "FAIL  VIRTIO-GPU $name:$bad"; grep -aE "virtio-gpu|\[anzeige\]|anzeige=|FEHLER" "$log" | tail -20; fail=1
  fi
}
resize() {
  local log="$WORK/resize.log" mon="$WORK/resize.mon" vnc="$WORK/resize.vnc" bad="" shot wish="${WISH:-1600x900}" viewer
  local pause='!info version'   # half a second each: QEMU passes the viewer's wish on after a moment
  rm -f "$WORK"/resize-*.ppm; : > "$log"
  python3 tools/kern-test/vnc-resize.py "$vnc" "$log" "ultar-kern:/> anzeige" "${wish%x*}" "${wish#*x}" 120 > "$WORK/resize.viewer" 2>&1 &
  viewer=$!
  MONITOR="$mon" QARGS="-vga none -device virtio-gpu-pci -vnc unix:$vnc -monitor unix:$mon,server,nowait" SMP="${SMP:-2}" WAIT="${WAIT:-60}" \
    timeout 600 python3 tools/kern-test/qtest.py "$IMG" "anzeige" "$pause" "$pause" "$pause" "$pause" "$pause" "$pause" "$pause" "$pause" \
    "$pause" "$pause" "$pause" "$pause" "cat /proc/ultar/anzeige" "anzeige $wish" "$pause" "!screendump $WORK/resize-1.ppm" \
    "cat /proc/ultar/anzeige" > "$log" 2>&1 || true
  kill "$viewer" 2>/dev/null || true; wait "$viewer" 2>/dev/null || true
  grep -q "asked for $wish" "$WORK/resize.viewer" || bad="$bad [viewer: $(tail -1 "$WORK/resize.viewer")]"
  grep -aq "\[virtio-gpu\] display changed: the host wishes $wish" "$log" || bad="$bad [no display-changed event]"
  grep -aq "^modi=$wish@" "$log" || bad="$bad [$wish is not the first mode]"
  grep -aq "\[anzeige\] $wish über virtio-gpu" "$log" || bad="$bad [mode change to $wish]"
  grep -aqE "^virtio-gpu=.* $wish \(host wishes $wish\).*refused 0, ok" "$log" || bad="$bad [/proc/ultar/anzeige after the change]"
  if grep -aqiE "kernel panic|PANIK|\[virtio-gpu\] .*(stops|not shown|not released)" "$log"; then bad="$bad [fault in the log]"; fi
  shot=$(picture "$WORK/resize-1.ppm" "${wish%x*}" "${wish#*x}") || bad="$bad [screenshot: $shot]"
  if [ -z "$bad" ]; then
    echo "ok    VIRTIO-GPU resize: display changed, the host's wish $wish is the first mode, set ($shot)"
  else
    echo "FAIL  VIRTIO-GPU resize:$bad"; grep -aE "virtio-gpu|\[anzeige\]|anzeige=|modi=|FEHLER" "$log" | tail -20; fail=1
  fi
}
# shot.ppm: the four quarters ersatzbild paints
quarters() {
  python3 - "$1" <<'PY'
import sys
data = open(sys.argv[1], "rb").read().split(b"\n", 3)
w, h = map(int, data[1].split())
want = ["c02040", "20a050", "3060d0", "e0c030"]
wrong = sum(data[3][(y * w + x) * 3:(y * w + x) * 3 + 3].hex() != want[(y >= h // 2) * 2 + (x >= w // 2)] for y in range(h) for x in range(0, w, 7))
print(f"{w}x{h}, {wrong} wrong pixels")
sys.exit(wrong != 0)
PY
}
zweiter() {
  local log="$WORK/zweiter.log" mon="$WORK/zweiter.mon" vnc="$WORK/zweiter.vnc" bad="" viewer first second
  rm -f "$WORK"/zweiter-*.ppm; : > "$log"
  python3 tools/kern-test/vnc-resize.py "$vnc" "$log" "ERSATZBILD-ZWEITER: WARTET" 1024 768 120 "ERSATZBILD-ZWEITER: KLEINER" 0 0 > "$WORK/zweiter.viewer" 2>&1 &
  viewer=$!
  MONITOR="$mon" QARGS="-vga none -device virtio-gpu-pci,id=gpu0,max_outputs=2 -vnc unix:$vnc,display=gpu0,head=1 -monitor unix:$mon,server,nowait" \
    SMP="${SMP:-2}" WAIT="${WAIT:-90}" timeout 600 python3 tools/kern-test/qtest.py "$IMG" "@/bin/ersatzbild zweiter" "?ERSATZBILD-ZWEITER: DA" \
    "!screendump $WORK/zweiter-1.ppm gpu0 1" "?ERSATZBILD-ZWEITER: KLEINER" "!screendump $WORK/zweiter-2.ppm gpu0 1" \
    "?ERSATZBILD-ZWEITER: ALLES OK" "?ultar-kern" "zeige /proc/ultar/anzeige" "?virtio-gpu=" "%2" "?kommt nicht" > "$log" 2>&1 || true
  kill "$viewer" 2>/dev/null || true; wait "$viewer" 2>/dev/null || true
  grep -aq "ERSATZBILD-ZWEITER: ALLES OK" "$log" || bad="$bad [program]"
  grep -aqE "^virtio-gpu=.* of 2, .*refused 0, ok, answers by interrupt \([1-9][0-9]*, changes [2-9]" "$log" || bad="$bad [state line]"
  if grep -aqiE "kernel panic|PANIK|\[virtio-gpu\] .*(stops|not shown|not released|no answer)" "$log"; then bad="$bad [fault in the log]"; fi
  first=$(quarters "$WORK/zweiter-1.ppm" 2>&1 | tail -1) && [ "${first%%,*}" = 1024x768 ] || bad="$bad [screenshot 1: $first]"
  second=$(quarters "$WORK/zweiter-2.ppm" 2>&1 | tail -1) && [ "${second%%,*}" = 800x600 ] || bad="$bad [screenshot 2: $second]"
  if [ -z "$bad" ]; then echo "ok    VIRTIO-GPU zweiter: comes with the viewer ($first), changes its mode ($second), goes with the viewer"
  else echo "FAIL  VIRTIO-GPU zweiter:$bad"; grep -aE "FEHLER|virtio-gpu|ERSATZBILD|vnc" "$log" "$WORK/zweiter.viewer" | tail -20; fail=1; fi
}
schaden() {
  local log="$WORK/schaden.log" mon="$WORK/schaden.mon" shot="$WORK/schaden-1.ppm" bad="" seen
  rm -f "$shot"
  MONITOR="$mon" QARGS="-vga none -device virtio-gpu-pci -monitor unix:$mon,server,nowait" SMP="${SMP:-2}" WAIT="${WAIT:-60}" \
    timeout 600 python3 tools/kern-test/qtest.py "$IMG" "@/bin/ersatzbild schaden" "?ERSATZBILD-SCHADEN: " "!info version" \
    "!screendump $shot" "!info version" > "$log" 2>&1 || true
  grep -aq "ERSATZBILD-SCHADEN: ALLES OK" "$log" || bad="$bad [program]"
  seen=$(quarters "$shot") || bad="$bad [screenshot: $seen]"
  if [ -z "$bad" ]; then echo "ok    VIRTIO-GPU schaden:$(grep -a "looks, " "$log" | tr -d '\r' | cut -c3- | tr -s ' '), screenshot $seen"
  else echo "FAIL  VIRTIO-GPU schaden:$bad"; grep -aE "FEHLER|looks|virtio-gpu" "$log" | tail; fail=1; fi
}
for r in ${RUNS:-virtio-gpu-pci virtio-vga resize schaden zweiter}; do
  case "$r" in
    virtio-gpu-pci|virtio-vga) run "$r" "$r" ;;
    resize|schaden|zweiter) "$r" ;;
    *) echo "FAIL  VIRTIO-GPU unknown run: $r"; fail=1 ;;
  esac
done
[ "$fail" = 0 ] && echo "VIRTIO-GPU: ALLES OK" || { echo "VIRTIO-GPU: FEHLER"; exit 1; }
