#!/usr/bin/env bash
# The sound card driven by a process (SECURITY-AUDIT V-07, docs/archiv/integration/ton-treiber.md): the
# switch \ultar\treiberprozess names QEMU's intel-hda 8086:2668, the kernel binds no driver to it, and
# ultar-tontreiber drives it through /dev/ultar/pci behind VT-d and interrupt remapping; the running
# streams of /dev/ultar/pcm cross the sound bridge (kernel/ultar-kern/src/svcdev/pci/ton.rs).
#
#  1. the kernel console starts the driver with the one right device_handle (`treiberprozess`);
#     tonproz warte: the card is ready behind it, nobody else gets the controller;
#     pcmtest: 2 s of 440 Hz at the card's pace and recording at the same time (QEMU's silent
#     backend records silence) – the check of pcm-e2e.sh, now through the process;
#     tonproz absturz: SIGKILL to the driver – the node stays without driver (ENODEV), the kernel
#     stops the controller; the driver started again takes it over and pcmtest passes again;
#  2. the same with QEMU's WAV backend: the tone the program wrote is in what the card played;
#  3. counter-check without the IOMMU: the kernel cannot isolate the controller and keeps gen-hda,
#     the driver process finds nothing to take, pcmtest passes through the kernel driver;
#  4. QEMU's AC97 (8086:2415) instead of intel-hda: the same process drives it over its I/O ports
#     and its line interrupt; the tone is in QEMU's WAV file, crash and restart, then both ways
#     (the WAV backend records nothing), and without the IOMMU the kernel keeps gen-ac97, both ways.
# Needs the image of `IMG=1 bash scripts/build-kern.sh`. Verdict line: TON-TREIBER: ALLES OK.
# Log: $TON_TREIBER_LOG (default out/ton-treiber.log).
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${TON_TREIBER_LOG:-out/ton-treiber.log}"
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/ton-treiber.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
mkdir -p "$(dirname "$LOG")"
source tools/kern-test/gate-bin.sh; gate_bin ton-treiber "${TON_TREIBER_TARGET:-$SCRATCH/target}" -p ultar-tontreiber
gate_bin ton-treiber "${TON_TREIBER_TARGET:-$SCRATCH/target}" -p ultar-call --example pcmtest
cp "$IMG" "$SCRATCH/esp.img"
# room for the driver: the CI image also carries the compositor (static, large), which this gate does
# not use - the image of the CI runner ran full ("Disk full" at mcopy) before it had 128 MiB
mdel -i "$SCRATCH/esp.img" ::/bin/ultar-compositor ::/bin/ultar-compositor-testclient 2>/dev/null || true
mcopy -i "$SCRATCH/esp.img" "$BIN/ultar-tontreiber" "$BIN/examples/pcmtest" ::/bin/ \
  || { echo "FAIL  ton-treiber: driver and pcmtest not copied into the image (full?)"; exit 1; }
