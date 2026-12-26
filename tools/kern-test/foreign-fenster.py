#!/usr/bin/env python3
"""The window of a program from another system, used as a person uses it, on the Ultar kernel in QEMU
(foreign-app-kern.sh with HAND=1; OFFEN-PLAN 2.19, 2.20). `foreignapp --hand` installs the program through the
service and starts it through the launcher; here somebody sits at the machine: keys and pointer go through QEMU's
emulated USB keyboard and tablet, and what the window shows is read from the screen (tesseract).

   foreign-fenster.py <esp.img> <disk.img> <output prefix> <program file in the machine>

Steps, one line `FENSTER <step>: …` each: the window is on the screen (compared with the empty one) · an Android app's
name stands in its title bar, in the language of the machine (LANG_APP: en, de), and nothing was compiled at its start · typed text
stands in it · a menu opens and goes again · pulled at its corner it gets smaller and larger, and draws itself anew ·
its own close button ends the program. Last line `FOREIGN-FENSTER: ALLES OK (…)` or `FOREIGN-FENSTER: FEHLER …`.
Pictures of every step: <output prefix>-<step>.png. Environment: MEM (4096), SMP (4), WAIT (installation, 1800 s),
SPUR=<word> (the kernel logs the failing system calls of processes whose name holds it: why a program ended), or
SPUR="zustand <word>" (every 10 s what their threads wait for: where one hangs)."""
import importlib.util
import os
import re
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("apps_funktion", os.path.join(HERE, "apps-funktion.py"))
af = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(af)
Fehler = af.Fehler
MARK = af.MARK
WAIT = float(os.environ.get("WAIT", "1800"))
# a pixel belongs to the window, not to its shadow, when it differs this much from the empty screen
EDGE = 24

# The keys that answer a Windows question about text that is not saved: its first button („Yes“) has the keyboard; on to
# „No“, and pressed. (The word itself, with its underlined letter, is too small for the recogniser.)
KEYS_NO = ("tab", "spc")
# What is particular to a program: the words its window shows (none: it is there once it has drawn), the menu to open
# and a word in it, whether it takes text, the answer to its question about text that is not saved (a button, or keys),
# and what it says before its window comes (`says`), and an app's name by language (`title`; its words may differ, too).
PROGRAMS = {
    "mousepad": {"words": ["File", "Edit", "Search", "Help"], "menu": ("Edit", "Paste"), "text": True,
                 "answer": "Don't Save"},
    "npp": {"words": ["File", "Edit", "Search", "Encoding"], "menu": ("Search", "Replace"), "text": True,
            "answer": KEYS_NO},
    # WINDOWS=1: Wine's own editor
    "notepad": {"words": ["File", "Edit", "Search", "Help"], "menu": ("Search", "Replace"), "text": True,
                "answer": KEYS_NO},
    "7z": {"words": ["File", "Edit", "Favorites", "Extract"], "menu": ("Tools", "Options"), "text": False,
           "answer": None},
    # X11=1: an editor of the old kind (Motif) that knows only X11
    "x11editor": {"words": ["File", "Edit", "Search", "Help"], "menu": ("Edit", "Paste"), "text": True,
                  "answer": "No", "says": "DEV eins zwei drei vier"},
    # QT=1: an editor that draws with Qt 6
    "qteditor": {"words": ["File", "Edit", "Options", "Search"], "menu": ("Edit", "Paste"), "text": True,
                 "answer": "Discard changes"},
    # Android apps draw everything themselves: the picture counts, and that it changes under the pointer
    "org.happysanta": {"words": [], "menu": None, "text": False, "answer": None, "keys": ("ret", "down", "ret"),
                       "title": {"en": "Gravity Defied", "de": "Gravity Defied"}},
    "org.": {"words": [], "menu": None, "text": False, "answer": None},
    # they ask for a file; nobody here can choose one, and the program must hear of that (`then`: what it says after a press)
    "dateidialog": {"words": ["Press", "to", "open", "file"], "menu": None, "text": False, "answer": None,
                    "then": "DATEIDIALOG: cancelled", "title": {"en": "File dialog"}},
    "dateiprobe": {"words": {"en": ["Open", "file", "Save"], "de": ["Datei", "speichern", "Dateiprobe"]},
                   "menu": None, "text": False, "answer": None, "title": {"en": "File sample", "de": "Dateiprobe"}},
    "sprachprobe": {"words": {"en": ["This", "app", "speaks", "English"], "de": ["Diese", "App", "spricht", "Deutsch"]},
                    "menu": None, "text": False, "answer": None,
                    "title": {"en": "Language sample", "de": "Sprachprobe"}},
    # android-kern.sh STELLVERTRETER=1: a real APK whose runtime is played by a GTK 4 editor
    "asktest": {"words": ["Open", "New", "Document"], "menu": None, "text": True, "answer": "Discard"},
}


