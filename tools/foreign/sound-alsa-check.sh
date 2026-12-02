#!/bin/sh
# Checks the sound path of the Linux area on a Linux host (docs/integration/ultar-foreign.md, "Sound"):
# ALSA's default device as make-linux-runtime.sh writes it → ultar-sound → a stand-in for the sound
# server. One second of 44.1 kHz mono must arrive as one second of 48 kHz stereo; and what the sound
# server records must reach a program that records one second of 16 kHz mono (the microphone:
# the area's device pcm_ultar, built here with gcc and libasound2-dev). A refused app hears silence
# at the speed of a microphone, and the recording as soon as the sound server allows it.
#   sound-alsa-check.sh ULTAR_SOUND_BINARY        (root: it makes /.ultar and /.ultar-sound for the run)
#   AREA=<tree> sound-alsa-check.sh ULTAR_SOUND_BINARY   the same inside a built Linux area (chroot): its own
#                  /etc/asound.conf, its own ALSA library and the pcm_ultar that make-linux-runtime.sh built
#                  there (the area needs aplay/arecord: TEST_EXTRA=alsa-utils)
# Verdict lines: "SOUND-ALSA: OK" and "SOUND-ALSA-MIC: OK" (without gcc or the ALSA headers:
# "SOUND-ALSA-MIC: SKIPPED"); without aplay (alsa-utils): "SOUND-ALSA: SKIPPED".
set -eu
BIN=${1:?path of ultar-sound}
fail() { echo "SOUND-ALSA: FEHLER – $*" >&2; exit 1; }
[ "$(id -u)" = 0 ] || fail "needs root"
[ -x "$BIN" ] || fail "no program at $BIN"
# R: the root the programs see ("" or the area); IN: how a program is started there; C: the
# directory of the run as the programs see it (W: as this script sees it)
R=${AREA:-}
NODE=
if [ -n "$R" ]; then
  [ -x "$R/usr/bin/aplay" ] || fail "no aplay in the area $R (TEST_EXTRA=alsa-utils)"
  [ -s "$R/usr/lib/ultar/alsa/libasound_module_pcm_ultar.so" ] || fail "no pcm_ultar in the area"
  IN="chroot $R"
  W=$(mktemp -d -p "$R/tmp"); C=/tmp/$(basename "$W")
  # the cells have their own /dev; the tree has none
  [ -e "$R/dev/null" ] || { mknod -m 666 "$R/dev/null" c 1 3; NODE="$R/dev/null"; }
else
  command -v aplay >/dev/null 2>&1 || { echo "SOUND-ALSA: SKIPPED (no aplay)"; exit 0; }
  IN=
  W=$(mktemp -d); C=$W
fi
[ ! -e "$R/.ultar" ] && [ ! -e "$R/.ultar-sound" ] || fail "$R/.ultar or $R/.ultar-sound exists already"
trap 'kill "$SERVER" 2>/dev/null || true; rm -rf "$W" "$R/.ultar" "$R/.ultar-sound" $NODE' EXIT
mkdir "$R/.ultar" "$R/.ultar-sound"
cp "$BIN" "$R/.ultar/ultar-sound"
# the device exactly as the Linux area has it
sed -n "/^cat >\"\$TREE\/etc\/asound.conf\" <<'ALSA'\$/,/^ALSA\$/p" "$(dirname "$0")/make-linux-runtime.sh" \
  | sed '1d;$d' >"$W/asound.conf"
grep -q 'ultar-sound play' "$W/asound.conf" || fail "no device in make-linux-runtime.sh"
cat >"$W/server.py" <<'PY'
import socket, sys
s = socket.socket(socket.AF_UNIX); s.bind(sys.argv[2]); s.listen(1)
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
# the microphone: the first question is refused (the person has not allowed it), the second
# gets the same sample again and again until the program closes
import time
log = open(sys.argv[1] + "-mic", "w")
def asked(status):
    c, _ = s.accept()
    hello = b""
    while len(hello) < 16: hello += c.recv(16 - len(hello))
    c.sendall(b"UASR" + bytes([status, 0, 0, 0]))
    rate = int.from_bytes(hello[8:12], "little")
    log.write("%s %d %d %d %d %d\n" % (hello[:4].decode(), hello[4], hello[5], hello[6], rate, hello[7])); log.flush()
    if status:
        c.close(); return
    try:
        while True:
            c.sendall(b"\x11\x11" * 960); time.sleep(0.01)
    except OSError:
        pass
