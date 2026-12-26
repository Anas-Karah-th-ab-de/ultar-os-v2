#!/usr/bin/env python3
"""What the everyday system apps really do on the Ultar kernel in QEMU (tools/kern-test/apps-funktion.sh).

apps-e2e.sh shows that every app starts with a window; here each app is used as a person uses it: keys and pointer
go through QEMU's emulated USB keyboard and tablet, the windows are read from the screen (tesseract), and what an
app claims is checked where it counts – in the files, the processes and the settings' store, asked as root outside
the app's cell through `appstest --konsole` (system/core/ultar-launcher/examples/appstest/konsole.rs).

   apps-funktion.py <esp.img> <data disk> <output prefix> <part> …

Parts:
   funktion    every app's work (editor, Files, terminal, pictures, PDF, media, tasks, browser, settings)
   kaputt      a damaged file of every kind: a message, the app lives
   voll        the data partition full while something is saved: a message, the old file whole, saved afterwards
   absturz     every app killed (SIGSEGV, SIGKILL): the compositor lives, nothing is left, the app starts again
   speicher    memory of every app at rest, and CYCLES × open and close without a leak
   auswahl     the real Files window as the picker: an app opens, saves and saves as over `launcher.pick`, a setting
               gets a folder (OFFEN-PLAN 9.1, 9.2a)
   zweites     something more opened while the app runs (OFFEN-PLAN 2.7): a second document in a window and process of
               its own – also with the apps of the phone, sheet and doc (EDITION=phone) –, a link in the browser that runs
   neustart    the machine restarted over the same data disk: what was saved is still there
   laden       the Store with signed catalogues on USB sticks: an app installed (declined, then confirmed with the
               administrator's password in the system dialog), opened, updated, removed; a stick of an unknown
               publisher and a package that is not the catalogue's are refused; without room the Store says so before
               the password, frees temporary files and installs (OFFEN-PLAN 2.6a, 2.6b)
   fremd       apps from other systems with the real service and the Linux area on a disk of its own (FREMD_DISK; OFFEN-PLAN
               2.20): a .deb opened in Files with its sheet, declined and confirmed in the system dialog, opened; its page
               in Settings, a folder allowed with the administrator's password, the app removed; between them the check for a
               device (tools/foreign/geraet-fremd.sh); a GTK 4 program asks for a file (9.6d)
   dienste     drives and phone with the services behind them: a stick (FAT, ext4) refused while in use,
               ejected, mounted, pulled and read from outside; a call rings in the system dialog's band, is
               answered, the phone app shows it and dials one itself
   ton         the shipped sound server and a sound card: who is let in at which socket, from inside the cells;
               the media player's and the browser's sound arrives at the card (OFFEN-PLAN 8.4, 11.18); two cards on
               USB go by their names, and the chosen one is known again in another socket (4.24); music that plays
               goes on without a gap in another card (N-166; `umzug` runs this alone)
   kamera      the camera app with the shipped camera service and a USB camera (kamera-usb.py): asked once, the live
               picture, a photo in the person's pictures, the camera off again (OFFEN-PLAN 11.18)
   rechte      every app's cell measured from inside (examples/appsprobe.rs) against its manifest and the policy
One line `FUNKTION <part> <app>: OK …` / `FEHLER …` per app and part, last line `APPS-FUNKTION: ALLES OK (…)`.
Environment: MEM (3072), SMP (4), CYCLES (50), APPS_ONLY (parts funktion and fremd only)."""
import hashlib
import http.server
import importlib.util
import io
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import wave

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..")
sys.path.insert(0, os.path.join(ROOT, "tools", "vm"))
sys.path.insert(0, HERE)
import apps_geraete  # noqa: E402
import screen_text  # noqa: E402

_spec = importlib.util.spec_from_file_location("vmware_input", os.path.join(ROOT, "tools", "vm", "vmware-input.py"))
vmin = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(vmin)
vmin.QCODE.update({":": "shift+semicolon", "_": "shift+minus"})

PROMPT = rb"ultar-kern[^\n>]*> "
WORK = "/data/at"
AREAS = "/data/ultar/areas"  # as in the image (examples/appstest.rs moves everything else)
DANGER, ACCENT = vmin._dark("danger", "accent")
PROTECTED = vmin._dark("protected")[0]
MARK = "Ultar 4711"  # what the test writes
ONLY = os.environ.get("APPS_ONLY", "").split()


class Fehler(Exception):
    """A step did not do what it should."""