# The language of the machine and so of the program
LANG = os.environ.get("LANG_APP", "en")
# What the Android runtime writes when it compiles at the start of an app: the code belongs into the component (OFFEN-PLAN 2.23)
COMPILED = re.compile(rb"FOREIGN-APP: AUS [^\r\n]*(?:GenerateImage|dex2oat took)[^\r\n]*")
# What Wine's server says when it breaks off: its own checks, and those of the C library
BROKEN = re.compile(rb"FOREIGN-APP: AUS [^\r\n]*(?:release_object|corrupted |free\(\): |wineserver: [^\r\n]*failed)[^\r\n]*")


class Tisch(af.Machine):
    """The machine with the program's window on its screen."""

    def reply(self, pattern, seconds, at=0):
        """What the driver in the machine answered (a match of `pattern` behind `at`)."""
        end = time.time() + seconds
        rx, bad = re.compile(pattern + rb"[^\r\n]*[\r\n]"), re.compile(rb"FOREIGN-APP-KERN: FEHLER[^\r\n]*[\r\n]")
        while True:
            if (m := rx.search(self.buf, at)):
                return m
            if (m := bad.search(self.buf, at)):
                raise Fehler(m.group(0).decode("utf-8", "replace").strip())
            if time.time() > end or not self.pump(0.3) or self.p.poll() is not None:
                raise Fehler(f"no answer {pattern.decode()}")

    def tell(self, line):
        """A line to the driver in the machine; where its answer begins."""
        at = len(self.buf)
        self.p.stdin.write(line.encode() + b"\r")
        self.p.stdin.flush()
        return at

    def frame(self, name):
        """The window's box: where the screen differs clearly from the empty one. Its top is taken at its right end: on a
        program that draws its own title bar the mark of its origin stands out at the left."""
        from PIL import Image, ImageChops
        now = self.shot(name)
        pictures = [Image.frombytes("RGB", (s.w, s.h), s.px[:s.w * s.h * 3]) for s in (self.empty, now)]
        channels = ImageChops.difference(*pictures).split()
        most = ImageChops.lighter(ImageChops.lighter(channels[0], channels[1]), channels[2])
        there = most.point(lambda v: 255 if v > EDGE else 0)
        if not (box := there.getbbox()):
            return None
        right = there.crop((max(box[0], box[2] - 60), box[1], box[2], box[3])).getbbox()
        return box[0], box[1] + right[1], box[2], box[3]

    def still(self, name, seconds, fits):
        """The window's box as soon as it `fits` and stays the same for a second."""
        end, last = time.time() + seconds, None
        while True:
            box = self.frame(name)
            if box and box == last and fits(box):
                return box
            if time.time() > end:
                raise Fehler(f"{name}: the window does not come to rest as expected (last {box})")
            last = box
            self.pump(1)

    def drag(self, begin, end):
        """The left button held down from one place to the other, at a person's pace."""
        self.move(*begin)
        self.move(*begin)
        self.events([{"type": "btn", "data": {"down": True, "button": "left"}}])
        self.pump(0.2)
        for i in range(1, 13):
            self.move(*(round(a + (b - a) * i / 12) for a, b in zip(begin, end)))
        self.pump(0.3)
        self.events([{"type": "btn", "data": {"down": False, "button": "left"}}])
        self.pump(0.5)