mmd -i "$SCRATCH/esp.img" ::/ultar 2>/dev/null || true
printf '8086:2668\n' > "$SCRATCH/treiberprozess"
mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
START="treiberprozess /bin/ultar-tontreiber 8086:fffd"
CARD="-device intel-hda -device hda-duplex,audiodev=snd"
IOMMU=(MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on"
  DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on")
qrun() { # <log> <audiodev> <commands...>
  local log=$1 audio=$2; shift 2
  env "${IOMMU[@]}" QARGS="-audiodev $audio $CARD" SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 1200 \
    python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "$@" > "$log" 2>&1 || true
}
fail=0
want() { # <log> <count> <text>
  local n; n=$(grep -acF -- "$3" "$1" || true)
  if [ "$n" = "$2" ]; then echo "ok    ton-treiber: $3 (x$n)"; else echo "FAIL  ton-treiber: $3 (x$n, erwartet $2)"; fail=1; fi
}
# 1. driver, sound both ways, crash and restart
qrun "$LOG" "none,id=snd" "$START" "/bin/tonproz warte" "/bin/pcmtest" "/bin/tonproz absturz" \
  "$START" "/bin/tonproz warte" "/bin/pcmtest" "/bin/tonproz liste pcm spielt=ja nimmt_auf=ja ausgang=line-out eingang=line-in" \
  "zeige /proc/ultar/pci-griffe"
want "$LOG" 1 "TONPROZ-LISTE: ALLES OK"
want "$LOG" 1 "-> benutzermodus (treiberprozess, /dev/ultar/pci)"
want "$LOG" 2 "nur das recht device_handle"
want "$LOG" 2 "(ausgabe und eingabe, treiberprozess, tonbruecke)"
want "$LOG" 2 "TONPROZ-WARTE: ALLES OK"
want "$LOG" 2 "PCM: ALLES OK"
want "$LOG" 1 "TONPROZ-ABSTURZ: ALLES OK"
for expect in "interrupt remapping on at" "freigegeben: bus-master aus, meldungen aus" "hda gebunden: codec 0"; do
  if grep -aqF -- "$expect" "$LOG"; then echo "ok    ton-treiber: $expect"; else echo "FAIL  ton-treiber: $expect"; fail=1; fi
done
if grep -aqF -- "-> gen-hda" "$LOG"; then echo "FAIL  ton-treiber: the kernel driver took the controller"; fail=1; fi
# 2. what the card played: QEMU writes it into a WAV file (no input there)
qrun "$LOG.wav" "wav,id=snd,path=$SCRATCH/out.wav" "$START" "/bin/tonproz warte" "/bin/pcmtest --output-only"
want "$LOG.wav" 1 "PCM: ALLES OK"
python3 - "$SCRATCH/out.wav" <<'PY' || fail=1
import math, struct, sys
raw = open(sys.argv[1], "rb").read() if __import__("os").path.exists(sys.argv[1]) else b""
if raw[:4] != b"RIFF" or len(raw) < 44:
    sys.exit("FAIL  ton-treiber: no WAV file (%d bytes)" % len(raw))
ch, rate = struct.unpack("<HI", raw[22:28])
body = raw[44:]
n = len(body) // (2 * ch)
mono = struct.unpack("<%dh" % (n * ch), body[: n * ch * 2])[0::ch]
loud = [i for i, s in enumerate(mono) if abs(s) > 2000]
if len(loud) < rate:
    sys.exit("FAIL  ton-treiber: only %d loud samples of %d in the WAV file" % (len(loud), len(mono)))
part = mono[loud[0]:loud[0] + rate // 2]
def power(hz):
    k = 2 * math.cos(2 * math.pi * hz / rate); a = b = 0.0
    for x in part:
        a, b = x + k * a - b, a
    return a * a + b * b - k * a * b
if power(440) < 50 * power(300):
    sys.exit("FAIL  ton-treiber: no 440 Hz in what the card played")
print("ok    ton-treiber: 440 Hz in what the card played (%d loud frames)" % len(loud))
PY
# 3. counter-check: without VT-d the kernel keeps its driver, the process has nothing to take
env MACHINE="q35" DEV="virtio-blk-pci" QARGS="-audiodev none,id=snd $CARD" SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 600 \
  python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "$START" "/bin/pcmtest" \
  "/bin/tonproz liste pcm spielt=ja nimmt_auf=ja ausgang=line-out eingang=line-in" > "$LOG.ohne" 2>&1 || true
for expect in "-> gen-hda (werkstatt) ok" "behaelt der kern) - nichts zu tun" "PCM: ALLES OK" "TONPROZ-LISTE: ALLES OK"; do
  if grep -aqF -- "$expect" "$LOG.ohne"; then echo "ok    ton-treiber ohne iommu: $expect"; else echo "FAIL  ton-treiber ohne iommu: $expect"; fail=1; fi
done
if grep -aqF -- "-> benutzermodus" "$LOG.ohne"; then echo "FAIL  ton-treiber ohne iommu: controller handed over without isolation"; fail=1; fi
# 4. AC'97: the switch names QEMU's AC97, the window of the service (8086:fffd) covers it
printf '8086:2415\n' > "$SCRATCH/treiberprozess"
mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
CARD="-device AC97,audiodev=snd"
qrun "$LOG.ac97" "wav,id=snd,path=$SCRATCH/ac97.wav" "$START" "/bin/tonproz warte" "/bin/pcmtest --output-only" \
  "/bin/tonproz absturz" "$START" "/bin/tonproz warte" "/bin/pcmtest --output-only" "zeige /proc/ultar/pci-griffe"
want "$LOG.ac97" 2 "(ausgabe und eingabe, treiberprozess, tonbruecke)"
want "$LOG.ac97" 2 "ac97 gebunden: codec"
want "$LOG.ac97" 2 "TONPROZ-WARTE: ALLES OK"
want "$LOG.ac97" 2 "PCM: ALLES OK"
want "$LOG.ac97" 1 "TONPROZ-ABSTURZ: ALLES OK"
want "$LOG.ac97" 2 "leitungsunterbrechung"
if grep -aqF -- "-> gen-ac97" "$LOG.ac97"; then echo "FAIL  ton-treiber ac97: the kernel driver took the controller"; fail=1; fi
python3 - "$SCRATCH/ac97.wav" <<'PY' || fail=1
import math, struct, sys, os
raw = open(sys.argv[1], "rb").read() if os.path.exists(sys.argv[1]) else b""
if raw[:4] != b"RIFF" or len(raw) < 44:
    sys.exit("FAIL  ton-treiber ac97: no WAV file (%d bytes)" % len(raw))
ch, rate = struct.unpack("<HI", raw[22:28])
mono = struct.unpack("<%dh" % (len(raw[44:]) // (2 * ch) * ch), raw[44:44 + len(raw[44:]) // (2 * ch) * ch * 2])[0::ch]
loud = [i for i, s in enumerate(mono) if abs(s) > 2000]
if len(loud) < rate:
    sys.exit("FAIL  ton-treiber ac97: only %d loud samples of %d in the WAV file" % (len(loud), len(mono)))
part = mono[loud[0]:loud[0] + rate // 2]
def power(hz):
    k = 2 * math.cos(2 * math.pi * hz / rate); a = b = 0.0
    for x in part:
        a, b = x + k * a - b, a
    return a * a + b * b - k * a * b
if power(440) < 50 * power(300):
    sys.exit("FAIL  ton-treiber ac97: no 440 Hz in what the card played")
print("ok    ton-treiber ac97: 440 Hz in what the card played (%d loud frames)" % len(loud))
PY
qrun "$LOG.ac97-ein" "none,id=snd" "$START" "/bin/tonproz warte" "/bin/pcmtest"
want "$LOG.ac97-ein" 1 "ac97 gebunden: codec"
want "$LOG.ac97-ein" 1 "PCM: ALLES OK"
env MACHINE="q35" DEV="virtio-blk-pci" QARGS="-audiodev none,id=snd $CARD" SMP="${SMP:-2}" WAIT="${WAIT:-120}" timeout 600 \
  python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "$START" "/bin/pcmtest" > "$LOG.ac97-ohne" 2>&1 || true
for expect in "-> gen-ac97 (werkstatt) ok" "behaelt der kern) - nichts zu tun" "PCM: ALLES OK"; do
  if grep -aqF -- "$expect" "$LOG.ac97-ohne"; then echo "ok    ton-treiber ac97 ohne iommu: $expect"; else echo "FAIL  ton-treiber ac97 ohne iommu: $expect"; fail=1; fi
done
# the kernel's clock (OFFEN-PLAN 7.28): pcmtest judges the card's pace against it. On a loaded KVM host the TSC
# calibration at the PIT once measured up to 21 % too high, the guest's clock ran that much slow and pcmtest saw
# 58 000 instead of 48 000 frames/s; now each boot reports its calibration, and the six boots must agree within 2 %.
# QEMU's PIT runs on the host's CLOCK_MONOTONIC. Where that clock itself is slewed (WSL2 keeps adjusting it: measured
# 2391..2434 MHz against 2400.00 of CLOCK_MONOTONIC_RAW, 23.12.2026) the boots see different clocks: 5 % there
python3 - "$LOG" "$LOG.wav" "$LOG.ohne" "$LOG.ac97" "$LOG.ac97-ein" "$LOG.ac97-ohne" <<'PY' || fail=1
import os, platform, re, sys, time
def slew():
    """How far the host's CLOCK_MONOTONIC runs off its raw clock, the largest of ten looks."""
    worst = 0.0
    for _ in range(10):
        m, r = time.clock_gettime(time.CLOCK_MONOTONIC), time.clock_gettime(time.CLOCK_MONOTONIC_RAW)
        time.sleep(0.1)
        m, r = time.clock_gettime(time.CLOCK_MONOTONIC) - m, time.clock_gettime(time.CLOCK_MONOTONIC_RAW) - r
        worst = max(worst, abs(m / r - 1))
    return worst
off = slew()
limit = 0.05 if off > 0.002 or "microsoft" in platform.release().lower() else 0.02
khz = []
for f in sys.argv[1:]:
    m = re.search(rb"\[tsc\] (\d+) kHz, geeicht: ([^\r\n]*)", open(f, "rb").read()) if os.path.exists(f) else None
    if not m:
        sys.exit("FAIL  ton-treiber: no [tsc] line in %s" % f)
    khz.append(int(m.group(1)))
    print("      %s: tsc %d kHz (%s)" % (os.path.basename(f), khz[-1], m.group(2).decode(errors="replace")))
spread = (max(khz) - min(khz)) / min(khz)
if spread > limit:
    sys.exit("FAIL  ton-treiber: the TSC calibration differs by %.1f %% between the boots (limit %.0f %%)" % (spread * 100, limit * 100))
print("ok    ton-treiber: one TSC rate in all boots (spread %.2f %%, limit %.0f %%, host clock off by %.2f %%)" % (spread * 100, limit * 100, off * 100))
PY
if grep -aqiE "kernel panic|PANIK" "$LOG" "$LOG.wav" "$LOG.ohne" "$LOG.ac97" "$LOG.ac97-ohne"; then echo "FAIL  ton-treiber: panic"; fail=1; fi
grep -aE "^(FEHLER) |tontreiber: " "$LOG" | sed 's/^/      /' | tail -12
if [ "$fail" = 0 ]; then echo "TON-TREIBER: ALLES OK"; else echo "TON-TREIBER: FEHLER (log: $LOG)"; exit 1; fi
