#!/usr/bin/env bash
# Camera for video calls on the Ultar kernel: kameratest opens /dev/ultar/kamera (gen-xhci uvc,
# USB Video Class: MJPEG, or YUY2 and NV12), reads 8 s of pictures and decodes them.
# KAMERA_USB=<vid>:<pid> passes a real USB camera of the host into the machine (QEMU usb-host;
# the host user needs access to /dev/bus/usb; KAMERA_HOSTOPTS adds usb-host options, e.g.
# isobufs=32,isobsize=64 for a camera behind usbip); without it first the machine has no camera and the
# node must be absent ("KAMERA: KEINE KAMERA"), then it has the scripted one of tools/kern-test/kamera-usb.py
# (usb-redir) once for each of KAMERA_EMU ("iso bulk yuy2 nv12"; empty: not at all) and its pictures must arrive. Then two
# cameras at once (KAMERA_ZWEI, "iso yuy2"; empty: not at all): each at its own node, a third node is not there.
# Verdict lines: "KAMERA: ALLES OK" (camera) / "KAMERA: KEINE KAMERA" (none), "KAMERA-E2E: ALLES OK".
# IMG=<esp image> to use a built kernel image; KAMERA_BIN=<dir> with a static examples/kameratest.
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if [ -z "${KAMERA_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --target x86_64-unknown-linux-gnu \
    -p ultar-call --example kameratest
  KAMERA_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
truncate -s 128M "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mkdir -p "$WORK/content"; mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"
mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
cp "$KAMERA_BIN/examples/kameratest" "$WORK/kameratest"; strip "$WORK/kameratest" 2>/dev/null || true
mcopy -o -i "$WORK/esp.img" "$WORK/kameratest" ::/bin/
LOG="${LOG:-$WORK/kamera-e2e.log}"; EMU=""
trap 'if [ -n "$EMU" ]; then kill $EMU 2>/dev/null || true; fi; rm -rf "$WORK"' EXIT
QARGS="-device qemu-xhci,id=xhci ${KAMERA_QARGS:-}"
WANT="KAMERA: KEINE KAMERA"
if [ -n "${KAMERA_USB:-}" ]; then
  QARGS="$QARGS -device usb-host,bus=xhci.0,vendorid=0x${KAMERA_USB%%:*},productid=0x${KAMERA_USB##*:}${KAMERA_HOSTOPTS:+,$KAMERA_HOSTOPTS}"
  WANT="KAMERA: ALLES OK"
fi
run() { # $1 more QEMU arguments, $2 the wanted line, $3… commands
  local args=$1 want=$2; shift 2
  QARGS="$QARGS $args" SMP="${SMP:-2}" MEM="${MEM:-512}" WAIT="${WAIT:-90}" timeout 300 python3 tools/kern-test/qtest.py \
    "$WORK/esp.img" "$@" > "$LOG" 2>&1 || true
  if [ "$(grep -c "$want" "$LOG")" -lt $# ] || grep -qiE "kernel panic|PANIK" "$LOG"; then
    echo "FAIL  KAMERA (want: $want)"; grep -aE "KAMERA|uvc|xhci|FEHLER|PANIK" "$LOG" | tail -30
    if [ -n "$EMU" ]; then tail -20 "$WORK/kamera.log"; fi
    exit 1
  fi
  grep -aE "\[uvc\]|Kamera|KAMERA" "$LOG" | tail -6
}
camera() { # $1 name of its socket and log, $2 what it sends
  python3 tools/kern-test/kamera-usb.py "$WORK/$1.sock" "$WORK/$1.log" "$2" & EMU="$EMU $!"
  for _ in $(seq 50); do [ -S "$WORK/$1.sock" ] && break; sleep 0.1; done
}
unplug() { kill $EMU 2>/dev/null || true; wait $EMU 2>/dev/null || true; EMU=""; rm -f "$WORK"/*.sock; }
device() { echo "-chardev socket,id=$1,path=$WORK/$1.sock -device usb-redir,chardev=$1,bus=xhci.0"; }
run "" "$WANT" "/bin/kameratest"
if [ -z "${KAMERA_USB:-}" ]; then
  for way in ${KAMERA_EMU-iso bulk yuy2 nv12}; do
    camera kamera "$way"
    # the small picture of a call, then the full one, then the small one again: the stream stops and starts
    run "$(device kamera)" "KAMERA: ALLES OK" "/bin/kameratest" "/bin/kameratest /dev/ultar/kamera-voll" "/bin/kameratest"
    unplug
    case "$way" in yuy2|nv12) grep -aq "\[uvc\] streaming 640x480 $way" "$LOG" || { echo "FAIL  KAMERA $way: not that format"; exit 1; } ;; esac
    echo "ok    KAMERA $way"
  done
  read -r first second <<< "${KAMERA_ZWEI-iso yuy2}"
  if [ -n "$second" ]; then
    camera kamera "$first"; camera zweite "$second"
    run "$(device kamera) $(device zweite)" "KAMERA: ALLES OK" "/bin/kameratest" "/bin/kameratest /dev/ultar/kamera2-voll" "/bin/kameratest" \
      "/bin/busybox sh -c '[ -e /dev/ultar/kamera2 ] && [ ! -e /dev/ultar/kamera3 ] && echo KAMERA: ALLES OK, no third node'"
    grep -a "\[uvc\] streaming" "$LOG" | grep -q " $second" || { echo "FAIL  KAMERA two: the second one never ran"; exit 1; }
    unplug
    echo "ok    KAMERA two at once ($first, $second), each at its own node"
  fi
fi
echo "ok    KAMERA-E2E: ALLES OK ($WANT)"