def size(box):
    return box[2] - box[0], box[3] - box[1]


def note(step, text):
    print(f"FENSTER {step}: {text}", flush=True)


def install(m, file):
    """Installed and started by the driver in the machine; the empty screen is taken before."""
    if not m.until(af.PROMPT, 180):
        raise Fehler("no shell prompt")
    if (word := os.environ.get("SPUR")):
        m.reply(rb"(?:alle 10 s|Spur der)", 30, m.tell("spur " + (word if " " in word else f"fehler {word}")))
    m.tell(f"/bin/foreignapp --bin /bin --file {file} --groups --hand --lang {LANG}")
    m.reply(rb"FOREIGN-APP: rights ok", WAIT)
    m.empty = m.shot("0-leer")
    app = m.reply(rb"FOREIGN-APP: HAND (\S+)", 900).group(1).decode()
    note("start", f"{app} installed and started")
    return app


def drawn(m):
    """"" as soon as the window shows a picture of its own (not only an empty area), else what is there."""
    from PIL import Image
    box = m.frame("1-fenster")
    if not box or size(box)[0] < 200 or size(box)[1] < 150:
        return f"no window ({box})"
    shot = m.shot("1-fenster")
    picture = Image.frombytes("RGB", (shot.w, shot.h), shot.px[:shot.w * shot.h * 3])
    # below its title bar
    colours = picture.crop((box[0] + 8, box[1] + 48, box[2] - 8, box[3] - 8)).getcolors(1 << 24)
    most = max(n for n, _ in colours) / sum(n for n, _ in colours)
    return "" if len(colours) >= 8 and most < 0.98 else f"{len(colours)} colours, {most:.0%} one of them"


def titled(m, program):
    """An Android app's window carries the app's name, not the package's, and nothing was compiled at its start."""
    name = program["title"][LANG]
    want, read = name.lower().replace(" ", ""), []
    def there():
        read[:] = [head(m, "1-titel")]
        return want in read[0].lower().replace(" ", "")
    try:
        m.wait("", there, 60)
    except Fehler:
        raise Fehler(f"the window's title is not “{name}” (read: {read[0][:200]})") from None
    if (made := COMPILED.search(m.buf)):
        raise Fehler("compiled at the start: " + made.group(0).decode("utf-8", "replace").strip()[:200])
    note("titel", f"“{name}” ({LANG}), nothing compiled at the start")


