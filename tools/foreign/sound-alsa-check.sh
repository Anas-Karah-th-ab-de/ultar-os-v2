#!/bin/sh
# Checks the sound path of the Linux area on a Linux host (docs/integration/ultar-foreign.md, "Sound"):
# ALSA's default device as make-linux-runtime.sh writes it → ultar-sound → a stand-in for the sound
# server. One second of 44.1 kHz mono must arrive as one second of 48 kHz stereo.
#   sound-alsa-check.sh ULTAR_SOUND_BINARY        (root: it makes /.ultar and /.ultar-sound for the run)
# Verdict line: "SOUND-ALSA: OK"; without aplay (alsa-utils): "SOUND-ALSA: SKIPPED".
set -eu
BIN=${1:?path of ultar-sound}
fail() { echo "SOUND-ALSA: FEHLER – $*" >&2; exit 1; }
[ "$(id -u)" = 0 ] || fail "needs root"
[ -x "$BIN" ] || fail "no program at $BIN"
command -v aplay >/dev/null 2>&1 || { echo "SOUND-ALSA: SKIPPED (no aplay)"; exit 0; }
[ ! -e /.ultar ] && [ ! -e /.ultar-sound ] || fail "/.ultar or /.ultar-sound exists already"
W=$(mktemp -d)
trap 'kill "$SERVER" 2>/dev/null || true; rm -rf "$W" /.ultar /.ultar-sound' EXIT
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
