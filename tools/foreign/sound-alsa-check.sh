#!/bin/sh
# Checks the sound path of the Linux area on a Linux host (docs/integration/ultar-foreign.md, "Sound"):
# ALSA's default device as make-linux-runtime.sh writes it → ultar-sound → a stand-in for the sound
# server. One second of 44.1 kHz mono must arrive as one second of 48 kHz stereo; and what the sound
# server records must reach a program that records one second of 16 kHz mono (the microphone:
# ALSA → FIFO /tmp/.ultar-mic ← ultar-sound feed ← sound server).
#   sound-alsa-check.sh ULTAR_SOUND_BINARY        (root: it makes /.ultar and /.ultar-sound for the run)
# Verdict lines: "SOUND-ALSA: OK" and "SOUND-ALSA-MIC: OK"; without aplay (alsa-utils):
# "SOUND-ALSA: SKIPPED".
set -eu
BIN=${1:?path of ultar-sound}
fail() { echo "SOUND-ALSA: FEHLER – $*" >&2; exit 1; }
[ "$(id -u)" = 0 ] || fail "needs root"
[ -x "$BIN" ] || fail "no program at $BIN"
command -v aplay >/dev/null 2>&1 || { echo "SOUND-ALSA: SKIPPED (no aplay)"; exit 0; }
[ ! -e /.ultar ] && [ ! -e /.ultar-sound ] || fail "/.ultar or /.ultar-sound exists already"
[ ! -e /tmp/.ultar-mic ] || fail "/tmp/.ultar-mic exists already"
W=$(mktemp -d)
APP=
trap 'kill "$SERVER" $APP 2>/dev/null || true; pkill -x ultar-sound 2>/dev/null || true
  rm -rf "$W" /.ultar /.ultar-sound /tmp/.ultar-mic' EXIT
mkdir /.ultar /.ultar-sound
cp "$BIN" /.ultar/ultar-sound
# the device exactly as the Linux area has it
sed -n "/^cat >\"\$TREE\/etc\/asound.conf\" <<'ALSA'\$/,/^ALSA\$/p" "$(dirname "$0")/make-linux-runtime.sh" \
  | sed '1d;$d' >"$W/asound.conf"
grep -q 'ultar-sound play' "$W/asound.conf" || fail "no device in make-linux-runtime.sh"
cat >"$W/server.py" <<'PY'
import socket, sys
s = socket.socket(socket.AF_UNIX); s.bind("/.ultar-sound/sound.sock"); s.listen(1)
c, _ = s.accept()
hello = b""
while len(hello) < 16: hello += c.recv(16 - len(hello))
c.sendall(b"UASR" + bytes([0, 0, 0, 0]))
n = 0
while True:
    d = c.recv(65536)
    if not d: break
    n += len(d)
rate = int.from_bytes(hello[8:12], "little")
open(sys.argv[1], "w").write("%s %d %d %d %d %d\n" % (hello[:4].decode(), hello[4], hello[5], hello[6], rate, n))
# the microphone: a recording stream gets the same sample again and again until it is closed
c, _ = s.accept()
hello = b""
while len(hello) < 16: hello += c.recv(16 - len(hello))
c.sendall(b"UASR" + bytes([0, 0, 0, 0]))
rate = int.from_bytes(hello[8:12], "little")
open(sys.argv[1] + "-mic", "w").write("%s %d %d %d %d\n" % (hello[:4].decode(), hello[4], hello[5], hello[6], rate))
import time
try:
    while True:
        c.sendall(b"\x11\x11" * 1920); time.sleep(0.02)
except OSError:
    pass
PY
python3 -I "$W/server.py" "$W/heard" &
SERVER=$!
i=0; while [ ! -S /.ultar-sound/sound.sock ] && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
head -c 88200 /dev/urandom >"$W/tone.raw"
ALSA_CONFIG_PATH="$W/asound.conf" aplay -q -D default -t raw -f S16_LE -r 44100 -c 1 "$W/tone.raw" \
  >"$W/aplay.log" 2>&1 || { cat "$W/aplay.log"; fail "aplay"; }
i=0; while [ ! -s "$W/heard" ] && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
[ -s "$W/heard" ] || fail "nothing reached the sound server"
read -r magic class direction channels rate bytes <"$W/heard"
echo "SOUND-ALSA: hello $magic class $class direction $direction channels $channels rate $rate, $bytes bytes"
# class 0: media; direction 1: play
[ "$magic $class $direction $channels $rate" = "UAS1 0 1 2 48000" ] || fail "wrong hello"
# one second of 48 kHz stereo is 192000 bytes; ALSA fills its last period with silence
[ "$bytes" -ge 190000 ] && [ "$bytes" -le 240000 ] || fail "$bytes bytes are not one second"
echo "SOUND-ALSA: OK"
# the microphone: the FIFO and its feeder as the launcher starts them before an app
/.ultar/ultar-sound mic -- sleep 600 &
APP=$!
i=0; while [ ! -p /tmp/.ultar-mic ] && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
[ -p /tmp/.ultar-mic ] || fail "no FIFO"
sleep 0.3
[ "$(pgrep -x ultar-sound | wc -l)" = 1 ] || fail "no feeder beside the app"
[ ! -e "$W/heard-mic" ] || fail "recorded before any program opened the device"
ALSA_CONFIG_PATH="$W/asound.conf" timeout 20 arecord -q -D default -t raw -f S16_LE -r 16000 -c 1 -d 1 \
  "$W/mic.raw" >"$W/arecord.log" 2>&1 || { cat "$W/arecord.log"; fail "arecord"; }
read -r magic class direction channels rate <"$W/heard-mic" || fail "no recording stream was asked for"
echo "SOUND-ALSA-MIC: hello $magic class $class direction $direction channels $channels rate $rate, $(wc -c <"$W/mic.raw") bytes"
# class 0: media; direction 2: record
[ "$magic $class $direction $channels $rate" = "UAS1 0 2 2 48000" ] || fail "wrong hello of the recording"
python3 -I -c '
import sys
d = open(sys.argv[1], "rb").read()
n = len(d) // 2
same = sum(1 for i in range(n) if d[2*i:2*i+2] == b"\x11\x11")
import collections
most = collections.Counter(d[2*i:2*i+2].hex() for i in range(n)).most_common(4)
print("SOUND-ALSA-MIC: %d samples, %d as recorded (most: %s)" % (n, same, most))
sys.exit(0 if n >= 15000 and same * 10 >= n * 8 else 1)
' "$W/mic.raw" || fail "the program did not hear what was recorded"
# the feeder ends with its app
kill "$APP"; sleep 1
[ "$(pgrep -x ultar-sound | wc -l)" = 0 ] || fail "the feeder outlived its app"
echo "SOUND-ALSA-MIC: OK"