def answers(m, program, box):
    """An app without words answers the pointer, and the keys where they mean something in it: its picture changes. What an
    app that has no line of its own above does with a press nobody here knows: that is told, not asked for."""
    before = m.shot("2-vorher")
    m.click((box[0] + box[2]) // 2, (box[1] + box[3]) // 2)
    for key in program.get("keys", ()):
        m.pump(1)
        m.key(key)
    if (then := program.get("then")):
        m.reply(rb"FOREIGN-APP: AUS [^\r\n]*" + then.encode(), 60)
        note("antwort", f"the program said “{then}”")
    known = "title" in program
    try:
        m.wait("nothing changed after a press", lambda: m.change(before, m.shot("2-eingabe"))[0] > 0.005, 60 if known else 10)
    except Fehler:
        if known:
            raise
    note("eingabe", f"the picture changed ({m.change(before, m.shot('2-eingabe'))[0]:.1%} of the screen)")


def head(m, name):
    """The words of the window's upper part (title, menus), its rows read one after the other and large: over the whole
    screen the recogniser misses small ones and those of an old program with their underlined letters."""
    box = m.frame(name)
    if not box or size(box)[0] < 200 or size(box)[1] < 150:
        return ""
    rows = (af.wide_words(f"{m.prefix}-{name}.png", (box[0], y, box[2], y + 50)) for y in range(box[1], box[1] + 100, 25))
    return " ".join(w for row in rows for w, _, _ in row)


def stands(m, name, box, phrase):
    """Whether `phrase` stands in the upper part of the window's text: its rows, read at several sizes. An old program
    writes in small dots that the recogniser reads right only at some of them."""
    _, png = m.picture(name)
    rows = [(box[0] + 2, y, box[2] - 20, y + 36) for y in range(box[1] + 40, min(box[1] + 220, box[3] - 36), 20)]
    return any(af.place_of(af.wide_words(png, row, times), phrase) for times in (2, 3, 5) for row in rows)


def cell(m):
    """What runs in the app's cell."""
    at = m.tell("wer")
    return m.reply(rb"FOREIGN-APP: WER ([^\r\n]*)", 30, at).group(1).decode()


def appears(m, program, seconds):
    """The program's window (after an installer's own windows): its words are on the screen."""
    begin, told = time.time(), 0
    while True:
        m.pump(2)
        waited = time.time() - begin
        if waited > told + 60:
            told, there = waited, cell(m)
            note("warten", f"{waited:.0f} s, in the cell: {there}")
            if there.startswith("nobody"):
                raise Fehler("the program ended before its window came")
        if program["words"]:
            text = m.read("1-fenster") + " " + head(m, "1-fenster")
            if sum(w.lower() in text.lower() for w in program["words"]) >= 3:
                break
        else:
            text = drawn(m)
            if not text:
                break
        if waited > seconds:
            raise Fehler(f"the program's window did not come (read: {text[:200]})")
    box = m.still("1-fenster", 60, lambda b: size(b)[0] > 200 and size(b)[1] > 150)
    share, _ = m.change(m.empty, m.shot("1-fenster"))
    note("bild", f"{size(box)[0]}x{size(box)[1]} at {box[0]},{box[1]}, {share:.0%} of the screen, "
         f"{time.time() - begin:.0f} s after the start")
    return box


def typed(m, program, box):
    """Text typed into the window stands in it (the first layout is the Arabic one: switched as a person does it)."""
    m.click((box[0] + box[2]) // 2, (box[1] + box[3]) // 2)
    m.pump(1)
    if program["text"]:
        m.key("meta_l+spc")
        m.pump(0.5)
        m.type(MARK)
        m.wait(f"“{MARK}” does not stand in the window", lambda: stands(m, "2-text", box, MARK), 60)
        note("eingabe", f"“{MARK}” typed and read in the window")


def menu(m, program):
    """A menu opens (a window of its own over the window) and goes with Escape."""
    title, entry = program["menu"]
    before = m.shot("3-vorher")
    m.click_word("3-vorher", title)
    m.says("3-menue", [entry], 90)
    m.key("esc")
    m.key("esc")
    m.wait("the menu stayed", lambda: m.change(before, m.shot("3-nachher"))[0] < 0.01, 20)
    note("menue", f"“{title}” opened, “{entry}” read, closed again")


def pulled(m, box):
    """Pulled at its corner the window gets smaller, then larger, and draws itself anew."""
    sizes = [size(box)]
    for name, by in (("4-kleiner", (-140, -100)), ("5-groesser", (90, 70))):
        corner = (box[2] + 3, box[3] + 3)
        want = (size(box)[0] + by[0], size(box)[1] + by[1])
        m.drag(corner, (corner[0] + by[0], corner[1] + by[1]))
        box = m.still(name, 60, lambda b, w=want: abs(size(b)[0] - w[0]) <= 24 and abs(size(b)[1] - w[1]) <= 24)
        sizes.append(size(box))
    note("groesse", " → ".join(f"{w}x{h}" for w, h in sizes))
    return box


def button(m, words):
    """Where the question's button with exactly these words is; a short word alone on the wide button of an old program is
    read only at some sizes and places, and as scattered text. `None`: not read."""
    _, png = m.picture("6-frage")
    if not (box := m.frame("6-frage")):
        return None
    want = words.split()
    for times in (3, 5, 2):
        for y in range(box[1] + 40, box[3] - 30, 10):
            found = [(w.strip("|[]()_.,").replace("\u2019", "'"), b)
                     for w, b, _ in af.wide_words(png, (box[0], y, box[2], min(y + 50, box[3])), times, 11)]
            for i in range(len(found) - len(want) + 1):
                part = found[i:i + len(want)]
                if [w for w, _ in part] == want:
                    return (part[0][1][0] + part[-1][1][2]) // 2, (part[0][1][1] + part[0][1][3]) // 2
    return None


def answered(m, answer):
    """The question answered: with the keys given, or by pressing the button with these words – again, as a person does,
    when a busy machine did not take the press."""
    if isinstance(answer, tuple):
        m.picture("6-frage")
        for key in answer:
            m.key(key)
            m.pump(0.5)
        return
    pressed = False
    for _ in range(4):
        at = button(m, answer)
        if at:
            m.click(*at)
            pressed = True
        elif pressed:
            return
        m.pump(5)
    if not pressed:
        raise Fehler(f"no button “{answer}” (read: {m.read('6-frage')[:300]})")


def closed(m, program, box):
    """The program's own close button; it ends and its window is gone."""
    note("zelle", cell(m))
    m.click(box[2] - 18, box[1] + 18)
    if program["answer"] and program["text"]:
        m.pump(3)
        answered(m, program["answer"])
    at = m.tell("zu")
    answer = m.reply(rb"FOREIGN-APP: ZU ([^\r\n]*)", 120, at).group(1).decode()
    if not answer.startswith("ended"):
        raise Fehler(f"the program did not end after its window was closed: {answer}")
    left, _ = m.change(m.empty, m.shot("7-zu"))
    if left > 0.001:
        raise Fehler(f"something of the window stayed on the screen ({left:.2%})")
    note("schliessen", "its own button closed the window and ended the program")


def whole(m):
    """Nothing the program runs on broke off on the way (Wine's server did at nearly every end while it could not signal
    the Windows processes, E-12)."""
    if (broken := BROKEN.search(m.buf)):
        raise Fehler(broken.group(0).decode("utf-8", "replace").strip())


def main():
    img, disk, prefix, file = sys.argv[1:5]
    os.environ.setdefault("MEM", "4096")
    name = os.path.basename(file)
    # (any other Android app like the one without words)
    program = next((p for key, p in PROGRAMS.items() if name.startswith(key)), None) or PROGRAMS["org." if name.endswith(".apk") else name]
    m = Tisch(img, disk, prefix, "restrict=on")
    if isinstance(program["words"], dict):
        program = {**program, "words": program["words"][LANG]}
    try:
        app = install(m, file)
        # a Windows program installs itself at its first start: the prefix, then its own installer
        box = appears(m, program, 2400 if name.endswith((".msi", ".exe")) else 900)
        if "title" in program:
            titled(m, program)
        if "says" in program:
            m.reply(b"FOREIGN-APP: AUS " + program["says"].encode(), 30)
            note("sagt", program["says"])
        if program["text"] or program["menu"]:
            typed(m, program, box)
            if program["menu"]:
                menu(m, program)
        else:
            answers(m, program, box)
        box = pulled(m, box)
        closed(m, program, box)
        whole(m)
        at = m.tell("weiter")
        m.reply(rb"FOREIGN-APP-KERN: ALLES OK", WAIT, at)
        print(f"FOREIGN-FENSTER: ALLES OK ({app}: window, input, menu, size, closed, removed)")
        return 0
    except Fehler as e:
        try:
            m.shot("fehler")
        except (OSError, ValueError):
            pass
        print(f"FOREIGN-FENSTER: FEHLER {e}")
        return 1
    finally:
        m.end()


if __name__ == "__main__":
    sys.exit(main())
