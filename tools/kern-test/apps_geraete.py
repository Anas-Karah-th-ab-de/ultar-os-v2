"""Part "ton" of tools/kern-test/apps-funktion.py: the apps' sound through the shipped sound server to an emulated
sound card, judged in the file QEMU writes what the card played into (OFFEN-PLAN 8.4, 11.18); and two sound cards on USB
in the settings, by their names (4.24)."""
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


CARD = "QEMU USB Audio"  # what QEMU's card calls itself


def two_cards(m):
    """Two sound cards of the same kind, told apart by their serial numbers only: Settings › Sound calls both by the name
    they give themselves. The chosen one is the output in use again when it comes back in another socket, and the other
    one in its old socket is not taken for it."""
    def plug(serial, port):
        m.command("device_add", driver="usb-audio", bus="xh.0", port=str(port), audiodev="still", serial=serial,
                  id="karte-" + serial)

    def pull(*serials):
        for s in serials:
            m.command("device_del", id="karte-" + s)

    def used(what, name, other):
        """The page has `name` as the output, and not `other` any more (the service looks for cards every five
        seconds)."""
        m.wait(what, lambda: other not in m.read("ton-geraet"), 60)
        m.says("ton-geraet", [name], 30)

    m.start("settings", "settings://sound")
    used("the built-in card has no name", "Line out", CARD)
    plug("A", 3)
    m.says("ton-geraet", ["for calls"], 60)  # (there is a choice only with a second device)
    plug("B", 4)
    m.pump(8)
    m.click_text("ton-geraet", "Line out")
    m.says("ton-liste", [CARD, CARD + " 2"], 30)
    m.click_text("ton-liste", CARD + " 2")
    used("the chosen card is not the output in use", CARD + " 2", "Line out")
    pull("A", "B")
    used("without the cards the built-in one does not play", "Line out", CARD)
    plug("A", 4)
    m.says("ton-geraet", ["for calls"], 60)
    m.pump(6)
    m.wait("the other card in the socket is taken for the chosen one", lambda: CARD not in m.read("ton-geraet"), 1)
    plug("B", 3)
    used("the chosen card is not known again in another socket", CARD, "Line out")
    pull("A", "B")
    return "two of a kind by name and number; the chosen one known again in another socket, the other one not taken for it"
