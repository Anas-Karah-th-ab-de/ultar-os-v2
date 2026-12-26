"""Part "ton" of tools/kern-test/apps-funktion.py: the apps' sound through the shipped sound server to an emulated
sound card, judged in the file QEMU writes what the card played into (OFFEN-PLAN 8.4, 11.18); two sound cards on USB
in the settings, by their names (4.24); and music that goes from one card to another while it plays (N-166)."""
import math
import struct


def played(path):
    """What the card played: the first channel, and its rate."""
    with open(path, "rb") as f:
        raw = f.read()
    # QEMU finishes the header only on a clean exit; the fixed 44 octets are read directly
    if raw[:4] != b"RIFF" or len(raw) < 44:
        return (), 44100
    channels, rate = struct.unpack("<HI", raw[22:28])
    body = raw[44:len(raw) - (len(raw) - 44) % (2 * channels)]
    return struct.unpack(f"<{len(body) // 2}h", body)[::channels], rate


def gaps(mono, rate):
    """Seconds without a sound in `mono`, and how many pieces of them: from a millisecond on it is a gap in a tone."""
    least, run, still, pieces = rate // 1000, 0, 0, 0
    for x in mono:
        run = run + 1 if abs(x) <= 64 else 0
        if run >= least:
            still += least if run == least else 1
            pieces += run == least
    return still / rate, pieces


def heard(path, hz):
    """Seconds in which `hz` is what the card played (in steps of 0.1 s): well above its neighbours; `None`: any
    sound."""
    mono, rate = played(path)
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
GAPS = 2  # most gaps in ten seconds of music that moved here (N-166: there were 19)


def choice(m, buttons):
    """The button in the row of the output: the name of the one in use stands below the page's title, too (CI 25.12.2026:
    the click went there, the list stayed closed). `None` while there is only one, its name is no button then."""
    at = m.find("ton-geraet", "Output device")
    if not at:
        return None
    s, (x, y) = m.shot("ton-geraet"), (at[0] + 80, at[1])  # what the words lie on, right of them
    lies_on = s.px[(y * s.w + x) * 3:(y * s.w + x) * 3 + 3]
    found = buttons(s, x, s.w, y - 24, y + 24, lies_on)
    # (at the height of the words: in the light theme only the button's edge is of another colour)
    return ((found[0][0] + found[0][1]) // 2, y) if found else None


def open_list(m, buttons, *names):
    """The list of the outputs with `names` in it. A list that is open stays as it is: one from before the service had
    seen a card is closed and opened again."""
    def there():
        at = choice(m, buttons)
        if not at:
            return False
        m.click(*at)
        m.pump(0.7)
        if all(m.find("ton-liste", name) for name in names):
            return True
        m.key("esc")
        return False

    m.wait(f"not in the list of the outputs: {names}", there, 40)


def two_cards(m, buttons):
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
    m.wait("no choice with a second device", lambda: choice(m, buttons), 60)
    plug("B", 4)
    m.pump(6)
    open_list(m, buttons, CARD, CARD + " 2")
    m.click_text("ton-liste", CARD + " 2")
    used("the chosen card is not the output in use", CARD + " 2", "Line out")
    pull("A", "B")
    used("without the cards the built-in one does not play", "Line out", CARD)
    plug("A", 4)
    m.wait("no choice with a second device", lambda: choice(m, buttons), 60)
    m.pump(6)
    m.wait("the other card in the socket is taken for the chosen one", lambda: CARD not in m.read("ton-geraet"), 1)
    plug("B", 3)
    used("the chosen card is not known again in another socket", CARD, "Line out")
    pull("A", "B")
    return "two of a kind by name and number; the chosen one known again in another socket, the other one not taken for it"


def moves(m, first, second, buttons):
    """Music that plays goes on in another card: `first` and `second` are the files of the two. The page of the settings
    that moved it stays open, asks the sound service all the time and watches the microphone: that broke the music up
    (N-166, G1 on 25 December 2026: two thirds of it were silence)."""
    m.command("device_add", driver="usb-audio", bus="xh.0", port="3", audiodev="zweite", serial="U", id="karte-U")
    m.start("media", "files://media-music/umzug.wav")
    m.wait("no music at the built-in card", lambda: heard(first, 523) >= 2, 30)
    m.start("settings", "settings://sound")
    m.says("ton-geraet", ["Output device"], 30)
    open_list(m, buttons, CARD)
    m.click_text("ton-liste", CARD)
    m.wait("no music at the other card", lambda: heard(second, None) >= 2, 60)
    m.pump(4)
    for _ in range(3):  # (a host that is busy lets the machine stand still now and then, but not every ten seconds)
        m.pump(10)
        mono, rate = played(second)
        still, pieces = gaps(mono[-10 * rate:], rate)
        if len(mono) >= 10 * rate and pieces <= GAPS:
            break
    m.command("device_del", id="karte-U")
    found = f"{still * 1000:.0f} ms of ten seconds at the other card silent, in {pieces} pieces"
    m.wait(found, lambda: len(mono) >= 10 * rate and pieces <= GAPS, 0)
    return found
