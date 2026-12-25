#!/usr/bin/env bash
# USB sound card on the Ultar kernel: pcmtest opens /dev/ultar/pcm-usb0 (gen-xhci, audio class 1.0;
# QEMU qemu-xhci + usb-audio) and plays 2 s of 440 Hz at the card's pace. QEMU writes what the card
# got into a WAV file; the script checks that the tone is in it. QEMU's usb-audio has no microphone:
# recording is checked on a real card only. A second one is there as well: the kernel says of both who they are and where
# they are plugged in (/proc/ultar/ton, OFFEN-PLAN 4.24).
# Verdict lines: "PCM: ALLES OK" (in the machine) and "USB-TON-E2E: ALLES OK" (tone in the recording).
# IMG=<esp image> to use a built kernel image; PCM_BIN=<dir> with a static examples/pcmtest.
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if [ -z "${PCM_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --target x86_64-unknown-linux-gnu \
    -p ultar-call --example pcmtest
  PCM_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
truncate -s 128M "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mkdir -p "$WORK/content"; mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"
mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
cp "$PCM_BIN/examples/pcmtest" "$WORK/pcmtest"; strip "$WORK/pcmtest" 2>/dev/null || true
mcopy -o -i "$WORK/esp.img" "$WORK/pcmtest" ::/bin/
LOG="${LOG:-$WORK/usb-ton-e2e.log}"
QARGS="-audiodev wav,id=snd,path=$WORK/out.wav -audiodev none,id=leer -device qemu-xhci,id=ton
  -device usb-audio,audiodev=snd,serial=S-1,bus=ton.0,port=1 -device usb-audio,audiodev=leer,serial=S-2,bus=ton.0,port=2" \
  SMP="${SMP:-2}" MEM="${MEM:-512}" WAIT="${WAIT:-120}" timeout 300 python3 tools/kern-test/qtest.py "$WORK/esp.img" \
  "/bin/pcmtest /dev/ultar/pcm-usb0 --output-only" \
  "/bin/tonproz liste pcm-usb1 spielt=ja nimmt_auf=nein kennung=46f4:0002 hersteller=QEMU serie=S-2" \
  "zeige /proc/ultar/ton" > "$LOG" 2>&1 || true
if ! grep -q "PCM: ALLES OK" "$LOG" || grep -qiE "kernel panic|PANIK" "$LOG"; then
  echo "FAIL  USB-TON"; grep -aE "PCM|uac|Tonkarte|xhci|FEHLER" "$LOG" | tail -25; exit 1
fi
names=$(grep -acF "name=QEMU USB Audio" "$LOG" || true); places=$(grep -aoE "^ort=[0-9]+-[0-9]+" "$LOG" | sort -u | wc -l)
if ! grep -qa "TONPROZ-LISTE: ALLES OK" "$LOG" || [ "$names" != 2 ] || [ "$places" != 2 ]; then
  echo "FAIL  USB-TON: who the two cards are ($names names, $places places)"; grep -aE "FEHLER|TONPROZ|^\[|=" "$LOG" | tail -40; exit 1
fi
python3 - "$WORK/out.wav" <<'PY'
import math, struct, sys
# QEMU finishes the WAV header only on a clean exit; read the fixed 44-byte header directly.
raw = open(sys.argv[1], "rb").read()
if raw[:4] != b"RIFF" or len(raw) < 44:
    sys.exit("USB-TON-E2E: FEHLER no WAV file (%d bytes)" % len(raw))
ch, rate = struct.unpack("<HI", raw[22:28])
body = raw[44:]
n = len(body) // (2 * ch)
data = struct.unpack("<%dh" % (n * ch), body[: n * ch * 2])
mono = data[0::ch]
loud = [i for i, s in enumerate(mono) if abs(s) > 2000]
if len(loud) < rate:
    sys.exit("USB-TON-E2E: FEHLER only %d loud samples of %d" % (len(loud), len(mono)))
part = mono[loud[0]:loud[0] + rate // 2]
def power(hz):
    k = 2 * math.cos(2 * math.pi * hz / rate); a = b = 0.0
    for x in part:
        a, b = x + k * a - b, a
    return a * a + b * b - k * a * b
p440, p300 = power(440), power(300)
if p440 < 50 * p300:
    sys.exit("USB-TON-E2E: FEHLER no 440 Hz in the recording (%.0f vs %.0f)" % (p440, p300))
# gaps: silence inside the tone means packets went out empty
span = mono[loud[0]:loud[-1]]
quiet = sum(1 for i in range(0, len(span) - 96, 96) if max(abs(s) for s in span[i:i + 96]) < 200)
print("USB-TON-E2E: ALLES OK (%d frames at %d Hz, 440 Hz played, %d silent blocks of 2 ms inside)" % (len(loud), rate, quiet))
PY
echo "ok    USB-TON: ALLES OK"
