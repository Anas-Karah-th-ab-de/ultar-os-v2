#!/bin/sh
# Checks the sound path of the Linux area on a Linux host (docs/archiv/integration/ultar-foreign.md, "Sound"):
# ALSA's default device as make-linux-runtime.sh writes it → ultar-sound → a stand-in for the sound
# server. One second of 44.1 kHz mono must arrive as one second of 48 kHz stereo; and what the sound
# server records must reach a program that records one second of 16 kHz mono (the microphone:
# the area's device pcm_ultar, built here with gcc and libasound2-dev). A refused app hears silence
# at the speed of a microphone, and the recording as soon as the sound server allows it.
#   sound-alsa-check.sh ULTAR_SOUND_BINARY        (root: it makes /.ultar and /.ultar-sound for the run)
#   AREA=<tree> sound-alsa-check.sh ULTAR_SOUND_BINARY   the same inside a built Linux area (chroot): its own
#                  /etc/asound.conf, its own ALSA library and the pcm_ultar that make-linux-runtime.sh built
#                  there (the area needs aplay/arecord: TEST_EXTRA=alsa-utils)
# Then the same device as a clocked speaker (one second played directly takes one second and arrives
# whole), and PulseAudio ("PulseAudio" in the same document): a program that speaks only PulseAudio
# (paplay, parecord), started as a user nobody knows with nothing but HOME and XDG_RUNTIME_DIR as in
# a cell, gets its own daemon by itself; what it plays arrives sample for sample, what the sound
# server records reaches it, and the microphone is asked for only while it records.
# Verdict lines: "SOUND-ALSA: OK", "SOUND-ALSA-MIC: OK", "SOUND-ALSA-CLOCKED: OK" and
# "SOUND-PULSE: OK" (without gcc or the ALSA headers the last three are "SKIPPED", without
# pulseaudio, paplay, parecord or setpriv the last one); without aplay (alsa-utils):
# "SOUND-ALSA: SKIPPED".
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
  [ -e "$R/dev/zero" ] || { mknod -m 666 "$R/dev/zero" c 1 5; NODE="$NODE $R/dev/zero"; }
else
  command -v aplay >/dev/null 2>&1 || { echo "SOUND-ALSA: SKIPPED (no aplay)"; exit 0; }
  IN=
  W=$(mktemp -d); C=$W
fi
[ ! -e "$R/.ultar" ] && [ ! -e "$R/.ultar-sound" ] || fail "$R/.ultar or $R/.ultar-sound exists already"
# the daemon of the PulseAudio part ends with the run
trap 'kill "$SERVER" $(cat "$W/run/pulse/pid" 2>/dev/null) 2>/dev/null || true
  rm -rf "$W" "$R/.ultar" "$R/.ultar-sound" $NODE' EXIT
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
    echo "SOUND-ALSA-MIC: SKIPPED (no gcc or libasound2-dev)"
    echo "SOUND-ALSA-CLOCKED: SKIPPED (no gcc or libasound2-dev)"
    echo "SOUND-PULSE: SKIPPED (no gcc or libasound2-dev)"; exit 0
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

# --- the clocked speaker and PulseAudio --------------------------------------------------------
# A second stand-in: any number of streams at once; it takes played sound at the speed of a card
# and notes how much arrived and which sample most; a recording stream gets the sample 0x1111.
kill "$SERVER" 2>/dev/null || true; wait "$SERVER" 2>/dev/null || true
rm -f "$R/.ultar-sound/sound.sock"
cat >"$W/server2.py" <<'PY'
import collections, os, socket, sys, threading, time
s = socket.socket(socket.AF_UNIX); s.bind(sys.argv[2]); os.chmod(sys.argv[2], 0o666); s.listen(8)
log = open(sys.argv[1], "a"); lock = threading.Lock()
def note(line):
    with lock: log.write(line + "\n"); log.flush()
def serve(c):
    hello = b""
    while len(hello) < 16: hello += c.recv(16 - len(hello))
    c.sendall(b"UASR" + bytes(4))
    said = "%s %d %d %d %d" % (hello[:4].decode(), hello[4], hello[5], hello[6], int.from_bytes(hello[8:12], "little"))
    start = time.monotonic(); n = 0; seen = collections.Counter(); odd = b""
    if hello[5] == 2:
        note("rec %s %d" % (said, hello[7]))
        try:
            while True:
                c.sendall(b"\x11\x11" * 960); n += 1; time.sleep(max(0, start + n * 0.01 - time.monotonic()))
        except OSError:
            note("recend")
        return
    while True:
        d = c.recv(1920)
        if not d: break
        n += len(d); d = odd + d; odd = d[len(d) - len(d) % 2:]
        seen.update(d[i:i + 2].hex() for i in range(0, len(d) - 1, 2))
        time.sleep(max(0, start + n / 192000 - time.monotonic()))
    del seen["0000"]
    sample, count = (seen.most_common(1) or [("-", 0)])[0]
    note("play %s %d %s %d" % (said, n, sample, count))
while True:
    c, _ = s.accept(); threading.Thread(target=serve, args=(c,), daemon=True).start()
