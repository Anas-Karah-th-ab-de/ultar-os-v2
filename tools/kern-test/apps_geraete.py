"""Part "ton" of tools/kern-test/apps-funktion.py: the apps' sound through the shipped sound server to an emulated
sound card, judged in the file QEMU writes what the card played into (OFFEN-PLAN 8.4, 11.18)."""
import math
import struct


def heard(path, hz):
    """Seconds in which `hz` is what the card played (in steps of 0.1 s): well above its neighbours; `None`: any
    sound."""
    with open(path, "rb") as f:
        raw = f.read()
    # QEMU finishes the header only on a clean exit; the fixed 44 octets are read directly
    if raw[:4] != b"RIFF" or len(raw) < 44:
        return 0.0
    channels, rate = struct.unpack("<HI", raw[22:28])
    body = raw[44:len(raw) - (len(raw) - 44) % (2 * channels)]
    mono = struct.unpack(f"<{len(body) // 2}h", body)[::channels]
    step, found = rate // 10, 0

    def power(part, f):
        k, a, b = 2 * math.cos(2 * math.pi * f / rate), 0.0, 0.0
        for x in part:
            a, b = x + k * a - b, a
        return a * a + b * b - k * a * b

    for at in range(0, len(mono) - step, step):
        part = mono[at:at + step]
        if max(map(abs, part)) < 1000:
            continue
        if hz is None or power(part, hz) > 20 * max(power(part, hz * 0.7), power(part, hz * 1.4), 1.0):
            found += 1
    return found / 10


def expected_sound(app):
    """What the sound server answers this app at each socket: its own plays, nobody records unasked, no other
    socket lets it in (it closes before the reply)."""
    want = {}
    for own in ("browser", "media", "camera"):
        for way in ("play", "record"):
            mine = app == own
            want[f"sound:app.{own}:{way}"] = ("closed" if not mine else
                                              "granted" if way == "play" and own != "camera" else "refused:Denied")
    return want