asked(1); asked(0)
# once more, for the program that asks for echo cancellation
asked(0)
PY
python3 -I "$W/server.py" "$W/heard" "$R/.ultar-sound/sound.sock" &
SERVER=$!
i=0; while [ ! -S "$R/.ultar-sound/sound.sock" ] && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
head -c 88200 /dev/urandom >"$W/tone.raw"
# in the area: its own /etc/asound.conf
[ -n "$R" ] && CONF= || CONF="ALSA_CONFIG_PATH=$W/asound.conf"
$IN env $CONF aplay -q -D default -t raw -f S16_LE -r 44100 -c 1 "$C/tone.raw" \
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
# the microphone: the device as the area has it, built here
if [ -z "$R" ]; then
  if ! command -v gcc >/dev/null 2>&1 || [ ! -e /usr/include/alsa/pcm_external.h ]; then
    echo "SOUND-ALSA-MIC: SKIPPED (no gcc or libasound2-dev)"; exit 0
  fi
  gcc -O2 -fPIC -shared -Wall -Wextra -Werror -o "$W/libasound_module_pcm_ultar.so" \
    "$(dirname "$0")/alsa-ultar/pcm_ultar.c" -lasound || fail "pcm_ultar does not build"
  sed -i "s|/usr/lib/ultar/alsa/libasound_module_pcm_ultar.so|$W/libasound_module_pcm_ultar.so|" "$W/asound.conf"
fi
[ ! -s "$W/heard-mic" ] || fail "recorded before any program opened the device"
START=$(date +%s%N)
$IN env $CONF timeout 20 arecord -q -D default -t raw -f S16_LE -r 16000 -c 1 -d 3 \
  "$C/mic.raw" >"$W/arecord.log" 2>&1 || { cat "$W/arecord.log"; fail "arecord"; }
MS=$(( ($(date +%s%N) - START) / 1000000 ))
[ "$(wc -l <"$W/heard-mic")" = 2 ] || fail "the sound server was not asked twice ($(cat "$W/heard-mic"))"
read -r magic class direction channels rate echo <"$W/heard-mic"
echo "SOUND-ALSA-MIC: hello $magic class $class direction $direction channels $channels rate $rate, $(wc -c <"$W/mic.raw") bytes in $MS ms"
# class 0: media; direction 2: record
[ "$magic $class $direction $channels $rate $echo" = "UAS1 0 2 2 48000 0" ] || fail "wrong hello of the recording"
# an Android app's environment asks for echo cancellation (second line: the hello that was allowed)
[ "$(sed -n 2p "$W/heard-mic" | cut -d' ' -f6)" = 0 ] || fail "echo cancellation without being asked for"
# three seconds take three seconds: the device has the speed of a microphone
[ "$MS" -ge 2800 ] && [ "$MS" -le 4500 ] || fail "three seconds were recorded in $MS ms"
python3 -I -c '
import sys, collections
d = open(sys.argv[1], "rb").read()
n = len(d) // 2
v = [d[2*i:2*i+2] for i in range(n)]
most = collections.Counter(x.hex() for x in v).most_common(3)
first = next((i for i, x in enumerate(v) if x == b"\x11\x11"), n)
silent = sum(1 for x in v[:first] if x == b"\x00\x00")
heard = sum(1 for x in v[first:] if x == b"\x11\x11")
print("SOUND-ALSA-MIC: %d samples: %d of silence (refused), then %d of %d as recorded (most: %s)" % (n, silent, heard, n - first, most))
# about one second of silence (asked again after a second), then only the recording
ok = n >= 47000 and 12000 <= first <= 22000 and silent >= first - 400 and heard >= (n - first) - 400
sys.exit(0 if ok else 1)
' "$W/mic.raw" || fail "the program did not hear silence first and then what was recorded"
# an app whose environment asks for it (Android apps: ultar-apk-run) gets the echo taken out
$IN env $CONF ULTAR_MIC_ECHO=1 timeout 20 arecord -q -D default -t raw -f S16_LE -r 16000 -c 1 -d 1 \
  "$C/mic2.raw" >"$W/arecord.log" 2>&1 || { cat "$W/arecord.log"; fail "arecord with ULTAR_MIC_ECHO"; }
[ "$(sed -n 3p "$W/heard-mic" | cut -d' ' -f6)" = 1 ] || fail "ULTAR_MIC_ECHO=1 did not ask for echo cancellation"
echo "SOUND-ALSA-MIC: OK"