PY
python3 -I "$W/server2.py" "$W/heard2" "$R/.ultar-sound/sound.sock" &
SERVER=$!
i=0; while [ ! -S "$R/.ultar-sound/sound.sock" ] && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
: >>"$W/heard2"
# waits until the stand-in noted a line beginning with $1 (at most $2 tenths of a second)
noted() {
  i=0; while ! grep -q "^$1" "$W/heard2" && [ $i -lt "$2" ]; do sleep 0.1; i=$((i + 1)); done
  grep "^$1" "$W/heard2" | head -1
}
python3 -I -c 'import sys
open(sys.argv[1] + "/one.raw", "wb").write(b"\x22\x22" * 96000)
open(sys.argv[1] + "/two.raw", "wb").write(b"\x33\x33" * 192000)' "$W"
START=$(date +%s%N)
$IN env $CONF timeout 20 aplay -q -D ultarout -t raw -f S16_LE -r 48000 -c 2 "$C/one.raw" \
  >"$W/aplay.log" 2>&1 || { cat "$W/aplay.log"; fail "aplay on the clocked device"; }
MS=$(( ($(date +%s%N) - START) / 1000000 ))
LINE=$(noted "play .* 2222 " 30)
echo "SOUND-ALSA-CLOCKED: $LINE, played in $MS ms"
# all of the second, sample for sample (ALSA fills its last period with silence), and in a second
[ "$(echo "$LINE" | cut -d' ' -f2-6,8-9)" = "UAS1 0 1 2 48000 2222 96000" ] || fail "the clocked device lost or changed sound"
[ "$MS" -ge 900 ] && [ "$MS" -le 2000 ] || fail "one second was played in $MS ms"
echo "SOUND-ALSA-CLOCKED: OK"

if [ -n "$R" ]; then HAVE="$R/usr/bin/pulseaudio $R/usr/bin/paplay $R/usr/bin/parecord"
else HAVE="$(command -v pulseaudio || echo /none) $(command -v paplay || echo /none) $(command -v parecord || echo /none)"; fi
for program in $HAVE "$(command -v setpriv || echo /none)"; do
  [ -x "$program" ] || { echo "SOUND-PULSE: SKIPPED (no pulseaudio, paplay, parecord or setpriv)"; exit 0; }
done
# as in a cell: a user without a name, a home and a private runtime directory, no bus, no session
APP=54321
mkdir "$W/home" "$W/run"; chmod 0700 "$W/run"; chown "$APP:$APP" "$W/home" "$W/run"; chmod 0755 "$W"
PULSE=
if [ -z "$R" ]; then
  # the area's files, from where make-linux-runtime.sh takes them
  cp "$(dirname "$0")/pulse-ultar/client.conf" "$(dirname "$0")/pulse-ultar/ultar.pa" "$W/"
  sed "s|/etc/pulse/ultar.pa|$W/ultar.pa|" "$(dirname "$0")/pulse-ultar/daemon.conf" >"$W/daemon.conf"
  PULSE="PULSE_CLIENTCONFIG=$W/client.conf PULSE_CONFIG=$W/daemon.conf"
fi
AS="$IN setpriv --reuid $APP --regid $APP --clear-groups env -i PATH=/usr/bin:/bin HOME=$C/home XDG_RUNTIME_DIR=$C/run $CONF $PULSE"
# a plain ALSA program does not start the daemon
$AS timeout 20 aplay -q -D default -t raw -f S16_LE -r 48000 -c 2 -d 1 /dev/zero >"$W/aplay.log" 2>&1 \
  || { cat "$W/aplay.log"; fail "aplay as the app"; }
[ ! -e "$W/run/pulse" ] || fail "a plain ALSA program started PulseAudio"
START=$(date +%s%N)
$AS timeout 30 paplay --raw --format=s16le --rate=48000 --channels=2 "$C/two.raw" >"$W/paplay.log" 2>&1 \
  || { cat "$W/paplay.log"; fail "paplay"; }
MS=$(( ($(date +%s%N) - START) / 1000000 ))
[ -s "$W/run/pulse/pid" ] || fail "no daemon in the app's runtime directory"
# the daemon closes the device two seconds after the last sound
LINE=$(noted "play .* 3333 " 100)
echo "SOUND-PULSE: $LINE, played in $MS ms"
[ "$(echo "$LINE" | cut -d' ' -f2-6,8-9)" = "UAS1 0 1 2 48000 3333 192000" ] || fail "PulseAudio lost or changed sound"
[ "$MS" -ge 1800 ] && [ "$MS" -le 4500 ] || fail "two seconds were played in $MS ms"
! grep -q "^rec" "$W/heard2" || fail "the microphone was asked for although nothing recorded"
$AS timeout -s INT 3 parecord --raw --format=s16le --rate=16000 --channels=1 "$C/home/mic.raw" \
  >"$W/parecord.log" 2>&1 || [ $? = 124 ] || { cat "$W/parecord.log"; fail "parecord"; }
LINE=$(noted "rec " 10)
[ "$LINE" = "rec UAS1 0 2 2 48000 0" ] || fail "wrong hello of PulseAudio's recording ($LINE)"
[ -n "$(noted recend 20)" ] || fail "the microphone was not given back when the program stopped recording"
python3 -I -c '
import sys
d = open(sys.argv[1], "rb").read()
n = len(d) // 2
v = [d[2*i:2*i+2] for i in range(n)]
first = next((i for i, x in enumerate(v) if x == b"\x11\x11"), n)
silent = sum(1 for x in v[:first] if x == b"\x00\x00")
heard = sum(1 for x in v[first:] if x == b"\x11\x11")
print("SOUND-PULSE: %d samples recorded: %d of silence (the device waits before it asks), then %d of %d as recorded" % (n, silent, heard, n - first))
# most of three seconds; the recording begins within 0.6 s and is then only what was recorded
ok = n >= 32000 and first <= 9600 and silent >= first - 400 and heard >= (n - first) - 400
sys.exit(0 if ok else 1)
' "$W/home/mic.raw" || fail "the program did not get what the sound server recorded"
echo "SOUND-PULSE: OK"