def wide_words(png, box, times=3, mode=6):
    """The words of a strip of the screen (as `screen_text.words`), three `times` as large, English only; `mode`: how
    tesseract looks at it (6: a block of text, 11: words scattered anywhere)."""
    from PIL import Image, ImageOps
    x0, y0, _, _ = box
    strip = ImageOps.autocontrast(Image.open(png).convert("L").crop(box))
    strip.resize((strip.width * times, strip.height * times)).save(png + ".row.png")
    out = subprocess.run(["tesseract", png + ".row.png", "-", "-l", "eng", "--psm", str(mode), "tsv"],
                         capture_output=True, text=True, timeout=120).stdout
    found = []
    for f in (line.split("\t") for line in out.splitlines()[1:]):
        if len(f) == 12 and f[11].strip():
            x, y, w, h = (int(v) // times for v in f[6:10])
            found.append((f[11].strip(), (x0 + x, y0 + y, x0 + x + w, y0 + y + h), float(f[10])))
    return found


def button_words(png, s, box=None):
    """The word in every button with an edge or a colour of its own (as `screen_text.words`, the box is the button's):
    tesseract takes the edge for letters or leaves the word out, so what is inside is read by itself. In a sheet `box` is
    needed: what the button lies on."""
    from PIL import Image, ImageOps
    left, above, right, below = box or (0, 0, s.w, s.h)
    areas, open_ = [], []
    for y in range(max(0, above), min(below, s.h), 4):
        runs, still = edged(s, max(0, left), min(right, s.w), y), []
        for x0, x1, top in open_:
            same = next((r for r in runs if abs(r[0] - x0) <= 2 and abs(r[1] - x1) <= 2), None)
            if same:
                runs.remove(same)
                still.append((x0, x1, top))
            elif 12 <= y - top <= 56:
                areas.append((x0, top, x1, y))
        open_ = still + [(x0, x1, y) for x0, x1 in runs]
    found, image = [], Image.open(png).convert("L")
    for box in areas:
        x0, y0, x1, y1 = box
        inside = ImageOps.autocontrast(image.crop((x0 + 8, y0, x1 - 8, y1)))
        inside.resize((inside.width * 3, inside.height * 3)).save(png + ".button.png")
        out = subprocess.run(["tesseract", png + ".button.png", "-", "-l", "eng", "--psm", "7"],
                             capture_output=True, text=True, timeout=120).stdout
        found += [(w, box, 0.0) for w in out.split()]
    return found


def edged(s, x0, x1, y, ground=None):
    """The runs in row `y` that are not of the ground they lie on (the commonest colour of the row, if none is
    named), 40–220 pixels wide: (x0, x1)."""
    row = [s.px[(y * s.w + x) * 3:(y * s.w + x) * 3 + 3] for x in range(x0, x1)]
    ground = ground or max(set(row), key=row.count)
    runs, start = [], None
    for x, p in enumerate(row + [ground]):
        other = any(abs(p[k] - ground[k]) > 3 for k in range(3))
        if other and start is None:
            start = x
        elif not other and start is not None:
            if 40 <= x - start <= 220:
                runs.append((x0 + start, x0 + x))
            start = None
    return runs


def place_of(found, phrase):
    """The centre of `phrase` among those words, or None. Tesseract leaves out a space now and then (“Allowonce”, CI
    25.12.2026): the same letters in fewer words are the phrase, too."""
    want = phrase.lower().split()
    parts = [found[i:i + n] for n in range(len(want), 0, -1) for i in range(len(found) - n + 1)]
    for part in parts:
        words = [f[0].lower() for f in part]
        if len(part) == len(want) and all(map(str.__contains__, words, want)) or "".join(want) in "".join(words):
            return (part[0][1][0] + part[-1][1][2]) // 2, (part[0][1][1] + part[0][1][3]) // 2
    return None


class Machine(vmin.Vm):
    """The test image with the emulated keyboard and tablet, the serial console as command line."""

    #: the fixed address and the router: one of 11.7.7.96/29, so that this computer (11.7.7.2) is behind the router and
    #: not a device of the local network
    address = "11.7.7.100/29 11.7.7.99"

    def __init__(self, img, disk, prefix, net, extra=(), card="virtio-net-pci,netdev=n"):
        self.dir = tempfile.mkdtemp(prefix="ultar-apps-fn-")
        self.qmp_path = os.path.join(self.dir, "qmp")
        shutil.copy(vmin.VARS, os.path.join(self.dir, "vars.fd"))
        kvm = os.access("/dev/kvm", os.R_OK | os.W_OK)
        # the data disk without the host's flushes: its image was made a moment ago, and the machine's first flush would make
        # a busy host write all its gigabytes at once (the kernel gives up a request after 10 s); what the machine wrote
        # is there for the next one all the same
        args = ["qemu-system-x86_64", "-machine", "q35", "-accel", "kvm" if kvm else "tcg", "-cpu", "max",
                "-m", os.environ.get("MEM", "3072"), "-smp", os.environ.get("SMP", "4"), "-display", "none",
                "-no-reboot", "-vga", "std",
                "-drive", f"if=pflash,format=raw,readonly=on,file={vmin.CODE}",
                "-drive", f"if=pflash,format=raw,file={self.dir}/vars.fd",
                "-drive", f"file={img},if=none,id=b,format=raw,snapshot=on", "-device", "virtio-blk-pci,drive=b",
                "-drive", f"file={disk},if=none,id=c,format=raw,cache=unsafe", "-device", "virtio-blk-pci,drive=c",
                "-netdev", net if net.startswith("dgram,") else f"user,id=n,{net}", "-device", card,
                "-device", "qemu-xhci,id=xh", "-device", "usb-kbd,bus=xh.0", "-device", "usb-tablet,bus=xh.0",
                "-qmp", f"unix:{self.qmp_path},server,nowait", "-serial", "stdio", *extra]
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                  env=dict(os.environ, TMPDIR=self.dir))
        self.buf, self.qmp, self.size, self.bt = b"", None, (0, 0), None
        self.log, self.prefix = open(prefix + ".log", "wb"), prefix
        self.n = 0

    def boot(self, command):
        if not self.until(PROMPT, 120):
            raise Fehler("no shell prompt")
        self.p.stdin.write(f"ipfest {self.address}\r".encode())
        self.p.stdin.flush()
        if not self.until(rb"\[netz\] fest[^\r\n]*[\r\n]", 60):
            raise Fehler("no fixed address")
        self.p.stdin.write(command.encode() + b"\r")
        self.p.stdin.flush()
        if not self.until(rb"APPTEST: (KONSOLE|FEHLER[^\r\n]*)[\r\n]", 300) or b"APPTEST: FEHLER" in self.buf:
            raise Fehler("the driver did not start: " + self.tail(rb"APPTEST: FEHLER[^\r\n]*"))
        self.shot("leer")

    def tail(self, pattern):
        found = re.findall(pattern, self.buf)
        return found[-1].decode("utf-8", "replace") if found else "no answer"

    def ask(self, command, seconds=60):
        """A command to the driver: (ok, last line, lines)."""
        self.n += 1
        tag = f"K{self.n}".encode()
        at = len(self.buf)
        self.p.stdin.write(f"@{self.n} {command}\r".encode())
        self.p.stdin.flush()
        end = time.time() + seconds
        last = re.compile(tag + rb"= (ok|fehler) ?([^\r\n]*)[\r\n]")
        while True:
            m = last.search(self.buf, at)
            if m:
                break
            if time.time() > end or not self.pump(0.05):
                raise Fehler(f"no answer to `{command}`")
        lines = [x.decode("utf-8", "replace") for x in
                 re.findall(tag + rb"\| ([^\r\n]*)[\r\n]", self.buf[at:m.end()])]
        return m.group(1) == b"ok", m.group(2).decode("utf-8", "replace"), lines

    def sh(self, line, seconds=60):
        return self.ask("sh " + line, seconds)[2]

    def must(self, command, seconds=60):
        ok, text, lines = self.ask(command, seconds)
        if not ok:
            raise Fehler(f"`{command}`: {text} {' / '.join(lines[-3:])}")
        return text, lines

    def wait(self, what, test, seconds=10):
        """Until `test()` gives something; its value."""
        end = time.time() + seconds
        while True:
            value = test()
            if value:
                return value
            if time.time() > end:
                raise Fehler(what)
            self.pump(0.2)

    # the screen
    def picture(self, name):
        return self.shot(name), f"{self.prefix}-{name}.png"

    def change(self, a, b):
        """Share of the screen that differs, and the box of it."""
        from PIL import Image, ImageChops
        im = [Image.frombytes("RGB", (s.w, s.h), s.px[:s.w * s.h * 3]) for s in (a, b)]
        diff = ImageChops.difference(*im).convert("L").point(lambda v: 255 if v else 0)
        return diff.histogram()[255] / (a.w * a.h), diff.getbbox()

    def read(self, name):
        """The words on the screen, one line."""
        _, png = self.picture(name)
        return " ".join(w for w, _, _ in screen_text.words(png, (0, 0, *self.size), psm=11))

    def says(self, name, words, seconds=10):
        """Until every one of `words` is on the screen."""
        begin, aside = time.time(), False
        end = begin + seconds
        while True:
            text = screen_text.norm(self.read(name))
            low = text.lower().replace(" ", "")
            missing = [w for w in words if screen_text.norm(w).lower().replace(" ", "") not in low]
            if missing and time.time() > begin + 3:
                if not aside:
                    aside = self.aside()
                s, png = self.picture(name)
                missing = [w for w in missing if not self.in_rows(png, lambda ws, w=w: place_of(ws, w))]
                buttons_ = button_words(png, s) if missing else []
                missing = [w for w in missing if not place_of(buttons_, w)]
            if not missing:
                return text
            if time.time() > end:
                raise Fehler(f"not on the screen: {missing} (read: {text[:300]})")
            self.pump(0.5)

    def aside(self):
        """The pointer into the corner: its picture covers a few letters of what it last clicked near (CI 25.12.2026:
        “alt.rar”)."""
        self.move(self.size[0] - 2, self.size[1] - 2)
        self.pump(0.3)
        return True

    def find(self, name, phrase, box=None):
        """The centre of `phrase` on the screen (or in `box` of it), `None` when it is not there."""
        for aside in (False, True):
            if aside:
                self.aside()
            s, png = self.picture(name)
            at = (screen_text.find(png, phrase, box or (0, 0, *self.size))
                  or self.in_rows(png, lambda ws: place_of(ws, phrase), box)
                  or place_of(button_words(png, s, box), phrase))
            if at:
                return at
        return None

    def row_of(self, name, word):
        """The strip of the screen around `word`, `None` when it is not there."""
        at = self.find(name, word)
        return at and (0, max(0, at[1] - 24), self.size[0], min(self.size[1], at[1] + 48))

    def row(self, name, word, seconds=60):
        """[`row_of`], as soon as the word is there."""
        end = time.time() + seconds
        while not (row := self.row_of(name, word)):
            if time.time() > end:
                raise Fehler(f"“{word}” is not on the screen (read: {self.read(name)[:300]})")
            self.pump(1)
        return row

    def click_text(self, name, phrase, box=None):
        at = self.find(name, phrase, box)
        if at is None:
            raise Fehler(f"“{phrase}” is not on the screen (read: {self.read(name)[:300]})")
        self.click(*at)

    def in_rows(self, png, look, box=None):
        """What `look` finds in the words of one row of the screen (or of `box`) after the other: tesseract leaves words
        out of the whole screen that it reads in their row, large, in one language."""
        x0, y0, x1, y1 = box or (0, 0, *self.size)
        rows = (wide_words(png, (x0, y, x1, min(y1, y + 70))) for y in range(y0, y1 - 30, 40))
        return next((x for x in map(look, rows) if x), None)

    def click_word(self, name, word, beside=None, first=None):
        """Clicks exactly `word` (a button; a regular expression for one with the focus ring, which tesseract
        misreads), the one in the row of the word `beside`; `first` runs right before the click."""
        for aside in (False, True):
            if aside:
                self.aside()
            s, png = self.picture(name)
            words = screen_text.words(png, (0, 0, *self.size))
            row = [b[1] for w, b, _ in words if beside and beside in w]

            def fits(found, row=row):
                return [b for w, b, _ in found
                        if re.fullmatch(word, w.strip("|[]()….")) and (not beside or row and abs(b[1] - row[-1]) < 24)]

            hits = fits(words) or self.in_rows(png, fits) or fits(button_words(png, s))
            if hits:
                break
        if not hits:
            raise Fehler(f"no button “{word}” (read: {' '.join(w for w, _, _ in words)[:300]})")
        if first:
            first()
        self.click((hits[-1][0] + hits[-1][2]) // 2, (hits[-1][1] + hits[-1][3]) // 2)

    def click_filled(self, name, colour):
        """The widest area filled with `colour`: a main button (tesseract does not always read its dark word)."""
        s, runs = self.shot(name), []
        for y in range(0, s.h, 2):
            row, begin = s.px[y * s.w * 3:(y + 1) * s.w * 3], None
            for x in range(0, s.w + 2, 2):
                fits = x < s.w and all(abs(row[x * 3 + k] - colour[k]) <= 8 for k in range(3))
                if fits and begin is None:
                    begin = x
                elif not fits and begin is not None:
                    runs.append((x - begin, begin, y))
                    begin = None
        wide, left, _ = max(runs, default=(0, 0, 0))
        if wide < 60:
            raise Fehler("no filled button")
        # its first and last line (between them it may be shaded): the click goes to the middle
        ys = [y for w, x, y in runs if abs(x - left) < 16 and abs(w - wide) < 32]
        self.click(left + wide // 2, (min(ys) + max(ys)) // 2)

    def click_danger(self, name):
        """The lowest button in the colour of danger (tesseract does not read its red word)."""
        s = self.shot(name)
        rows = []
        for y in range(0, s.h, 2):
            row = s.px[y * s.w * 3:(y + 1) * s.w * 3]
            rows += [(x, y) for x in range(0, s.w, 2)
                     if all(abs(row[x * 3 + k] - DANGER[k]) <= 24 for k in range(3))]
        if len(rows) < 20:
            raise Fehler("no button in the colour of danger")
        low = max(y for _, y in rows)
        rows = [(x, y) for x, y in rows if y > low - 40]
        xs, ys = [x for x, _ in rows], [y for _, y in rows]
        self.click((min(xs) + max(xs)) // 2, (min(ys) + max(ys)) // 2)

    def scroll(self, notches):
        """The wheel, over the middle of the screen."""
        self.move(self.size[0] * 3 // 5, self.size[1] // 2)  # (the side bar is at the left)
        for _ in range(notches):
            for down in (True, False):
                self.events([{"type": "btn", "data": {"down": down, "button": "wheel-down"}}])
            self.pump(0.1)
        self.pump(0.5)

    def roll(self, name):
        """One notch of the wheel, until the list has moved and rests: a loaded machine rolls late, and a place read
        before that is another one at the click (“ext4” was “Format only” by then, 25.12.2026). At its end it stays."""
        self.move(self.size[0] * 3 // 5, self.size[1] // 2)  # (what lies under it changes its look: before, not after)
        self.pump(0.5)
        last, moved, end = self.shot(name), False, time.time() + 6
        self.scroll(1)
        while time.time() < end:
            now = self.shot(name)
            still = self.change(last, now)[0] < 0.01  # (a caret that blinks is less)
            if moved and still:
                return
            moved, last = moved or not still, now
            self.pump(0.3)

    def roll_to(self, name, phrase, most=15):
        """Rolls, a notch at a time, until `phrase` can be read in the middle of the screen: its place."""
        w, h = self.size
        for _ in range(most):
            _, png = self.picture(name)
            at = place_of(wide_words(png, (w // 4, h // 4, w * 3 // 4, h * 3 // 4)), phrase)
            if at:
                return at
            self.roll(name)
        at = self.find(name, phrase)
        if at is None:
            raise Fehler(f"“{phrase}” does not come up by rolling (read: {self.read(name)[:300]})")
        return at

    # the apps
    def start(self, app, uri=""):
        before = self.shot("vorher")
        text, _ = self.must(f"start {app} {uri}".strip())
        pid = int(re.search(r"pid=(\d+)", text).group(1))

        def window():
            now = self.shot("fenster")
            share, box = self.change(before, now)
            return bool(box) and (box[2] - box[0]) * (box[3] - box[1]) > 0.1 * now.w * now.h and share > 0.03

        self.wait(f"{app}: no window", window, 30)
        self.pump(0.6)
        return pid

    def stop(self, app):
        self.must(f"stop {app}")
        self.pump(0.3)

    def state(self, app):
        return dict(p.split("=", 1) for p in self.must(f"stand {app}")[0].split() if "=" in p)

    def close(self):
        """The driver stops the services, then the machine is switched off."""
        try:
            self.ask("ende", 5)
            self.until(rb"APPTEST: (ALLES OK|FEHLER)", 30)
        except Fehler:
            pass
        self.end()


def cat(m, path):
    ok, _, lines = m.ask(f"sh cat '{path}'")
    return "\n".join(lines) if ok else None


def ls(m, path):
    return m.sh(f"ls -A '{path}' 2>/dev/null")


def latin(m):
    """The first layout of the image is the Arabic one: the other one, as a person switches it."""
    m.start("terminal")
    for _ in range(3):
        m.type("echo abc")
        m.key("ret")
        text = m.read("belegung")
        if "abc" in text:
            m.stop("terminal")
            return
        m.key("meta_l+spc")
        m.pump(0.5)
    raise Fehler(f"no Latin keyboard layout ({text})")


# ---- funktion ----------------------------------------------------------------------------------------------------

def new_document(m):
    """The editor with an empty document in front: the tabs of its last window come back (OFFEN-PLAN 11.2)."""
    m.start("editor")
    m.key("ctrl+t")
    m.pump(0.5)


def editor(m):
    new_document(m)
    m.type(MARK)
    m.key("ctrl+s")
    m.says("editor-name", ["Save as", "File name"])
    m.key("ctrl+a")
    m.type("notiz.txt")
    m.key("ret")
    file = f"{AREAS}/documents/notiz.txt"
    m.wait("the file was not written", lambda: cat(m, file) == MARK)
    m.stop("editor")
    m.start("editor", "files://documents/notiz.txt")
    m.says("editor-wieder", [MARK.split()[1]])
    m.key("ctrl+end")
    m.type(" plus")
    m.key("ctrl+s")
    m.wait("the second save did not arrive", lambda: cat(m, file) == MARK + " plus")
    # unsaved text in a second tab, the window killed: both are there at the next start, without a file named
    m.key("ctrl+t")
    m.type("ungesichert 88")
    m.pump(6)  # (the copy is written at once, the list of tabs every 5 s)
    m.stop("editor")
    m.start("editor")
    m.says("editor-sitzung", ["notiz.txt", "ungesichert 88"])
    m.key("ctrl+pgup")
    m.says("editor-sitzung-davor", [MARK.split()[1] + " plus"])
    m.key("ctrl+pgdn")
    m.key("ctrl+w")
    m.says("editor-reiter-frage", ["Save changes"])
    m.key("shift+tab")  # “Save” has the focus, “Don't save” is before it
    m.key("ret")
    m.pump(1)
    if "ungesichert" in m.read("editor-reiter-zu"):
        raise Fehler("the tab given up is still there")
    return "typed, named, saved, opened again, changed, saved; two tabs back after a kill, one closed"


def files(m):
    doc = f"{AREAS}/documents"
    m.start("files", "files://documents")
    m.key("ctrl+2")  # the list: names in rows, plain to read
    m.says("files-ordner", ["notiz"])
    m.key("ctrl+shift+n")
    m.wait("no new folder", lambda: "New folder" in ls(m, doc))
    m.pump(0.5)
    m.key("ctrl+a")
    m.type("projekt")
    m.key("ret")
    m.wait("not renamed", lambda: "projekt" in ls(m, doc) and "New folder" not in ls(m, doc))
    # copy the note into the folder
    m.click_text("files-notiz", "notiz")
    m.key("ctrl+c")
    m.click_text("files-projekt", "projekt")
    m.key("ret")
    m.says("files-im-ordner", ["empty"])
    m.key("ctrl+v")
    m.wait("not copied", lambda: "notiz.txt" in ls(m, doc + "/projekt"))
    if cat(m, doc + "/projekt/notiz.txt") != cat(m, doc + "/notiz.txt"):
        raise Fehler("the copy is not the same")
    # rename the copy, put it into the trash, take it back
    m.pump(0.5)
    m.click_text("files-kopie", "notiz")
    m.key("f2")
    m.pump(0.5)
    m.key("ctrl+a")
    m.type("kopie.txt")
    m.key("ret")
    m.wait("the copy was not renamed", lambda: ls(m, doc + "/projekt") == ["kopie.txt"])
    m.pump(0.5)
    m.click_text("files-zweite", "kopie")
    m.key("delete")
    m.wait("not in the trash", lambda: ls(m, doc + "/projekt") == [])
    m.key("ctrl+z")
    m.wait("not taken back", lambda: ls(m, doc + "/projekt") == ["kopie.txt"])
    # search in the folder above: the note is found by what is written in it, the folder is not
    m.key("alt+up")
    m.pump(1)
    m.key("ctrl+f")
    m.type("4711")
    text = m.says("files-suche", ["15B"])  # its size: tesseract does not read the marked name reliably
    m.wait(f"the search shows everything (read: {text[:200]})", lambda: "projekt" not in m.read("files-suche"), 5)
    return "folder made, renamed, copied, renamed, trashed, taken back, searched"


def rar_open(m, shot, phrase):
    """Files in the downloads, in its list (tesseract reads the names of its rows best): the archive `phrase` opened."""
    m.start("files", "files://downloads")
    m.key("ctrl+2")
    m.pump(0.5)
    m.click_text(shot, phrase)
    m.key("ret")


def rar(m):
    """Files' unpacker, a program of its own without rights, started from Files' cell on this kernel (9.8a)."""
    folder = f"{AREAS}/downloads"
    rar_open(m, "rar-ordner", "alt.rar")
    want = {"metin.txt": "b14594733702bf311a0315d07ad6ecac1a09c7e2d970675caf2651723bf0898e",
            "metin2.txt": "3f06f5f38653d44e00f7ff828f34ccc9959abbf1f87e3e0942f68e09323a82c9"}

    def sums():
        lines = m.sh(f"cd {folder}/alt 2>/dev/null && sha256sum metin.txt metin2.txt 2>/dev/null")
        return {x.split()[1]: x.split()[0] for x in lines if len(x.split()) == 2}

    m.wait(f"not unpacked: {ls(m, folder)} {sums()}", lambda: sums() == want, 40)
    if m.sh("pidof ultar-unrar"):
        raise Fehler("the unpacker still runs")
    # a set of parts: the unpacker reads the others through the folder Files hands over
    m.stop("files")
    rar_open(m, "rar-satz", "satz.part1")
    whole = "3e8cac7e90f5dc4fce0fd5403384bccbdd290abcd2ae706529e4f918986b6afb"
    m.wait(f"the set was not unpacked: {ls(m, folder)}",
           lambda: whole in " ".join(m.sh(f"sha256sum {folder}/satz/big.bin 2>/dev/null")), 40)
    # of the date the archive says, not of today (rar_satz.py; the kernel keeps it, fdtest zeit)
    m.wait(f"another date: {m.sh(f'stat -c %Y {folder}/satz/big.bin')}",
           lambda: m.sh(f"stat -c %Y {folder}/satz/big.bin") == ["1299215168"], 5)
    # damaged: said, nothing left behind
    m.must(f"sh cd {folder} && head -c 9000 alt.rar > defekt.rar && chown 805:836 defekt.rar && chmod 660 defekt.rar")
    m.stop("files")
    rar_open(m, "rar-defekt", "defekt.rar")
    m.says("rar-beschaedigt", ["archive is damaged"], 15)
    # what was whole before the break stays (an empty folder here), never a piece of a file
    if any("metin" in x for x in ls(m, folder + "/defekt")) or m.state("files")["state"] != "running":
        raise Fehler(f"a damaged archive left a piece of a file: {ls(m, folder + '/defekt')}")
    return ("a RAR archive and a set of parts unpacked byte for byte and with its date, a damaged one is said to be "
            "damaged and leaves no piece of a file; " + rar_gross(m, folder))


def rar_gross(m, folder):
    """The largest dictionary the unpacker takes (256 MiB, rar_gross.py) fits into the memory of Files' cell beside the
    app; a larger one is refused with its reason instead of being called damaged, and nothing is ended for memory."""
    m.stop("files")
    rar_open(m, "rar-gross", "gross.rar")
    whole = "ccefbc9323e7d6fb7b9a5dbd0206e2a423a19459ce074059c5ff2554901a8a53"
    m.wait(f"the large dictionary was not unpacked: {ls(m, folder)}",
           lambda: whole in " ".join(m.sh(f"sha256sum {folder}/gross/gross.bin 2>/dev/null")), 120)
    group = m.sh("find /sys/fs/cgroup -type d | grep -E '/(files|app-files)$' | head -1")[0]
    peak, bound = (int(m.sh(f"cat {group}/memory.{x}")[0]) >> 20 for x in ("peak", "max"))
    if not 256 < peak < bound:
        raise Fehler(f"memory of the cell: peak {peak} MiB of {bound} MiB")
    # (a short list: every name in it is read)
    m.must(f"sh cd {folder} && rm -r gross* alt* satz* defekt*")
    m.stop("files")
    rar_open(m, "rar-mega", "mega.rar")
    m.says("rar-speicher", ["more memory"], 15)
    m.must(f"sh rm {folder}/mega.rar")
    return f"a dictionary of 256 MiB unpacked with {peak} of the cell's {bound} MiB, one of 512 MiB refused with its reason"


def terminal(m):
    m.start("terminal")
    m.type("echo antwort-4711")
    m.key("ret")
    m.says("terminal-echo", ["antwort-4711"])
    m.type("mkdir terminalordner")
    m.key("ret")
    m.wait("mkdir made no folder", lambda: "terminalordner" in ls(m, f"{AREAS}/home"))
    m.key("ctrl+l")
    m.type("busybox expr 1200 - 34")
    m.key("ret")
    m.says("terminal-programm", ["1166"])
    return "built-in commands, a folder made, a program's output"


def images(m):
    m.start("images", "files://media-pictures/bild.png")
    m.says("images-auf", ["BILD", "bild.png"])
    m.key("pgdn")
    m.says("images-naechstes", ["ZWEITES"])
    return "picture shown, next picture of the folder"


def pdf(m):
    m.start("pdf", "files://documents/plain3.pdf")
    m.pump(1)
    a = m.shot("pdf-seite1")
    for _ in range(3):
        m.key("pgdn")
    m.pump(1)
    if m.change(a, m.shot("pdf-seite2"))[0] < 0.005:
        raise Fehler("paging changed nothing")
    return "document shown, paged"


def media(m):
    m.start("media", "files://media-music/ton.wav")
    m.says("media-auf", ["ton"])
    return "sound file opened"


def tasks(m):
    m.start("terminal")
    m.start("tasks")
    m.says("tasks-liste", ["Processes", "terminal"], 20)
    m.click_text("tasks-feld", "Search processes")
    m.type("terminal")
    m.pump(2.5)
    m.click_text("tasks-treffer", "ultar-terminal")
    m.click_danger("tasks-gewaehlt")
    m.says("tasks-frage", ["The app is closed"])
    m.click_danger("tasks-frage")
    m.wait("the terminal still runs", lambda: m.state("terminal")["state"] not in ("running", "stopping"))
    return "processes listed and searched, an app ended after the question"


def manual(m):
    m.start("manual")
    m.says("manual-start", ["Handbook", "is an operating system"])
    m.click_text("manual-suche", "Search the")
    m.type("recovery")
    m.pump(1)
    m.key("ret")
    m.says("manual-treffer", ["recovery", "two system areas"])
    m.click_text("manual-suche", "recovery")
    m.key("ctrl+a")
    m.type("xqxqxq")
    m.says("manual-nichts", ["No section has these words"])
    return "sections shown, search finds and says when nothing fits"


# Apps whose work needs a service or a device this image does not have: they must say so and stay usable.
# (the Store has no --lang in its manifest: it speaks the system's language, set to English for it; with the
# publisher's key of the part laden in the image and no stick its page says that it has no catalogue yet)
WITHOUT = {"disks": ["No drive service"], "camera": ["No camera"], "remote": ["No device to look at"],
           "phone": ["Sign in"], "store": ["No apps from this source yet"]}


def without(m, app):
    if app == "store":
        m.must("setze region.language en")
        m.pump(2)  # the launcher hears of the change a moment later
    m.start(app)
    # (the Store asks its server first and gives up after 20 s, apps/ultar-store/src/online_https.rs)
    m.says("ohne-" + app, WITHOUT[app], 40 if app == "store" else 20)
    if app == "store":
        m.must("setze region.language ar")
    return f"without its service or device it says “{WITHOUT[app][0]}”"


def settings(m):
    m.start("settings", "settings://appearance")
    m.says("settings-seite", ["Appearance", "Light"], 15)
    # the choice of the row "Theme" (its hint ends with "interface:"), then the light one in its list
    m.click_word("settings-wahl", "Dark", beside="interface:")
    m.says("settings-liste", ["Light"])
    m.click_text("settings-hell", "Light")
    m.wait("the setting did not reach the store",
           lambda: any("light" in x for x in m.sh(f"grep -r 'appearance.theme' {WORK}/data/settings")))
    return "appearance.theme light written"


def browser(m):
    m.start("browser")
    m.key("ctrl+l")
    m.type(SITE + "/seite.html")
    m.key("ret")
    m.says("browser-seite", ["LOKALE SEITE"], 20)
    # the image without WebKit's bundle shows pages with the reader engine: it downloads nothing and must say so
    m.key("ctrl+l")
    m.type(SITE + "/paket.bin")
    m.key("ret")
    m.says("browser-datei", ["octet-stream"], 20)
    return "local page shown; a file that is no page: said so (downloads are the full engine's, not in this image)"


FUNKTION = {"editor": editor, "files": files, "rar": rar, "terminal": terminal, "images": images, "pdf": pdf,
            "media": media, "tasks": tasks, "manual": manual, "browser": browser, "settings": settings,
            **{app: (lambda m, app=app: without(m, app)) for app in WITHOUT}}

# ---- auswahl -----------------------------------------------------------------------------------------------------

def pickers(m):
    """The processes of Files (none runs besides a picker in this part)."""
    return " ".join(m.sh("pidof ultar-files")).split()


def framed(m, name):
    """The window has the compositor's security frame: long lines of the protected colour (tesseract does not read
    the header's words in it)."""
    s = m.shot(name)
    lines = 0
    for y in range(s.h):
        row = s.px[y * s.w * 3:(y + 1) * s.w * 3]
        if sum(all(abs(row[x * 3 + k] - PROTECTED[k]) <= 8 for k in range(3)) for x in range(0, s.w, 4)) > 60:
            lines += 1
    return lines >= 2


def picker(m, name, words):
    m.says(name, words, 20)
    # the window is the system's choice for the app that asked, no app can draw this (9.2b)
    m.wait("the picker has no security frame", lambda: framed(m, name), 5)
    m.pump(0.5)


def picker_gone(m, what):
    m.wait(f"{what}: the picker is still there", lambda: not pickers(m), 15)
    m.pump(0.5)


def buttons(s, x0, x1, y0, y1, ground=None):
    """The buttons between the edges as (x0, x1, y), from the left: areas 40–220 pixels wide that are not of the
    ground they lie on (tesseract does not read the words of these small buttons)."""
    rows = [[(a, b, y) for a, b in edged(s, x0, x1, y, ground)] for y in range(y0, y1, 2)]
    most = max(map(len, rows), default=0)
    rows = [r for r in rows if most and len(r) == most]
    return rows[len(rows) // 2] if rows else []


def frame_of(m, name):
    """The picker's window: what the security frame encloses."""
    s = m.shot(name)
    green = [(x, y) for y in range(0, s.h, 2) for x in range(0, s.w, 2)
             if all(abs(s.px[(y * s.w + x) * 3 + k] - PROTECTED[k]) <= 8 for k in range(3))]
    if not green:
        raise Fehler("the picker has no security frame")
    xs, ys = [x for x, _ in green], [y for _, y in green]
    return min(xs), min(ys), max(xs), max(ys)


def choose_file(m, name, phrase):
    """Clicks a file in the picker, never its name in the title of a window behind it (CI 25.12.2026)."""
    m.click_text(name, phrase, frame_of(m, name))


def press(m, name, which):
    """A button of the bar at the lower edge of the picker or of a system dialog: 0 the one that chooses, 1 “Cancel”,
    2 the name field beside it (from the bar's end, which is at the right: a window reads in the direction of its
    language)."""
    left, _, right, low = frame_of(m, name)
    s = m.shot(name)
    # the bar's own colour: the name field beside the buttons is wider than what shows of the bar
    corner = ((low - 8) * s.w + right - 8) * 3
    found = buttons(s, left + 4, right - 4, low - 60, low - 8, s.px[corner:corner + 3])
    if len(found) < 2:
        raise Fehler(f"no button {which} in the picker's bar: {found}")
    # as high as the main button's middle: an outlined one is found by its first and last line only
    main = [y for y in range(low - 60, low - 8, 2)
            if any(abs(a - found[-1][0]) < 8 for a, _ in edged(s, left + 4, right - 4, y, s.px[corner:corner + 3]))]
    x0, x1, _ = found[-1 - min(which, 1)]
    m.click((x0 + x1) // 2 if which < 2 else x0 - 80, (main[0] + main[-1]) // 2)


def press_beside(m, name, phrase):
    """The button at the end of the row in which `phrase` stands (tesseract makes signs of the frame around it)."""
    row = m.row_of(name, phrase)
    found = buttons(m.shot(name), 0, m.size[0], row[1], row[3]) if row else []
    if not found:
        raise Fehler(f"no button beside “{phrase}” (read: {m.read(name)[:300]})")
    x0, x1, y = found[-1]
    m.click((x0 + x1) // 2, y)


def save_as(m, name, file):
    m.key("ctrl+shift+s")
    picker(m, name, ["Save a file"])
    press(m, name, 2)
    m.key("ctrl+a")
    m.type(file)
    m.pump(0.5)
    press(m, name, 0)


def pick_editor(m):
    if framed(m, "auswahl-ohne"):
        raise Fehler("a security frame without a picker")
    doc = f"{AREAS}/documents"
    m.must(f"sh cd {doc} && printf 'gewaehlt 4711' > auswahl.txt && chown 805:836 auswahl.txt && chmod 660 auswahl.txt")
    new_document(m)
    # cancelled: the window goes, the app stays as it was
    m.key("ctrl+o")
    picker(m, "auswahl-abbruch", ["Choose a file in"])
    asked = pickers(m)
    if not asked:
        raise Fehler("the window is no picker of its own")
    # the editor waits behind it: what is typed does not reach its document (its title would get the mark)
    m.type("xq")
    text = m.read("auswahl-getippt")
    if re.search(r"[•*] ?New document|editor [•*]", text):
        raise Fehler(f"the waiting app got keys: {text[:80]}")
    m.click_text("auswahl-gesperrt", "New document")
    m.pump(1)
    if pickers(m) != asked or not framed(m, "auswahl-gesperrt"):
        raise Fehler("a click on the waiting app put the picker away")
    press(m, "auswahl-abbruch", 1)
    picker_gone(m, "cancelled")
    # opened to edit: the chosen file itself, saved whole through the launcher
    m.key("ctrl+o")
    picker(m, "auswahl-oeffnen", ["Choose a file in"])
    m.key("ctrl+2")
    m.pump(0.5)
    choose_file(m, "auswahl-oeffnen", "auswahl")
    m.pump(0.5)
    press(m, "auswahl-gewaehlt", 0)
    picker_gone(m, "chosen")
    m.says("auswahl-offen", ["auswahl.txt", "4711"])
    m.key("ctrl+end")
    m.type(" neu")
    m.key("ctrl+s")
    m.wait(f"not saved into the chosen file: {cat(m, doc + '/auswahl.txt')!r}",
           lambda: cat(m, doc + "/auswahl.txt") == "gewaehlt 4711 neu")
    # "save as": a new file where the person says; later saves go into it
    m.type(" kopie")
    save_as(m, "auswahl-speichern", "auswahl-zwei.txt")
    picker_gone(m, "saved as")
    m.wait("the new file was not written", lambda: cat(m, doc + "/auswahl-zwei.txt") == "gewaehlt 4711 neu kopie")
    if cat(m, doc + "/auswahl.txt") != "gewaehlt 4711 neu":
        raise Fehler("“save as” changed the file it came from")
    # a name that exists: asked first; “Cancel” changes nothing, “Replace” replaces
    save_as(m, "auswahl-gibt-es", "auswahl.txt")
    m.says("auswahl-frage", ["already exists"])
    m.key("esc")
    m.pump(1)
    if cat(m, doc + "/auswahl.txt") != "gewaehlt 4711 neu" or not pickers(m):
        raise Fehler("the question was not cancelled")
    press(m, "auswahl-nochmal", 0)
    m.says("auswahl-frage", ["already exists"])
    m.click_danger("auswahl-frage")
    picker_gone(m, "replaced")
    m.wait(f"not replaced: {cat(m, doc + '/auswahl.txt')!r}",
           lambda: cat(m, doc + "/auswahl.txt") == "gewaehlt 4711 neu kopie")
    left = [x for x in ls(m, doc) if x.startswith(".ultar-save")]
    if left:
        raise Fehler(f"left behind: {left}")
    rights = m.sh(f"ls -ln {doc}/auswahl.txt {doc}/auswahl-zwei.txt")
    if any(x.split()[0] != "-rw-rw----" or x.split()[3] != "836" for x in rights):
        raise Fehler(f"rights: {rights}")
    return "real Files window: cancelled, opened, saved, saved as, “Replace?” cancelled and confirmed"


def pick_setting(m):
    doc = f"{AREAS}/documents"
    m.must(f"sh mkdir -p {doc}/modelle && chown 805:836 {doc}/modelle && chmod 770 {doc}/modelle")
    m.start("settings", "settings://assistant")
    for _ in range(40):  # the row is far down the page
        if "location" in m.read("auswahl-ort"):
            break
        m.scroll(3)
    m.says("auswahl-ort", ["Model location", "Nothing"], 15)
    s, png = m.picture("auswahl-ort")
    rows = [b for w, b, _ in screen_text.words(png, (0, 0, *m.size)) if "location" in w]
    if not rows:
        raise Fehler("the row “Model location” is not read")
    _, y0, x1, y1 = rows[-1]
    line = [s.px[((y0 - 11) * s.w + x) * 3:((y0 - 11) * s.w + x) * 3 + 3] for x in range(s.w)]
    card = next((x for x in range(x1, s.w) if line[x] != line[x1]), s.w)  # the right edge of the row's card
    found = buttons(s, x1 + 8, card - 4, y0 - 10, min(s.h, y1 + 34))
    if not found:
        raise Fehler("no button in the row “Model location”")
    m.click((found[0][0] + found[0][1]) // 2, found[0][2])
    picker(m, "auswahl-ordner", ["Choose the folder"])
    m.click_text("auswahl-ordner", "Documents")
    m.pump(1)
    m.key("ctrl+2")
    m.pump(0.5)
    m.click_text("auswahl-ordner", "modelle")
    m.key("ret")
    m.says("auswahl-im-ordner", ["Choose the folder", "modelle", "empty"])
    press(m, "auswahl-im-ordner", 0)
    picker_gone(m, "folder chosen")
    m.wait("the place did not reach the settings", lambda: any("areas/documents/modelle" in x for x in m.sh(
        f"grep -r 'assistant.model_place' {WORK}/data/settings")))
    # (tesseract does not read the small name reliably: the row no longer says “Nothing chosen”)
    m.wait("the row does not show the chosen folder", lambda: "Nothing" not in m.read("auswahl-gesetzt"), 10)
    return "the row opened Files, the chosen folder is stored and the row shows it"


def pick_beside_files(m):
    """Files already runs: until 24.12.2026 no app could ask for a file then (one instance of an app, OFFEN-PLAN 2.7).
    And a second document reaches the editor that runs."""
    doc = f"{AREAS}/documents"
    m.must(f"sh cd {doc} && printf 'neben 1234' > auswahl.txt && chown 805:836 auswahl.txt && chmod 660 auswahl.txt")
    m.start("files", "files://documents")
    own = pickers(m)
    m.start("editor")
    m.click_text("auswahl-neben-vorn", "UTF-8")  # the keys go to the editor, not to Files
    m.key("ctrl+o")
    m.wait(f"no picker beside Files: {own}", lambda: len(pickers(m)) == len(own) + 1, 15)
    picker(m, "auswahl-neben", ["Choose a file in"])
    m.key("ctrl+2")
    m.pump(0.5)
    choose_file(m, "auswahl-neben", "auswahl")
    m.pump(0.5)
    press(m, "auswahl-neben-gewaehlt", 0)
    m.wait("the picker is still there", lambda: pickers(m) == own, 15)
    m.says("auswahl-neben-offen", ["1234"])
    if m.state("files")["state"] != "running":
        raise Fehler("the picker took the open Files window with it")
    m.must("start editor files://documents/auswahl.txt")
    m.wait("no second editor", lambda: len(" ".join(m.sh("pidof ultar-editor")).split()) == 2, 15)
    m.stop("editor")
    m.wait("a window of the editor is left", lambda: not " ".join(m.sh("pidof ultar-editor")).split(), 10)
    m.stop("files")
    return "a file chosen while Files is open, a second document in the running editor, one stop ends both"


AUSWAHL = {"editor": pick_editor, "files": pick_beside_files, "settings": pick_setting}

# ---- zweites -----------------------------------------------------------------------------------------------------

ZWEITES = {"images": ("media-pictures/bild.png", "media-pictures/bild2.png", ["ZWEITES"]),
           "pdf": ("documents/plain3.pdf", "documents/zweites.pdf", ["ZWEITES"]),
           "sheet": ("documents/eins.csv", "documents/zwei.csv", ["Zweite"]),
           "doc": ("documents/eins.docx", "documents/zwei.docx", ["Zweiter"])}


def processes(m, app):
    """The app's windows. (What reads foreign files for them, `--read-…`, is a process of the same program.)"""
    return " ".join(m.sh(f"for p in $(pidof ultar-{app}); do grep -q -e --read- /proc/$p/cmdline || echo $p; done")).split()


def second(m, app):
    """A second document while the app runs: a window and a process of its own, both alive, one stop ends both."""
    one, two, words = ZWEITES[app]
    m.start(app, f"files://{one}")
    first = processes(m, app)
    m.must(f"start {app} files://{two}")
    m.wait(f"no second process of {app}: {first}", lambda: len(processes(m, app)) == len(first) + 1, 15)
    m.says(f"zweites-{app}", words, 20)
    if not set(first) <= set(processes(m, app)):
        raise Fehler("the first window ended")
    m.stop(app)
    m.wait("a window or its reader is left", lambda: not m.sh(f"pidof ultar-{app}"), 10)
    return "a second document in a window of its own, one stop ends both"


def link(m):
    """A link while the browser runs comes to the one that runs: a tab, no second process."""
    m.start("browser", SITE + "/seite.html")
    m.says("zweites-browser-seite", ["LOKALE SEITE"], 20)
    first = processes(m, "web")
    m.must(f"start browser {SITE}/zwei.html")
    m.says("zweites-browser", ["ZWEITE SEITE"], 20)
    if processes(m, "web") != first:
        raise Fehler(f"the browser runs twice or anew: {first} -> {processes(m, 'web')}")
    m.click_text("zweites-browser-karten", "Prueflauf")
    m.says("zweites-browser-zurueck", ["LOKALE SEITE"], 20)
    return "a link opened in a tab of the browser that runs, the page before is still there"

# ---- kaputt ------------------------------------------------------------------------------------------------------

DAMAGED = [("images", "kaputt.png", ["cannot be shown"]), ("images", "kaputt.jpg", ["cannot be shown"]),
           ("pdf", "kaputt.pdf", ["damaged"]), ("media", "kaputt.wav", ["cannot be played"]),
           ("media", "kaputt.mp4", ["kaputt.mp4", "played"]), ("editor", "kaputt.txt", ["kaputt.txt"])]
LOST = [("zuviel.pdf", "asks for more memory than the app has"), ("zulang.pdf", "never ends")]


def damaged(m, app, name, words):
    pid = m.start(app, f"files://documents/{name}")
    m.says("kaputt-" + name.replace(".", "-"), words)
    m.pump(1)
    now = m.state(app)
    if now["state"] != "running" or int(now["pid"]) != pid:
        raise Fehler(f"the app did not stay: {now}")
    return f"{name}: “{words[0]}”, the app lives"


def lost_page(m, name, does):
    """Page 2 ends whoever reads it (a process apart): the window lives, and page 3 is shown."""
    pid = m.start("pdf", f"files://documents/{name}")
    m.says(f"kaputt-{name[:-4]}-1", ["ERSTE"], 30)
    m.key("ctrl+end")
    begin = time.time()
    m.says(f"kaputt-{name[:-4]}-3", ["DRITTE"], 60)
    now = m.state("pdf")
    if now["state"] != "running" or int(now["pid"]) != pid:
        raise Fehler(f"the app did not stay: {now}")
    return f"{name}: page 2 {does}, page 3 is there after {time.time() - begin:.0f} s, the app lives"


# ---- voll --------------------------------------------------------------------------------------------------------

def fill(m):
    """Nothing free on the data partition any more: whole files, smaller and smaller (a file that does not fit
    is empty after its close)."""
    m.ask("sh mkdir -p /data/fuellung; i=0; for s in 32M 4M 512k 64k 4k; do while f=/data/fuellung/$i; i=$((i+1)); "
          "dd if=/dev/zero of=$f bs=$s count=1 2>/dev/null; [ -s $f ]; do :; done; done; sync", 300)
    if free_kib(m) > 8:
        raise Fehler(f"the partition is not full: {free_kib(m)} KiB free")


def free_kib(m):
    return int(m.sh("df -k /data")[-1].split()[3])


def no_room_lost(m):
    """A large write that does not fit fails, and the room it had taken is there again."""
    before = free_kib(m)
    said = m.sh("dd if=/dev/zero of=/data/zu-gross bs=1M 2>&1; sync; rm /data/zu-gross")
    if not any("No space" in x for x in said):
        raise Fehler(f"no error for a write beyond the partition: {said}")
    after = free_kib(m)
    if after < before - 1024:
        raise Fehler(f"{before} KiB free before a write that did not fit, {after} KiB after it")
    return f"a write that does not fit fails and takes no room ({before} and {after} KiB free)"


def room(m):
    m.must("sh rm -r /data/fuellung; sync")


def full(m):
    file = f"{AREAS}/documents/voll.txt"
    new_document(m)
    m.type("alt")
    m.key("ctrl+s")
    m.says("voll-name", ["in Documents"])  # (the field's name; its first letter is misread now and then)
    m.key("ctrl+a")
    m.type("voll.txt")
    m.key("ret")
    m.wait("the file was not written", lambda: cat(m, file) == "alt")
    m.type(" und neu")
    fill(m)
    m.key("ctrl+s")
    m.says("voll-editor", ["save", "voll.txt"])
    if "alt" not in (cat(m, file) or ""):
        raise Fehler(f"the old file is gone: {cat(m, file)!r}")
    if (cat(m, file) or "") == "alt und neu":
        raise Fehler("the partition was not full")
    m.says("voll-meldung", ["Couldn"])
    left = [x for x in ls(m, f"{AREAS}/documents") if "voll" in x and x != "voll.txt" or x.startswith(".")]
    if left:
        raise Fehler(f"left behind: {left}")
    room(m)
    m.key("ctrl+s")
    m.wait("not saved after room was made", lambda: cat(m, file) == "alt und neu")
    return "message shown, old file whole, nothing left behind, saved once there was room"


def full_copy(m):
    doc = f"{AREAS}/documents"
    m.must(f"sh mkdir -p {doc}/ziel; dd if=/dev/zero of={doc}/gross.bin bs=1M count=20 2>/dev/null; "
           f"chown -R 805:836 {doc}/ziel {doc}/gross.bin; chmod 770 {doc}/ziel; chmod 660 {doc}/gross.bin")
    fill(m)
    m.start("files", "files://documents")
    m.click_text("voll-gross", "gross")
    m.key("ctrl+c")
    m.click_text("voll-ziel", "ziel")
    m.key("ret")
    m.pump(1)
    m.key("ctrl+v")
    m.says("voll-kopie", ["Not enough space"], 20)
    left = ls(m, doc + "/ziel")
    if left:
        raise Fehler(f"half a copy stays: {left}")
    room(m)
    m.must(f"sh rm {doc}/gross.bin")
    return "“Not enough space”, no half copy"


# ---- absturz -----------------------------------------------------------------------------------------------------

def traces(m, app, uid):
    """What is there of an app besides its data: processes of its user, mounts and groups of its cell."""
    procs = m.sh(f"for p in /proc/[0-9]*; do grep -q '^Uid:[[:space:]]*{uid}[[:space:]]' $p/status 2>/dev/null "
                 "&& echo ${p#/proc/}; done")
    mounts = m.sh(f"grep -c 'launcher/cells/{app}[/ ]' /proc/mounts")
    groups = m.sh(f"cat /sys/fs/cgroup/apps/{app}/cgroup.procs /sys/fs/cgroup/apps/{app}/*/cgroup.procs 2>/dev/null")
    return [f"process {p}" for p in procs] + [f"{n} mounts" for n in mounts if n != "0"] + \
           [f"in group: {g}" for g in groups]


def kill(m, app, signal):
    """Ends the running app with this signal; its user."""
    now = m.state(app)
    pid, uid = now["pid"], now["uid"]
    # the launcher names the cell's first process, which waits for the app: the app is its child
    # (Rust's own handler takes the first SIGSEGV that came from outside and stands down)
    inside = " ".join(p[8:] for p in traces(m, app, uid) if p.startswith("process ") and p[8:] != pid) or pid
    m.sh(f"kill -{signal} {inside}; sleep 0.2; kill -{signal} {inside} 2>/dev/null; true")
    return uid


def crash(m, app, empty):
    said = []
    for signal in ("SEGV", "KILL"):
        m.start(app)
        uid = kill(m, app, signal)
        m.wait(f"{signal}: the launcher still says it runs",
               lambda: m.state(app)["state"] not in ("running", "starting", "stopping"))
        said.append(m.state(app).get("signal", "?"))
        m.wait(f"{signal}: left behind: {traces(m, app, uid)}", lambda: not traces(m, app, uid), 5)
        m.wait(f"{signal}: its window stays on the screen",
               lambda: m.change(empty, m.shot("absturz"))[0] < 0.005, 10)
    m.start(app)
    m.stop(app)
    return f"ended by signal {' and '.join(said)}, no process, mount or window left, starts again"


# ---- speicher ----------------------------------------------------------------------------------------------------

def group_kib(m, group):
    lines = m.sh(f"cat /sys/fs/cgroup/{group}/memory.current 2>/dev/null")
    return int(lines[0]) // 1024 if lines and lines[0].isdigit() else -1


def system_kib(m):
    """(used memory of the machine, the compositor's, the launcher's) in KiB."""
    info = dict(x.split(":", 1) for x in m.sh("cat /proc/meminfo") if ":" in x)
    kib = {k: int(v.split()[0]) for k, v in info.items()}
    rss = [m.sh(f"grep VmRSS /proc/$(pidof {name} | cut -d' ' -f1)/status") for name in
           ("ultar-compositor", "ultar-launcher")]
    return (kib["MemTotal"] - kib.get("MemAvailable", kib["MemFree"]),
            *(int(x[0].split()[1]) if x else -1 for x in rss))


def rest(m, app):
    m.start(app)
    m.pump(3)
    m.shot("ruhe-" + app)
    groups = m.sh("find /sys/fs/cgroup -type d | grep -E '/(" + app + "|app-" + app + ")(/|$)' | head -3")
    kib = max([group_kib(m, g.removeprefix("/sys/fs/cgroup/")) for g in groups] or [-1])
    m.stop(app)
    if kib <= 0:
        raise Fehler(f"no measurement (groups {groups})")
    return f"{kib / 1024:.1f} MiB at rest"


def leak(m, apps):
    cycles = int(os.environ.get("CYCLES", "50"))
    for app in apps:  # everything loaded once
        m.must(f"start {app}")
        m.must(f"stop {app}")
    m.pump(3)
    a = system_kib(m)
    for i in range(cycles):
        app = apps[i % len(apps)]
        m.must(f"start {app}")
        m.pump(0.5)
        m.must(f"stop {app}")
    m.pump(3)
    b = system_kib(m)
    grown = [y - x for x, y in zip(a, b)]
    text = ", ".join(f"{n} {x / 1024:.1f} → {y / 1024:.1f} MiB" for n, x, y in
                     zip(("system", "compositor", "launcher"), a, b))
    # (a leak of one window's picture, 1280x800x4, would be 4 MiB a cycle)
    if grown[0] > cycles * 200 or grown[1] > cycles * 40 or grown[2] > cycles * 40:
        raise Fehler(f"grown over {cycles} cycles: {text}")
    return f"{cycles} × open and close: {text}"


# ---- rechte ------------------------------------------------------------------------------------------------------

def expected(app, manifests):
    """What the probe must find in the cell of `app`, from its manifest and the shipped policy."""
    p = manifests[app].get("permissions", {})
    want = {"rights": "0", "writes-system": "no", "other-processes": "0"}
    for name in ("home", "documents", "downloads", "media-pictures", "media-music", "media-videos", "desktop",
                 "trash", "removable"):
        have = [f for f in p.get("files", []) if f.removesuffix(":rw").removesuffix(":ro").replace(":", "-") == name]
        want[f"area:{name}"] = "none" if not have else "rw" if any(f.endswith(":rw") for f in have) else "ro"
    want["net"] = "reached" if p.get("network") == "allowed" else "none"
    want["bus"] = "yes" if p.get("bus") else "no"
    with open(os.path.join(ROOT, "rootfs", "etc", "ultar", "bus-policy.toml"), "rb") as f:
        rules = tomllib.load(f)["rule"]
    calls = {c for r in rules if r["identity"] in (f"app.{app}", "app.*") for c in r.get("call", [])}
    for c in ("launcher.list", "launcher.install", "init.status", "log.query", "tasks.snapshot", "settings.get"):
        want[f"call:{c}"] = "no-bus" if not p.get("bus") else "allowed" if c in calls else "denied"
    return want


def probed(m, app):
    """What the probe in the cell of `app` said."""
    m.must(f"start {app}")
    found = {}

    def done():
        for line in m.must(f"ausgabe {app}")[1]:
            if line.startswith("PROBE "):
                key, _, value = line[6:].partition(" ")
                found[key] = value
        return "ende" in found

    m.wait("the probe did not end", done, 40)
    m.must(f"stop {app}")
    return found


def rights(m, app, manifests, uids):
    found = probed(m, app)
    want = expected(app, manifests)
    wrong = [f"{k}: {found.get(k)} (declared: {v})" for k, v in want.items()
             if re.split("[: ]", found.get(k) or "")[0] != v]
    wrong += [f"{k} {v}" for k, v in found.items() if k.startswith("sees:") and v != "no"]
    uid = found.get("uid", "0:0").split(":")[0]
    if int(uid) < 20000 or uid in uids:
        wrong.append(f"user {uid}")
    uids.add(uid)
    if wrong:
        raise Fehler("; ".join(wrong))
    return f"user {uid}, {len(want)} answers as declared, net {found['net']}, bus {found['bus']}"


# ---- ton ---------------------------------------------------------------------------------------------------------

def let_in(m, app):
    # (the sound server asks the launcher every five seconds which user ids the apps have)
    want = apps_geraete.expected_sound(app)
    found = probed(m, app)
    wrong = [f"{k}: {found.get(k)} (expected {v})" for k, v in want.items() if not (found.get(k) or "").startswith(v)]
    if wrong:
        raise Fehler("; ".join(wrong))
    return ", ".join(f"{k[6:]} {v}" for k, v in want.items() if v != "closed") or "no socket lets it in"


def plays(m, wav, hz, start):
    """`start` makes an app play `hz`: at least two seconds of it at the card."""
    before = apps_geraete.heard(wav, hz)
    if before:
        raise Fehler(f"{hz} Hz is there before the app plays ({before} s)")
    start()
    m.wait(f"no {hz} Hz at the sound card", lambda: apps_geraete.heard(wav, hz) >= 2, 30)
    return f"{hz} Hz at the sound card"


def rings(m, wav):
    """An incoming call rings at the card (the call service through the sound server, class `ring`) until it ends."""
    modem(m, "ende", rb"MODEM: (BEREIT|frei)")
    m.pump(2)
    before = apps_geraete.heard(wav, None)
    modem(m, "klingeln 0933111222", rb"MODEM: 1 Incoming")
    m.wait("no ringtone at the sound card", lambda: apps_geraete.heard(wav, None) >= before + 1.5, 30)
    modem(m, "ende", rb"MODEM: frei")
    m.pump(2)
    ended = apps_geraete.heard(wav, None)
    m.pump(6)
    if apps_geraete.heard(wav, None) > ended + 0.3:
        raise Fehler("it rings on after the call ended")
    return f"{ended - before:.1f} s of ringtone at the sound card, silent after the call"


def reader(m, wav):
    """The screen reader with its real speech output (eSpeak NG in its cell, OFFEN-PLAN 1.5) at the card: it says that
    it is on, then a single letter as it is typed (the program drops the last byte of its input: a letter alone would be
    nothing), and is silent again when it is switched off."""
    total = lambda: apps_geraete.heard(wav, None)  # noqa: E731

    def silent(what):
        for _ in range(20):
            before = total()
            m.pump(2)
            if total() == before:
                return before
        raise Fehler(f"{what}: it does not stop speaking")

    def said(what, do, least):
        before = silent("before " + what)
        do()
        m.wait(f"{what}: nothing to hear at the sound card", lambda: total() >= before + least, 20)
        return silent(what) - before

    m.start("settings", "settings://appearance")
    m.pump(2)
    on = said("switched on", lambda: m.must("setze accessibility.screen_reader true"), 0.5)
    field = said("the search field", lambda: m.key("ctrl+f"), 0.5)
    letter = said("the letter a", lambda: m.key("a"), 0.1)
    rest = m.sh("pidof espeak-ng")
    m.must("setze accessibility.screen_reader false")
    before = silent("switched off")
    m.key("b")
    m.pump(3)
    if total() != before:
        raise Fehler("it speaks although it is off")
    m.stop("settings")
    if rest:
        raise Fehler(f"the speech output stays behind: {rest}")
    return f"heard: that it is on {on:.1f} s, the search field {field:.1f} s, the letter a {letter:.1f} s; silent when off"


def browser_sound(m):
    m.start("browser")
    m.key("ctrl+l")
    m.type(SITE + "/ton.wav")
    m.key("ret")


# ---- kamera ------------------------------------------------------------------------------------------------------

class Camera:
    """The scripted USB camera beside QEMU."""

    def __init__(self, prefix, way):
        self.dir = tempfile.mkdtemp(prefix="ultar-apps-cam-")
        self.sock, self.log = os.path.join(self.dir, "s"), prefix + "-kamera-usb.log"
        open(self.log, "w").close()
        self.p = subprocess.Popen([sys.executable, os.path.join(HERE, "kamera-usb.py"), self.sock, self.log, way])
        end = time.time() + 10
        while not os.path.exists(self.sock) and time.time() < end:
            time.sleep(0.1)

    def args(self):
        return ["-chardev", f"socket,id=cam,path={self.sock}", "-device", "usb-redir,chardev=cam,bus=xh.0"]

    def said(self, word):
        with open(self.log, encoding="utf-8") as f:
            return f.read().count("KAMEMU " + word)

    def end(self):
        self.p.kill()
        self.p.wait()
        shutil.rmtree(self.dir, ignore_errors=True)


def camera(m, cam):
    m.start("camera")
    m.says("kamera-frage", ["Allow", "camera"], 30)
    if cam.said("start"):
        raise Fehler("the camera ran before the person said yes")
    m.click_text("kamera-ja", "Allow once")
    try:
        m.says("kamera-bild", ["KAMERA"], 30)
    except Fehler as e:
        said = " / ".join(m.must("protokoll system.camerad")[1][-6:])
        raise Fehler(f"{e} (camerad: {said})") from e
    m.key("spc")
    folder = AREAS + "/media-pictures/Kamera"
    m.wait("no photo in the person's pictures", lambda: ls(m, folder), 20)
    name = ls(m, folder)[0].strip()
    size = int("".join(m.sh(f"wc -c < '{folder}/{name}'")).strip() or 0)
    head = "".join(m.sh(f"head -c 2 '{folder}/{name}' | od -An -tx1")).split()
    if size < 5000 or head != ["ff", "d8"]:
        raise Fehler(f"{name}: {size} octets, begins with {head}")
    gallery(m, folder)
    m.must("stop camera")
    m.wait("the camera is still on after the app ended", lambda: cam.said("stop") >= cam.said("start"), 30)
    return (f"asked, live picture, photo {name} ({size} octets), beside it in the gallery one that takes more memory than "
            "the app has, the camera off after the app ended")


def newest(s):
    """The middle of the small picture of the newest photo, a light square below the live picture: over thirty rows are
    light, and none right before it (the round button grows from the left, letters are not so high)."""
    before = 0
    for x in range(s.w):
        column = [(y, (y * s.w + x) * 3) for y in range(s.h * 7 // 10, s.h)]
        light = [y for y, at in column if min(s.px[at:at + 3]) > 200]
        if len(light) >= 30 and not before:
            return x + 15, sum(light) // len(light)
        before = len(light)
    return None


def gallery(m, folder):
    """A photo of somebody else lies there too, one that takes more memory than the app has: it ends the process that
    reads it, the window stays, and a new one reads the next photo."""
    pid = m.state("camera")["pid"]
    foreign = f"'{folder}/riesig.jpg'"
    m.sh(f"cp /apptest/daten/riesig.jpg {foreign} && chown 805:836 {foreign} && chmod 660 {foreign}")
    m.click(*m.wait("the photo just taken has no small picture", lambda: newest(m.shot("kamera-galerie"))))
    m.says("kamera-galerie-offen", ["riesig", "Foto"], 30)
    # back at the camera the newest one is that of somebody else, without a small picture, until the next photo
    m.key("esc")
    m.wait("a small picture of what nobody can read", lambda: newest(m.shot("kamera-zurueck")) is None)
    m.key("spc")
    m.wait("nobody reads the next photo", lambda: newest(m.shot("kamera-naechstes")), 20)
    now = m.state("camera")
    if now["state"] != "running" or now["pid"] != pid:
        raise Fehler(f"the app did not stay: {now}")


# ---- neustart ----------------------------------------------------------------------------------------------------

def again(m):
    latin(m)
    if not any("light" in x for x in m.sh(f"grep -r 'appearance.theme' {WORK}/data/settings")):
        raise Fehler("the setting is gone")
    m.wait("a file an older version closed is not opened for the files group: "
           + str(m.sh(f"ls -ln {AREAS}/documents/bestand.txt")),
           lambda: (m.sh(f"ls -ln {AREAS}/documents/bestand.txt") or [""])[0].split()[:4:3] == ["-rw-rw----", "836"])
    m.start("editor", "files://documents/notiz.txt")
    m.says("neustart-editor", [MARK.split()[1] + " plus"])
    m.stop("editor")
    m.start("settings", "settings://appearance")
    s = m.shot("neustart-settings")
    middle = s.px[(s.h // 2 * s.w + s.w // 2) * 3:][:3]
    if sum(middle) < 450:
        raise Fehler(f"Settings is not drawn light after the restart ({middle.hex()})")
    m.stop("settings")
    return "the document and the light theme are there; a file an older version closed is open for the files group"


# ---- laden -------------------------------------------------------------------------------------------------------

PASSWORD = "739104826153"  # the administrator of the test (examples/appstest.rs ADMIN)
PROBE = "probe.tool"
STICKS = ["gut", "neu", "fremd", "falsch"]  # made by tools/kern-test/laden-sticks.sh


def stick(m, name, page_open=False):
    """The stick `name` is plugged in beside those before; the Store takes the catalogue on it."""
    plug(m, name)
    if not page_open:  # (an open page notices the stick by itself)
        m.click_text("laden-bereich", "Offline sources")
    m.pump(12)  # the page lists what the kernel mounted; the newest stick stands last
    m.scroll(10)
    m.says("laden-quelle-" + name, ["Catalogue signed and trusted"], 60)
    use_source(m)


def use_buttons(png, s):
    """The middles of all buttons “Use this source” on the picture, the lowest first. What each button encloses is read
    by itself, and every row of the page large: in strips of the whole width tesseract left out the lowest button every
    time, and the source before it was taken (CI 25.12.2026)."""
    inside = {}
    for word, box, _ in button_words(png, s):
        inside.setdefault(box, []).append((word, box, 0.0))
    rows = (wide_words(png, (0, y, s.w, min(s.h, y + 70))) for y in range(0, s.h - 30, 40))
    found = []
    for at in (place_of(words, "Use this source") for words in [*inside.values(), *rows]):
        if at and all(abs(at[1] - o[1]) > 20 for o in found):
            found.append(at)
    return sorted(found, key=lambda at: -at[1])


def use_source(m, before_last=0):
    """The last source of the open page is taken, or the one so many before it."""
    s, png = m.picture("laden-nimm")
    found = use_buttons(png, s)
    if len(found) <= before_last:
        raise Fehler(f"no source to use: {found}")
    m.click(*found[before_last])


def offered(m, words):
    """The updates name `words` from the newest stick. The Store lists a stick some seconds after the kernel has it (on
    a busy host more, CI 25.12.2026): until then the last source of the page is the one before, and is taken again."""
    for left in (3, 2, 1, 0):
        m.click_text("laden-bereich", "Updates")
        try:
            m.says("laden-updates", words, 20 if left else 60)
            return
        except Fehler:
            if not left:
                raise
        m.click_text("laden-bereich", "Offline sources")
        m.pump(8)
        m.scroll(10)
        use_source(m)


def version(m):
    ok, text, _ = m.ask(f"stand {PROBE}")
    return dict(p.split("=", 1) for p in text.split() if "=" in p)["version"] if ok else None


def password(m):
    """The question of the system dialog is there; the administrator's password and Enter."""
    m.says("laden-frage", ["Administrator permission", PROBE], 60)
    m.type(PASSWORD)
    m.key("ret")


def page(m, button):
    """The app's page, and its button."""
    m.click_text("laden-bereich", "Discover")
    m.row("laden-entdecken", "Sample Book")
    m.click_text("laden-karte", "Sample Book")
    m.says("laden-seite", [button], 60)


def shop_install(m):
    stick(m, "gut")
    page(m, "Install")
    m.click_filled("laden-installieren", ACCENT)  # "Install" is also in the sidebar
    try:
        m.says("laden-frage", ["Administrator permission", PROBE], 60)
    except Fehler as e:
        # what the launcher and the dialog service did meanwhile
        m.ask("stand " + PROBE)
        for look in (f"grep -aohE '(launcher|sysdialog|authd|sessiond|bus)[.].{{0,160}}' -r {WORK_SHOP}/data/log"
                     " | tail -n 20",
                     "for p in /proc/[0-9]*; do echo $p $(cat $p/comm) $(cat $p/wchan $p/syscall 2>/dev/null); done",
                     "time md5sum /media/*/*.uap", "ls -l /media/* /run/ultar/session",
                     "cat /proc/ultar/gruppen | tail -n 30"):
            m.ask("sh " + look, 60)
        raise e
    m.key("esc")
    m.says("laden-abgelehnt", ["Nobody confirmed"], 60)
    if version(m) is not None:
        raise Fehler("installed although nobody confirmed")
    m.click_filled("laden-installieren", ACCENT)  # "Install" is also in the sidebar
    password(m)
    m.wait("not installed", lambda: version(m) == "1.0.0", 60)
    m.says("laden-fertig", ["Open"], 60)
    before = m.shot("laden-vor-dem-oeffnen")
    m.click_word("laden-oeffnen", "Open")
    m.wait("the installed app does not run", lambda: m.state(PROBE)["state"] == "running", 20)
    m.wait("the installed app has no window", lambda: m.change(before, m.shot("laden-app"))[0] > 0.03, 20)
    m.must(f"stop {PROBE}")
    return "from a stick: declined – nothing installed; confirmed with the password – 1.0.0 installed, opened"


def shop_update(m):
    note = f"{WORK_SHOP}/data/appdata/{PROBE}/notiz"
    m.must(f"sh echo da > {note}")
    stick(m, "neu")
    offered(m, ["From 1.0.0 to", "1.1.0"])
    press_beside(m, "laden-aktualisieren", "From 1")
    m.wait("not updated", lambda: version(m) == "1.1.0", 60)
    if cat(m, note) != "da":
        raise Fehler("the app's data are gone after the update")
    return "1.0.0 → 1.1.0 from the next stick without a question (no new rights), the data stay"


def shop_refused(m):
    plug(m, "fremd")
    m.click_text("laden-bereich", "Offline sources")
    m.says("laden-fremd", ["Signature check failed"], 60)
    stick(m, "falsch", page_open=True)
    offered(m, ["1.2.0"])
    press_beside(m, "laden-aktualisieren", "From 1")
    m.pump(8)
    m.says("laden-falsch", ["refused"], 20)
    if version(m) != "1.1.0":
        raise Fehler(f"a package nobody signed was installed: {version(m)}")
    return "a catalogue of an unknown publisher and a package with a changed byte: refused, 1.1.0 stays"


def shop_remove(m):
    # with a waiting update the app's page offers only that: back to the source without one
    m.click_text("laden-bereich", "Offline sources")
    m.pump(12)
    m.scroll(10)
    use_source(m, 1)
    page(m, "Open")
    m.click_danger("laden-entfernen")
    m.says("laden-entfernen-frage", ["keep"], 60)
    m.click_text("laden-loeschen", "and delete")
    password(m)
    m.wait("still installed", lambda: version(m) is None, 60)
    left = [d for d in ("programs", "appdata") if PROBE in ls(m, f"{WORK_SHOP}/data/{d}")]
    if left:
        raise Fehler(f"left behind in {left}")
    return "asked, confirmed with the password; program and data gone"


def shop_full(m):
    """No room (OFFEN-PLAN 2.6a, 2.6b). The catalogue names only what the package weighs, as every one did before 26.12.2026:
    that is asked for all the same, before anybody types a password. The temporary files of an app that rests go, then it
    is installed."""
    # the script for a device, with the folders of this launcher; an app that was there once has data of its own
    data = f"{WORK_SHOP}/data"
    script = f"ULTAR_DATEN={data} sh /apptest/geraet-store.sh"
    m.must(f"sh mkdir -p {data}/appdata/editor")
    begin = time.time()
    said = m.sh(f"{script} voll", 120)
    took = time.time() - begin
    app = next((x.split()[-2] for x in said if "voll, Zwischenablage bei" in x and x.endswith(" OK")), None)
    if not app:
        raise Fehler(f"the partition was not filled: {said}")
    page(m, "Install")
    m.click_filled("laden-kein-platz", ACCENT)
    # (should the launcher take long, the lines of the board stand there first, without a size)
    text = m.says("laden-voll", ["Not enough space", "at least", "Temporary files", "200.0 MB"], 60)
    if "administrator" in text.lower():
        raise Fehler("asked for a password although there is no room")
    m.click_filled("laden-freigeben", ACCENT)  # "Free the space and continue"
    password(m)
    m.wait("not installed after room was made", lambda: version(m) is not None, 60)
    left = [x for x in ls(m, f"{data}/appdata/{app}/.cache") if x.startswith("geraet")]
    if left:
        raise Fehler(f"the temporary files are still there: {left}")
    m.must(f"sh {script} leer")
    return f"no room (filled in {took:.0f} s): said before the password; 200 MiB of temporary files freed, installed"


WORK_SHOP = "/data/laden"
SHOP = {"installieren": shop_install, "aktualisieren": shop_update, "abweisen": shop_refused,
        "entfernen": shop_remove, "platz": shop_full}


# ---- fremd -------------------------------------------------------------------------------------------------------

WORK_FOREIGN = "/data/fremd"
PAD = "foreign.deb-mousepad"
DIALOG = "foreign.deb-dateidialog"  # a small package of its own (apps-funktion.sh)


def there(m, app):
    return m.ask(f"stand {app}")[0]


def sheet(m):
    """The package of the person opened in Files: the sheet says what it is and what nobody checked."""
    m.start("files", "files://downloads")
    m.key("ctrl+2")
    m.pump(0.5)
    m.click_text("fremd-ordner", "mousepad.deb")
    m.key("ret")
    m.says("fremd-bogen", ["Not checked by KM Code Craft", "Linux program", "Internet"], 90)
    m.click_filled("fremd-installieren", ACCENT)
    m.says("fremd-frage", ["Administrator permission", "comes from another system"], 90)


def foreign_install(m):
    sheet(m)
    m.key("esc")
    m.says("fremd-abgelehnt", ["Nothing was installed"], 60)
    if there(m, PAD):
        raise Fehler("installed although nobody confirmed")
    m.stop("files")
    sheet(m)
    m.type(PASSWORD)
    m.key("ret")
    begin = time.time()
    m.wait("not installed", lambda: there(m, PAD), 900)
    m.says("fremd-fertig", ["is installed", "Open"], 60)
    seconds = time.time() - begin
    m.click_filled("fremd-oeffnen", ACCENT)
    m.wait("the installed program does not run", lambda: m.state(PAD)["state"] == "running", 60)
    m.says("fremd-programm", ["Edit", "Search", "Document"], 120)
    m.stop(PAD)
    return (f"a .deb opened in Files: marked as not checked, declined – nothing installed; confirmed with the password, "
            f"installed in {seconds:.0f} s, opened from the sheet")


def switch(m, name, word):
    """The switch in the row of `word`: what stands at the end of the row."""
    row = m.row(name, word)
    s = m.shot(name)
    y = (row[1] + row[3]) // 2 - 6
    at = lambda x: s.px[(y * s.w + x) * 3:(y * s.w + x) * 3 + 3]
    _, png = m.picture(name)
    label = screen_text.find(png, word, row)
    ground = at(label[0] + 160)
    ends = [x for x in range(label[0] + 170, s.w - 4) if at(x) == ground and at(x + 3) != ground]
    if not ends:
        raise Fehler(f"no switch beside “{word}”")
    # the first thing behind the empty part of the row
    m.click(ends[0] + 3 + 18, y)


def foreign_settings(m):
    """Its page in Settings: what it may use, one folder more with the administrator, removed."""
    state = f"{WORK_FOREIGN}/data/foreign/state.toml"
    m.start("settings", "settings://foreign")
    m.key("meta_l+up")  # the whole screen: the page is long
    m.says("fremd-einstellungen", ["Apps from other systems", "Linux area", "Mousepad"], 60)
    m.click_text("fremd-liste", "Mousepad")
    m.says("fremd-seite", ["Not checked by KM Code Craft", "What it may use", "Internet"], 30)
    if any("documents" in x for x in m.sh(f"grep folders {state}")):
        raise Fehler("a folder was allowed that nobody allowed")
    switch(m, "fremd-schalter", "Documents")
    m.says("fremd-mehr", ["Administrator permission", "documents"], 60)
    m.type(PASSWORD)
    m.key("ret")
    m.wait("the folder was not allowed", lambda: any("documents" in x for x in m.sh(f"grep folders {state}")), 60)
    m.pump(2)
    m.scroll(30)
    m.click_danger("fremd-entfernen")
    m.says("fremd-entfernen-frage", ["Remove app?", "are removed"], 30)
    m.click_danger("fremd-weg")
    m.wait("still installed", lambda: not there(m, PAD), 300)
    m.says("fremd-leer", ["No apps from other systems"], 60)
    # its package leaves the area behind the person's back (dpkg in the installation cell)
    begin, program = time.time(), f"{WORK_FOREIGN}/data/foreign/linux/usr/bin/mousepad"
    m.wait("the program is still in the Linux area", lambda: m.sh(f"[ -e {program} ] || echo weg") == ["weg"], 180)
    return (f"its page: nothing allowed at first, Documents allowed with the administrator's password, removed from everywhere, "
            f"out of the Linux area {time.time() - begin:.0f} s later")


def foreign_device(m):
    """The check for an installed device (tools/foreign/geraet-fremd.sh), without a hand, on this machine."""
    said = m.sh("RUHE=5 sh /apptest/geraet-fremd.sh", 300)
    if not said or not said[-1].startswith("GERAET-FREMD: ALLES OK (1 "):
        raise Fehler(f"the device check: {' / '.join(said[-3:])}")
    return " / ".join(said)


def foreign_script(m, package="mousepad.deb", app=PAD):
    """The way onto a device without Files' window (tools/foreign/geraet-einbau.sh), for the package just removed."""
    m.must(f"sh cp /data/ultar/areas/downloads/{package} /tmp/{package}")
    m.must(f"sh FOREIGN_ROOT={WORK_FOREIGN}/data/foreign sh /apptest/geraet-einbau.sh /tmp/{package} > /tmp/einbau.txt 2>&1 &")
    said = lambda: m.sh("cat /tmp/einbau.txt")
    try:
        m.says("fremd-skript", ["Administrator permission", "comes from another system"], 180)
    except Fehler as e:
        raise Fehler(f"{e} (the script: {' / '.join(x.strip() for x in said()[-4:])})") from e
    m.type(PASSWORD)
    m.key("ret")
    m.wait("the script did not end", lambda: any(x.startswith("GERAET-EINBAU:") for x in said()), 900)
    if not said()[-1].startswith("GERAET-EINBAU: ALLES OK") or not there(m, app):
        raise Fehler(f"the script: {' / '.join(said()[-3:])}")
    return " / ".join(x.strip() for x in said())


def foreign_dialog(m, package, app, words, ask, then):
    """A program of another system asks for a file: the system's file window comes, not the toolkit's own, which sees an
    empty folder (9.6d: on the kernel no Linux and no Windows program had it until 26.12.2026). Cancelled, the program goes
    on (GTK 4 hung for good); the file chosen then is read. `ask`: a key, or words to press; `then`: what stands in it."""
    foreign_script(m, package, app)
    letter = f"{AREAS}/documents/auswahl.txt"
    m.must(f"sh printf 'gewaehlt 4711\\n' > {letter} && chown 805:836 {letter} && chmod 660 {letter}")
    question = lambda name: m.click_text(name, ask) if " " in ask else m.key(ask)
    try:
        m.must(f"start {app}")  # (a Windows program makes its folder at the first start: minutes)
        m.says("dialog-fenster", words, 900 if app.startswith("foreign.exe") else 120)
        question("dialog-fenster")
        m.says("dialog-abbruch", ["Choose a file in", "gets only the file chosen"], 60)
        picker(m, "dialog-abbruch", ["Choose a file in"])
        press(m, "dialog-abbruch", 1)
        picker_gone(m, "cancelled")
        m.pump(2)
        question("dialog-weiter")
        picker(m, "dialog-oeffnen", ["Choose a file in"])
        m.key("ctrl+2")
        m.pump(0.5)
        choose_file(m, "dialog-oeffnen", "auswahl")
        m.pump(0.5)
        press(m, "dialog-gewaehlt", 0)
        picker_gone(m, "chosen")
        m.says("dialog-gelesen", [then], 30)
        if app == DIALOG:  # (it writes a line into the file)
            m.wait(f"not written: {cat(m, letter)!r}", lambda: "written by the program" in cat(m, letter), 20)
    except Fehler as e:
        said = [x for x in m.ask(f"ausgabe {app}")[2] if "DATEIDIALOG" in x or "ultar-wayland" in x]
        raise Fehler(f"{e} (the program: {' / '.join(said[-6:])})") from e
    return f"{app} asks: the system's file window; cancelled, it goes on; the chosen file is read"


# Programs that ask for a file (FREMD_MEHR brings the packages beside the first; APPS_ONLY names the step)
ASKING = {"dialog": ("dateidialog.deb", DIALOG, ["Press to open"], "ret", "read gewaehlt 4711"),
          "dialog-windows": ("notepad.exe", "foreign.exe-notepad", ["File", "Edit", "Search"], "ctrl+o", "4711"),
          "dialog-android": ("dateiprobe.apk", "foreign.apk-dateiprobe", ["Open a file", "Save a file"], "Open a file", "4711")}
FOREIGN = {"dateien": foreign_install, "geraet": foreign_device, "einstellungen": foreign_settings, "skript": foreign_script,
           **{name: (lambda m, what=what: foreign_dialog(m, *what)) for name, what in ASKING.items()}}


def foreign(m, run):
    """`run(m)`; when it fails, with what the service said last in the log (the window shows only a general reason)."""
    try:
        return run(m)
    except Fehler as e:
        said = m.sh("ulog query --service foreign --limit 6", 30)
        raise Fehler(f"{e} (service: {' / '.join(x.strip()[:200] for x in said[-6:])})") from e


# ---- dienste -----------------------------------------------------------------------------------------------------

def plug(m, name):
    """The stick `name` is put in; the folder below /media where the kernel shows it."""
    before = ls(m, "/media")
    m.command("device_add", driver="usb-storage", bus="xh.0", drive="stick-" + name, id="stick-" + name)
    m.wait("the kernel does not mount the stick", lambda: set(ls(m, "/media")) - set(before), 20)
    return (set(ls(m, "/media")) - set(before)).pop()


def image_of(kind):
    return os.path.join(os.environ["APPS_DIR"], "..", "sticks", kind + ".img")


def outside(kind, files):
    """The pulled stick's image read on this computer: nothing to repair, and the files as they were."""
    image = image_of(kind)
    check = ["fsck.fat", "-n", image] if kind == "fat" else ["e2fsck", "-fn", image]
    done = subprocess.run(check, capture_output=True, text=True)
    said = done.stdout + done.stderr
    if done.returncode or re.search("dirty bit|recover|not cleanly|errors", said, re.I):
        raise Fehler(f"{check[0]} finds something: {said[-400:]}")
    with tempfile.TemporaryDirectory() as folder:
        for name, want in files.items():
            to = os.path.join(folder, name)
            copy = ["mcopy", "-i", image, "::/" + name, to] if kind == "fat" else [
                "debugfs", "-R", f"dump /{name} {to}", image]
            subprocess.run(copy, capture_output=True)
            with open(to, "rb") as f:
                if hashlib.sha256(f.read()).hexdigest() != want:
                    raise Fehler(f"{name} on the {kind} stick is not what was written")


EJECT, MOUNT = "(?!Format)[EF][a-z]{2,4}t", "Mo[a-z]{1,2}t"  # (the buttons' words, also as read in the focus ring)


def eject_stick(m, kind):
    """Written, refused while in use, ejected, mounted again, ejected and pulled, read from outside."""
    place = plug(m, kind)
    at = "/media/" + place
    if kind == "fat":  # (a new ext4 stick belongs to root, as on Linux)
        m.start("files")
        # (the drive service tells of it a moment after the kernel, by the label)
        m.says("dienste-dateien", ["FATSTICK"], 20)
        m.click_text("dienste-dateien", "FATSTICK")
        m.pump(1)
        m.key("ctrl+shift+n")
        m.wait("the person cannot write to the stick in Files", lambda: "New folder" in ls(m, at), 20)
        m.pump(0.5)
        m.key("esc")
        m.stop("files")
    m.start("disks")
    m.must(f"sh head -c 3000000 /dev/urandom > {at}/gross.bin && echo auswurf-{kind} > {at}/notiz.txt")

    def sums():
        return {x.split()[1]: x.split()[0] for x in m.sh(f"cd {at} && sha256sum gross.bin notiz.txt")
                if len(x.split()) == 2}

    files = sums()
    if len(files) != 2:
        raise Fehler(f"not written: {files}")
    # (the full path: the shell's own applet would keep the console's pipe open)
    m.must(f"sh /bin/busybox sleep 900 < {at}/gross.bin > /dev/null 2>&1 & echo $! > {WORK_BEHIND}/halter")
    m.says(f"dienste-{kind}", ["Eject", "Format"], 60)
    m.click_word(f"dienste-{kind}-belegt", EJECT)
    m.says(f"dienste-{kind}-belegt", ["still in use"], 20)
    if place not in ls(m, "/media"):
        raise Fehler("a stick in use was unmounted")
    m.must(f"sh kill $(cat {WORK_BEHIND}/halter)")
    m.click_word(f"dienste-{kind}-auswerfen", EJECT)
    m.says(f"dienste-{kind}-ausgeworfen", ["can be pulled out"], 20)
    if place in ls(m, "/media"):
        raise Fehler("“can be pulled out” is said of a stick that is still mounted")
    m.click_word(f"dienste-{kind}-einhaengen", MOUNT)
    m.says(f"dienste-{kind}-wieder", ["mounted again"], 20)
    if sums() != files:
        raise Fehler(f"after mounting again: {sums()}, written {files}")
    # stored in the moment before: only the ejection itself can have brought it onto the medium in order
    late = "eben noch geschrieben\n"
    files["spaet.txt"] = hashlib.sha256(late.encode()).hexdigest()
    m.click_word(f"dienste-{kind}-auswerfen", EJECT,
                 first=lambda: m.must(f"sh echo '{late.strip()}' > {at}/spaet.txt"))
    m.says(f"dienste-{kind}-ausgeworfen", ["can be pulled out"], 20)
    m.command("device_del", id="stick-" + kind)
    m.pump(3)
    outside(kind, files)
    # pulled out: the app no longer offers to mount it (the notice “…” can be pulled out now. may still stand there)
    stick, notice = f"{kind.upper()}STICK", rf"\S*{kind.upper()}STICK\S* can be pulled out now"
    m.wait("the pulled stick is still shown", lambda: not re.search(
        f"{MOUNT}|ejected|{stick}", re.sub(notice, "", m.read(f"dienste-{kind}-weg"))), 20)
    m.stop("disks")


def format_stick(m):
    """The whole way of “Format…”: name, file system and “Erase completely” chosen in the window, the drive written by
    the service, back under its new name, written by the person in Files, pulled and read from outside."""
    place = plug(m, "leer")
    # as slow as a real stick writes: what is said while it is formatted can be read
    limits = dict.fromkeys(("bps", "bps_rd", "iops", "iops_rd", "iops_wr"), 0)
    m.command("block_set_io_throttle", device="stick-leer", bps_wr=8 << 20, **limits)
    at = "/media/" + place
    secret = "geheim-4711-" * 40
    m.must(f"sh echo '{secret}' > {at}/geheim.txt && sync")
    m.start("disks")
    m.says("dienste-format", ["LEERSTICK", "Eject"], 60)  # (the drive is shown by its label)
    m.click_word("dienste-format", "Format")
    m.says("dienste-format-frage", ["Name of the storage", "File system", "will be deleted"], 20)
    # the name: the field stands right below its label
    _, png = m.picture("dienste-format-name")
    x, y = screen_text.find(png, "Name of the storage", (0, 0, *m.size)) or m.in_rows(
        png, lambda ws: place_of(ws, "Name of the storage")) or (0, 0)
    m.click(x, y + 30)
    m.key("ctrl+a")
    m.type("neustick")
    # (the window is lower than the question: the choices roll, what is deleted stays above the buttons)
    m.click(*m.roll_to("dienste-format-fs", "For Linux and Ultar"))
    m.click(*m.roll_to("dienste-format-art", "writes over the whole drive"))
    m.pump(0.5)
    m.click_danger("dienste-format-los")
    m.wait("the service does not take the drive", lambda: place not in ls(m, "/media"), 20)
    m.says("dienste-format-laeuft", ["Formatting"], 20)
    # everything else goes on meanwhile: five small files reach the other disk
    begin = time.time()
    m.must("sh for i in 1 2 3 4 5; do echo $i > /data/takt.txt && sync; done", 60)
    took = time.time() - begin
    if took > 5:
        raise Fehler(f"the slow stick held up the other disk: {took:.1f} s for five small files")
    m.wait("the drive does not come back", lambda: place in ls(m, "/media"), 180)
    m.says("dienste-formatiert", ["neustick", "Eject"], 30)
    if ls(m, at) != ["lost+found"]:
        raise Fehler(f"not empty after formatting: {ls(m, at)}")
    said = [x for x in m.must("protokoll system.volumed")[1] if "volumed.formatted" in x]
    if not said or "told" not in said[-1]:
        raise Fehler(f"the stick did not drop its blocks itself first: {said[-1:]}")
    m.stop("disks")
    # the person who formatted it writes on it (its root folder is not root's)
    m.start("files")
    m.says("dienste-formatiert-dateien", ["neustick"], 30)
    m.click_text("dienste-formatiert-dateien", "neustick")
    m.pump(1)
    m.key("ctrl+shift+n")
    m.wait("the person cannot write to the formatted stick", lambda: "New folder" in ls(m, at), 20)
    m.pump(0.5)
    m.key("esc")
    m.stop("files")
    m.must(f"sh echo neu > {at}/neu.txt && umount {at}")
    m.command("device_del", id="stick-leer")
    m.pump(3)
    outside("leer", {"neu.txt": hashlib.sha256(b"neu\n").hexdigest()})
    with open(image_of("leer"), "rb") as f:
        if any(b"geheim-4711" in part for part in iter(lambda: f.read(1 << 24), b"")):
            raise Fehler("“Erase completely” left the old file on the stick")
    return took


def drives(m):
    for kind in ("fat", "ext"):
        eject_stick(m, kind)
    took = format_stick(m)
    return ("FAT and ext4 stick: written in Files (FAT), refused while a file is open, ejected, mounted again, "
            "ejected and pulled; fsck finds nothing, the files are the same. A third one formatted from the window: "
            "named, ext4, erased completely, written by the person afterwards, nothing left of the old file; five small "
            f"files reached the other disk meanwhile in {took:.1f} s")


def modem(m, command, answer):
    at = len(m.buf)
    m.must("modem " + command)
    m.wait(f"the modem does not say {answer!r}", lambda: re.search(answer, m.buf[at:]), 30)


def phone(m):
    modem(m, "ende", rb"MODEM: BEREIT")  # the modem is there before the app, as on a device with one
    m.start("phone")
    m.says("dienste-telefon", ["Call history"], 20)
    modem(m, "klingeln 0933111222", rb"MODEM: 1 Incoming")
    m.says("dienste-klingelt", ["Incoming call", "Decline"], 20)
    at = len(m.buf)
    m.click_filled("dienste-annehmen", ACCENT)
    m.wait("answering did not reach the modem", lambda: re.search(rb"MODEM: 1 Active", m.buf[at:]), 20)
    m.says("dienste-gespraech", ["0933111222"], 20)
    modem(m, "ende", rb"MODEM: frei")
    m.says("dienste-verlauf", ["0933111222"], 20)
    # the person calls back from the history
    at = len(m.buf)
    m.click_text("dienste-zurueckrufen", "Call again")
    m.wait("the call did not reach the modem", lambda: re.search(rb"MODEM: 1 (Dialing|Alerting)", m.buf[at:]), 30)
    modem(m, "ende", rb"MODEM: frei")
    # each person has a list of their own (OFFEN-PLAN 1.6); nothing of it stands in the device's
    m.wait("the calls are not in the person's history on disk", lambda: "\n".join(
        m.sh(f"cat {WORK_BEHIND}/data/calls/people/{PERSON}/calls.log")).count("0933111222") >= 2, 20)
    if any("0933111222" in x for x in m.sh(f"cat {WORK_BEHIND}/data/calls/calls.log 2>/dev/null")):
        raise Fehler("the calls stand in the device's list too")
    return "a call rang in the system's band, answered, shown, ended; called back; both in the history"


WORK_BEHIND = "/data/dienste"
PERSON = "tester"  # who is signed in (examples/appstest/asking.rs)
BEHIND = {"disks": drives, "phone": phone}


# ---- the test server on this computer ----------------------------------------------------------------------------

SITE = ""
DOWNLOAD = bytes(range(256)) * 1024


def tone(hz, seconds=20, rate=22050):
    """A WAV file with one tone."""
    out = io.BytesIO()
    with wave.open(out, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(b"".join(struct.pack("<h", int(9000 * math.sin(2 * math.pi * hz * i / rate)))
                               for i in range(rate * seconds)))
    return out.getvalue()


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/seite.html":
            kind, body = "text/html; charset=utf-8", (b"<!doctype html><title>Prueflauf</title><h1>LOKALE SEITE</h1>"
                                                      b"<p>Der Kern hat sie geladen.</p>")
        elif self.path == "/zwei.html":
            kind, body = "text/html; charset=utf-8", b"<!doctype html><title>Zwei</title><h1>ZWEITE SEITE</h1>"
        elif self.path == "/paket.bin":
            kind, body = "application/octet-stream", DOWNLOAD
        elif self.path == "/ton.wav":
            kind, body = "audio/wav", tone(660)
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def last_words(m, app):
    """An app that ended by itself leaves only an empty screen: how it ended and the last lines it wrote."""
    try:
        ok, state, _ = m.ask(f"stand {app}")
        if not ok or "state=running" in state:
            return ""
        lines = m.ask(f"ausgabe {app}")[2]
    except Fehler:
        return ""
    return f" ({app}: {state}; its last lines: {' / '.join(lines[-8:])[:600]})"


def main():
    global SITE
    img, disk, prefix, parts = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
    # SITE_PORT: known to the probe's manifests (apps-funktion.sh); any free port otherwise
    server = http.server.ThreadingHTTPServer(("127.0.0.1", int(os.environ.get("SITE_PORT", "0"))), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    # the browser's own gate reaches only public addresses: the emulated network has one, its host is this computer
    net = "net=11.7.7.0/24,host=11.7.7.2,dns=11.7.7.99,dhcpstart=11.7.7.100"
    SITE = f"http://11.7.7.2:{server.server_address[1]}"
    bad, good = [], []

    def verdict(m, part, app, run):
        t = time.time()
        try:
            said = run()
            print(f"FUNKTION {part} {app}: OK ({said}; {time.time() - t:.0f} s)", flush=True)
            good.append(app)
            return True
        except Fehler as e:
            seen = "" if part == "rechte" or "read:" in str(e) else f" (screen: {m.read(f'{part}-{app}-fehler')[:300]})"
            print(f"FUNKTION {part} {app}: FEHLER {e}{seen}{last_words(m, app)}", flush=True)
            bad.append(f"{part}/{app}")
            return False

    def machine(name, work, apps, run, options="", extra=(), own=None):
        m = Machine(img, own or disk, f"{prefix}-{name}", net, extra)
        try:
            m.boot(f"/bin/appstest --bin /bin --work {work} --apps {apps} --group-root /sys/fs/cgroup --konsole"
                   + " --shell /bin/busybox" + (" --wieder" if name == "neustart" else "") + options)
            run(m)
        except Fehler as e:
            print(f"FUNKTION {name}: FEHLER {e}", flush=True)
            bad.append(name)
        finally:
            m.close()

    def step(m, part, app, run):
        verdict(m, part, app, run)
        m.ask(f"stop {'files' if app == 'rar' else app}")
        m.ask("stop terminal")  # (part funktion, tasks: the app it ends)
        m.pump(0.5)

    apps_dir = os.environ["APPS_DIR"]  # the manifests of the image (apps-funktion.sh)
    with open(os.path.join(apps_dir, "apps.txt"), encoding="utf-8") as f:
        ids = f.read().split()

    def first(m):
        empty = m.shot("leer")
        latin(m)
        m.must("sh sh /apptest/daten/anlegen.sh " + AREAS)
        # before part funktion: that one leaves the light theme, and the picker's buttons are found in the dark one
        for app, run in AUSWAHL.items() if "auswahl" in parts else []:
            step(m, "auswahl", app, lambda: run(m))
            m.ask("stop files")
            m.ask("stop editor")  # (its window must not stand in the next part when this one failed)
            m.sh(f"cd {AREAS}/documents && rm -rf auswahl.txt auswahl-zwei.txt modelle")
        for app in ids if "zweites" in parts else []:
            if app in ZWEITES:
                step(m, "zweites", app, lambda: second(m, app))
            elif app == "browser":
                step(m, "zweites", app, lambda: link(m))
        for app, run in FUNKTION.items():
            if "funktion" in parts and (not ONLY or app in ONLY):
                step(m, "funktion", app, lambda: run(m))
        for app, name, words in DAMAGED if "kaputt" in parts else []:
            step(m, "kaputt", app, lambda: damaged(m, app, name, words))
        for name, does in LOST if "kaputt" in parts else []:
            step(m, "kaputt", "pdf", lambda: lost_page(m, name, does))
        if "voll" in parts:
            verdict(m, "voll", "kern", lambda: no_room_lost(m))
            step(m, "voll", "editor", lambda: full(m))
            step(m, "voll", "files", lambda: full_copy(m))
        for app in ids if "absturz" in parts else []:
            step(m, "absturz", app, lambda: crash(m, app, empty))
        if "speicher" in parts:
            for app in ids:
                step(m, "speicher", app, lambda: rest(m, app))
            verdict(m, "speicher", "alle", lambda: leak(m, ids))

        # a file as an app left it before 23.12.2026: its own group, closed for the others (part neustart)
        m.must(f"sh cd {AREAS}/documents && echo n > bestand.txt && chown 20004:20004 bestand.txt "
               "&& chmod 600 bestand.txt; sync")

    if set(parts) & {"funktion", "auswahl", "zweites", "kaputt", "voll", "absturz", "speicher"}:
        machine("funktion", WORK, "/apptest", first)
    if "neustart" in parts:
        machine("neustart", WORK, "/apptest", lambda m: verdict(m, "neustart", "editor+settings", lambda: again(m)))
    sticks = [x for n in STICKS for x in (
        "-drive", f"if=none,id=stick-{n},format=raw,snapshot=on,file={apps_dir}/../sticks/{n}.img")]
    if "dienste" in parts:
        def behind(m):
            m.must("setze region.language en")
            latin(m)
            m.must("sh mkdir -p /media && chmod 755 /media")  # as in the image: the drive service looks into it
            for app, run in BEHIND.items():
                step(m, "dienste", app, lambda: run(m))

        written = [x for n in ("fat", "ext", "leer") for x in (
            "-drive", f"if=none,id=stick-{n},format=raw,discard=unmap,file={apps_dir}/../sticks/{n}.img")]
        machine("dienste", WORK_BEHIND, "/apptest", behind, " --dienste", written)
    if "laden" in parts:
        def shop(m):
            m.must("setze region.language en")
            latin(m)
            m.must("sh mkdir -p /media && chown 0:836 /media && chmod 770 /media")
            m.start("store")
            m.key("meta_l+up")  # the whole screen: four sources in a list
            m.pump(2)
            for name, run in SHOP.items():
                verdict(m, "laden", name, lambda: run(m))

        machine("laden", WORK_SHOP, "/apptest", shop, " --laden /apptest/laden/probe.ed25519", sticks)
    if "fremd" in parts:
        def others(m):
            m.must("setze region.language en")
            latin(m)
            m.must("sh sh /apptest/daten/anlegen.sh " + AREAS)
            for name, run in FOREIGN.items():
                if name in (ONLY or [n for n in FOREIGN if n == "dialog" or n not in ASKING]):
                    verdict(m, "fremd", name, lambda: foreign(m, run))
                for app in ("files", "settings", PAD, *(what[1] for what in ASKING.values())):
                    m.ask(f"stop {app}")

        machine("fremd", WORK_FOREIGN, "/apptest", others, " --fremd", own=os.environ["FREMD_DISK"])
    if {"ton", "umzug"} & set(parts):  # umzug: that machine alone
        def let(m):
            m.pump(12)
            for app in ("browser", "media", "camera", "editor"):
                step(m, "ton", app + "-zelle", lambda: let_in(m, app))
                m.ask(f"stop {app}")

        def card(wav, kind="hda-output"):
            return ["-audiodev", f"wav,id=snd,path={wav}", "-device", "intel-hda", "-device", f"{kind},audiodev=snd",
                    "-audiodev", "none,id=still"]

        def sounds(m):
            m.must("setze region.language en")
            latin(m)
            m.must("sh sh /apptest/daten/anlegen.sh " + AREAS)
            m.pump(12)
            step(m, "ton", "media", lambda: plays(m, prefix + "-ton.wav", 421, lambda: m.start(
                "media", "files://media-music/ton.wav")))
            step(m, "ton", "phone", lambda: rings(m, prefix + "-ton.wav"))
            step(m, "ton", "browser", lambda: plays(m, prefix + "-ton.wav", 660, lambda: browser_sound(m)))
            m.ask("stop browser")
            step(m, "ton", "leser", lambda: reader(m, prefix + "-ton.wav"))
            step(m, "ton", "settings", lambda: apps_geraete.two_cards(m, buttons))

        if "ton" in parts:
            machine("tonzelle", "/data/tonprobe", "/apptest/probe", let, " --dienste", card(prefix + "-tonzelle.wav"))
            machine("ton", "/data/ton", "/apptest", sounds, " --dienste", card(prefix + "-ton.wav"))
        # (a card with a microphone: the page of the settings shows its level while it is open)
        here, there = prefix + "-umzug.wav", prefix + "-umzug-zwei.wav"

        def moves(m):
            m.must("setze region.language en")
            latin(m)
            m.must("sh sh /apptest/daten/anlegen.sh " + AREAS)
            verdict(m, "ton", "umzug", lambda: apps_geraete.moves(m, here, there, buttons))

        machine("umzug", "/data/umzug", "/apptest", moves, " --dienste",
                card(here, "hda-duplex") + ["-audiodev", f"wav,id=zweite,path={there}"])
    # once with a camera that gives JPEG, once with one that has only uncompressed pictures (the camera service makes the JPEG)
    for way, name in (("iso", "kamera"), ("yuy2", "kamera-roh")) if "kamera" in parts else ():
        cam = Camera(f"{prefix}-{way}", way)

        def watch(m, cam=cam, name=name):
            m.must("setze region.language en")
            latin(m)
            m.must("sh sh /apptest/daten/anlegen.sh " + AREAS)
            step(m, name, "camera", lambda: camera(m, cam))

        try:
            machine(name, "/data/" + name, "/apptest", watch, " --dienste", cam.args())
        finally:
            cam.end()
    if "huelle" in parts:
        import apps_huelle
        apps_huelle.run(sys.modules[__name__], machine, prefix, verdict)
    if "fern" in parts:
        import apps_fern
        apps_fern.run(sys.modules[__name__], img, disk, prefix, verdict)
    if "rechte" in parts:
        manifests = {}
        for app in ids:
            with open(os.path.join(apps_dir, app + ".toml"), "rb") as f:
                manifests[app] = tomllib.load(f)
        uids = set()

        def probe(m):
            # a drive, as the kernel mounts one below /media (launcher.toml drives_root)
            m.must("sh mkdir -p /media && chown 0:836 /media && chmod 770 /media")
            for app in ids:
                step(m, "rechte", app, lambda: rights(m, app, manifests, uids))

        machine("rechte", "/data/probe", "/apptest/probe", probe)
    print(f"APPS-FUNKTION: FEHLER {' '.join(bad)}" if bad or not good else f"APPS-FUNKTION: ALLES OK ({len(good)})")
    return 1 if bad or not good else 0


if __name__ == "__main__":
    sys.exit(main())
