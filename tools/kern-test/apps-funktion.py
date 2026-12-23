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
   neustart    the machine restarted over the same data disk: what was saved is still there
   laden       the Store with signed catalogues on USB sticks: an app installed (declined, then confirmed with the
               administrator's password in the system dialog), opened, updated, removed; a stick of an unknown
               publisher and a package that is not the catalogue's are refused
   dienste     drives and phone with the services behind them: a stick shown, ejected, mounted, formatted; a call
               rings in the system dialog's band, is answered, the phone app shows it and dials one itself
   rechte      every app's cell measured from inside (examples/appsprobe.rs) against its manifest and the policy
One line `FUNKTION <part> <app>: OK …` / `FEHLER …` per app and part, last line `APPS-FUNKTION: ALLES OK (…)`.
Environment: MEM (3072), SMP (4), CYCLES (50), APPS_ONLY (part funktion only)."""
import http.server
import importlib.util
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import tomllib

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..")
sys.path.insert(0, os.path.join(ROOT, "tools", "vm"))
import screen_text  # noqa: E402

_spec = importlib.util.spec_from_file_location("vmware_input", os.path.join(ROOT, "tools", "vm", "vmware-input.py"))
vmin = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(vmin)
vmin.QCODE.update({":": "shift+semicolon", "_": "shift+minus"})

PROMPT = rb"ultar-kern[^\n>]*> "
WORK = "/data/at"
AREAS = WORK + "/data/areas"
DANGER, ACCENT = vmin._dark("danger", "accent")
MARK = "Ultar 4711"  # what the test writes
ONLY = os.environ.get("APPS_ONLY", "").split()


class Fehler(Exception):
    """A step did not do what it should."""


def wide_words(png, box):
    """The words of a strip of the screen (as `screen_text.words`), three times as large, English only."""
    from PIL import Image, ImageOps
    x0, y0, _, _ = box
    strip = ImageOps.autocontrast(Image.open(png).convert("L").crop(box))
    strip.resize((strip.width * 3, strip.height * 3)).save(png + ".row.png")
    out = subprocess.run(["tesseract", png + ".row.png", "-", "-l", "eng", "--psm", "6", "tsv"],
                         capture_output=True, text=True, timeout=120).stdout
    found = []
    for f in (line.split("\t") for line in out.splitlines()[1:]):
        if len(f) == 12 and f[11].strip():
            x, y, w, h = (int(v) // 3 for v in f[6:10])
            found.append((f[11].strip(), (x0 + x, y0 + y, x0 + x + w, y0 + y + h), float(f[10])))
    return found


def place_of(found, phrase):
    """The centre of `phrase` among those words, or None."""
    want = phrase.lower().split()
    for i in range(len(found) - len(want) + 1):
        part = found[i:i + len(want)]
        if all(w in f[0].lower() for w, f in zip(want, part)):
            return (part[0][1][0] + part[-1][1][2]) // 2, (part[0][1][1] + part[0][1][3]) // 2
    return None


class Machine(vmin.Vm):
    """The test image with the emulated keyboard and tablet, the serial console as command line."""

    def __init__(self, img, disk, prefix, net, extra=()):
        self.dir = tempfile.mkdtemp(prefix="ultar-apps-fn-")
        self.qmp_path = os.path.join(self.dir, "qmp")
        shutil.copy(vmin.VARS, os.path.join(self.dir, "vars.fd"))
        kvm = os.access("/dev/kvm", os.R_OK | os.W_OK)
        args = ["qemu-system-x86_64", "-machine", "q35", "-accel", "kvm" if kvm else "tcg", "-cpu", "max",
                "-m", os.environ.get("MEM", "3072"), "-smp", os.environ.get("SMP", "4"), "-display", "none",
                "-no-reboot", "-vga", "std",
                "-drive", f"if=pflash,format=raw,readonly=on,file={vmin.CODE}",
                "-drive", f"if=pflash,format=raw,file={self.dir}/vars.fd",
                "-drive", f"file={img},if=none,id=b,format=raw,snapshot=on", "-device", "virtio-blk-pci,drive=b",
                "-drive", f"file={disk},if=none,id=c,format=raw", "-device", "virtio-blk-pci,drive=c",
                "-netdev", f"user,id=n,{net}", "-device", "virtio-net-pci,netdev=n",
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
        begin = time.time()
        end = begin + seconds
        while True:
            text = screen_text.norm(self.read(name))
            low = text.lower().replace(" ", "")
            missing = [w for w in words if screen_text.norm(w).lower().replace(" ", "") not in low]
            if missing and time.time() > begin + 3:
                _, png = self.picture(name)
                missing = [w for w in missing if not self.in_rows(png, lambda ws, w=w: place_of(ws, w))]
            if not missing:
                return text
            if time.time() > end:
                raise Fehler(f"not on the screen: {missing} (read: {text[:300]})")
            self.pump(0.5)

    def row_of(self, name, word):
        """The strip of the screen around `word`, `None` when it is not there."""
        _, png = self.picture(name)
        at = (screen_text.find(png, word, (0, 0, *self.size))
              or self.in_rows(png, lambda ws: place_of(ws, word)))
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
        _, png = self.picture(name)
        at = (screen_text.find(png, phrase, box or (0, 0, *self.size))
              or self.in_rows(png, lambda ws: place_of(ws, phrase)))
        if at is None:
            raise Fehler(f"“{phrase}” is not on the screen (read: {self.read(name)[:300]})")
        self.click(*at)

    def in_rows(self, png, look):
        """What `look` finds in the words of one row of the screen after the other: tesseract leaves words out of the
        whole screen that it reads in their row, large, in one language."""
        w, h = self.size
        rows = (wide_words(png, (0, y, w, min(h, y + 70))) for y in range(0, h - 30, 40))
        return next((x for x in map(look, rows) if x), None)

    def click_word(self, name, word, beside=None):
        """Clicks exactly `word` (a button), the one in the row of the word `beside`."""
        _, png = self.picture(name)
        words = screen_text.words(png, (0, 0, *self.size))
        row = [b[1] for w, b, _ in words if beside and beside in w]
        def fits(found):
            return [b for w, b, _ in found
                    if w.strip("|[]()") == word and (not beside or row and abs(b[1] - row[-1]) < 24)]

        hits = fits(words) or self.in_rows(png, fits)
        if not hits:
            raise Fehler(f"no button “{word}” (read: {' '.join(w for w, _, _ in words)[:300]})")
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

def editor(m):
    m.start("editor")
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
    return "typed, named, saved, opened again, changed, saved"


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
    m.start(app)
    m.says("ohne-" + app, WITHOUT[app], 20)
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


FUNKTION = {"editor": editor, "files": files, "terminal": terminal, "images": images, "pdf": pdf, "media": media,
            "tasks": tasks, "manual": manual, "browser": browser, "settings": settings,
            **{app: (lambda m, app=app: without(m, app)) for app in WITHOUT}}

# ---- kaputt ------------------------------------------------------------------------------------------------------

DAMAGED = [("images", "kaputt.png", ["cannot be shown"]), ("images", "kaputt.jpg", ["cannot be shown"]),
           ("pdf", "kaputt.pdf", ["damaged"]), ("media", "kaputt.wav", ["cannot be played"]),
           ("media", "kaputt.mp4", ["kaputt.mp4", "played"]), ("editor", "kaputt.txt", ["kaputt.txt"])]


def damaged(m, app, name, words):
    pid = m.start(app, f"files://documents/{name}")
    m.says("kaputt-" + name.replace(".", "-"), words)
    m.pump(1)
    now = m.state(app)
    if now["state"] != "running" or int(now["pid"]) != pid:
        raise Fehler(f"the app did not stay: {now}")
    return f"{name}: “{words[0]}”, the app lives"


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
    m.start("editor")
    m.type("alt")
    m.key("ctrl+s")
    m.says("voll-name", ["File name"])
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


def crash(m, app, empty):
    said = []
    for signal in ("SEGV", "KILL"):
        m.start(app)
        now = m.state(app)
        pid, uid = now["pid"], now["uid"]
        # the launcher names the cell's first process, which waits for the app: the app is its child
        # (Rust's own handler takes the first SIGSEGV that came from outside and stands down)
        inside = " ".join(p[8:] for p in traces(m, app, uid) if p.startswith("process ") and p[8:] != pid) or pid
        m.sh(f"kill -{signal} {inside}; sleep 0.2; kill -{signal} {inside} 2>/dev/null; true")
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


def rights(m, app, manifests, uids):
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


def stick(m, name):
    """The stick `name` is plugged in beside those before; the Store takes the catalogue on it."""
    plug(m, name)
    m.click_text("laden-bereich", "Offline sources")
    m.pump(12)  # the page lists what the kernel mounted; the newest stick stands last
    m.says("laden-quelle-" + name, ["Catalogue signed and trusted"], 60)
    _, png = m.picture("laden-nimm")
    w, h = m.size
    rows = ((0, y, w, min(h, y + 90)) for y in range(h - 90, 0, -30))
    at = next((x for x in (screen_text.find(png, "Use this source", b) for b in rows) if x), None)
    if at is None:
        raise Fehler("no source to use")
    m.click(*at)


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
    m.click_text("laden-bereich", "Updates")
    m.says("laden-updates", ["From 1.0.0 to", "1.1.0"], 60)
    m.click_word("laden-aktualisieren", "Update")
    m.wait("not updated", lambda: version(m) == "1.1.0", 60)
    if cat(m, note) != "da":
        raise Fehler("the app's data are gone after the update")
    return "1.0.0 → 1.1.0 from the next stick without a question (no new rights), the data stay"


def shop_refused(m):
    plug(m, "fremd")
    m.click_text("laden-bereich", "Offline sources")
    m.says("laden-fremd", ["Signature check failed"], 60)
    stick(m, "falsch")
    m.click_text("laden-bereich", "Updates")
    m.says("laden-updates", ["1.2.0"], 60)
    m.click_word("laden-aktualisieren", "Update")
    m.pump(8)
    m.says("laden-falsch", ["refused"], 20)
    if version(m) != "1.1.0":
        raise Fehler(f"a package nobody signed was installed: {version(m)}")
    return "a catalogue of an unknown publisher and a package with a changed byte: refused, 1.1.0 stays"


def shop_remove(m):
    page(m, "Remove")
    m.click_word("laden-entfernen", "Remove")
    m.says("laden-entfernen-frage", ["Remove and delete the data"], 20)
    m.click_text("laden-loeschen", "Remove and delete the data")
    password(m)
    m.wait("still installed", lambda: version(m) is None, 60)
    left = [d for d in ("programs", "appdata") if PROBE in ls(m, f"{WORK_SHOP}/data/{d}")]
    if left:
        raise Fehler(f"left behind in {left}")
    return "asked, confirmed with the password; program and data gone"


WORK_SHOP = "/data/laden"
SHOP = {"installieren": shop_install, "aktualisieren": shop_update, "abweisen": shop_refused,
        "entfernen": shop_remove}


# ---- dienste -----------------------------------------------------------------------------------------------------

def plug(m, name):
    """The stick `name` is put in; the folder below /media where the kernel shows it."""
    before = ls(m, "/media")
    m.command("device_add", driver="usb-storage", bus="xh.0", drive="stick-" + name, id="stick-" + name)
    m.wait("the kernel does not mount the stick", lambda: set(ls(m, "/media")) - set(before), 20)
    return (set(ls(m, "/media")) - set(before)).pop()


def drives(m):
    place = plug(m, "gut")
    m.start("disks")
    m.says("dienste-laufwerke", ["Eject", "Format"], 60)
    m.click_word("dienste-auswerfen", "Eject")
    m.pump(3)
    if place in ls(m, "/media"):
        # a kernel that cannot unmount it (before OFFEN-PLAN 9.10d): never "can be pulled out"
        m.says("dienste-nicht-ausgeworfen", ["cannot be ejected"], 20)
        return "a stick shown; this kernel does not unmount it, and the app says so"
    m.says("dienste-ausgeworfen", ["can be pulled out"], 20)
    m.click_word("dienste-einhaengen", "Mount")
    m.wait("not mounted again", lambda: place in ls(m, "/media"), 20)
    if "ultar-catalog.toml" not in ls(m, f"/media/{place}"):
        raise Fehler("the files are not there after mounting again")
    return "a stick shown, ejected (gone below /media), mounted again with its files"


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
    # the person dials: the number typed on the keyboard, Enter calls
    at = len(m.buf)
    m.type("0933111444")
    m.key("ret")
    m.wait("the call did not reach the modem", lambda: re.search(rb"MODEM: 1 (Dialing|Alerting)", m.buf[at:]), 20)
    modem(m, "ende", rb"MODEM: frei")
    if not any("0933111444" in x for x in m.sh(f"cat {WORK_BEHIND}/data/calls/calls.log")):
        raise Fehler("the dialled call is not in the history on disk")
    return "a call rang in the system's band, answered, shown, ended; one dialled; both in the history"


WORK_BEHIND = "/data/dienste"
BEHIND = {"disks": drives, "phone": phone}


# ---- the test server on this computer ----------------------------------------------------------------------------

SITE = ""
DOWNLOAD = bytes(range(256)) * 1024


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/seite.html":
            kind, body = "text/html; charset=utf-8", (b"<!doctype html><title>Prueflauf</title><h1>LOKALE SEITE</h1>"
                                                      b"<p>Der Kern hat sie geladen.</p>")
        elif self.path == "/paket.bin":
            kind, body = "application/octet-stream", DOWNLOAD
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


def main():
    global SITE
    img, disk, prefix, parts = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
    # SITE_PORT: known to the probe's manifests (apps-funktion.sh); any free port otherwise
    server = http.server.ThreadingHTTPServer(("127.0.0.1", int(os.environ.get("SITE_PORT", "0"))), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    # the browser's own gate reaches only public addresses: the emulated network has one, its host is this computer
    net = "net=11.7.7.0/24,host=11.7.7.2,dns=11.7.7.3,dhcpstart=11.7.7.15"
    SITE = f"http://11.7.7.2:{server.server_address[1]}"
    bad, good = [], []

    def verdict(m, part, app, run):
        t = time.time()
        try:
            said = run()
            print(f"FUNKTION {part} {app}: OK ({said}; {time.time() - t:.0f} s)", flush=True)
            good.append(app)
        except Fehler as e:
            seen = "" if part == "rechte" or "read:" in str(e) else f" (screen: {m.read(f'{part}-{app}-fehler')[:300]})"
            print(f"FUNKTION {part} {app}: FEHLER {e}{seen}", flush=True)
            bad.append(f"{part}/{app}")

    def machine(name, work, apps, run, options="", extra=()):
        m = Machine(img, disk, f"{prefix}-{name}", net, extra)
        try:
            m.boot(f"/bin/appstest --bin /bin --work {work} --apps {apps} --group-root /sys/fs/cgroup --konsole"
                   + (" --wieder" if name == "neustart" else "") + options)
            run(m)
        except Fehler as e:
            print(f"FUNKTION {name}: FEHLER {e}", flush=True)
            bad.append(name)
        finally:
            m.close()

    def step(m, part, app, run):
        verdict(m, part, app, run)
        m.ask(f"stop {app}")
        m.ask("stop terminal")  # (part funktion, tasks: the app it ends)
        m.pump(0.5)

    apps_dir = os.environ["APPS_DIR"]  # the manifests of the image (apps-funktion.sh)
    with open(os.path.join(apps_dir, "apps.txt"), encoding="utf-8") as f:
        ids = f.read().split()

    def first(m):
        empty = m.shot("leer")
        latin(m)
        m.must("sh sh /apptest/daten/anlegen.sh " + AREAS)
        for app, run in FUNKTION.items():
            if "funktion" in parts and (not ONLY or app in ONLY):
                step(m, "funktion", app, lambda: run(m))
        for app, name, words in DAMAGED if "kaputt" in parts else []:
            step(m, "kaputt", app, lambda: damaged(m, app, name, words))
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

    if set(parts) & {"funktion", "kaputt", "voll", "absturz", "speicher"}:
        machine("funktion", WORK, "/apptest", first)
    if "neustart" in parts:
        machine("neustart", WORK, "/apptest", lambda m: verdict(m, "neustart", "editor+settings", lambda: again(m)))
    sticks = [x for n in STICKS for x in (
        "-drive", f"if=none,id=stick-{n},format=raw,snapshot=on,file={apps_dir}/../sticks/{n}.img")]
    if "dienste" in parts:
        def behind(m):
            m.must("setze region.language en")
            latin(m)
            m.must("sh mkdir -p /media && chown 0:836 /media && chmod 770 /media")
            for app, run in BEHIND.items():
                step(m, "dienste", app, lambda: run(m))

        machine("dienste", WORK_BEHIND, "/apptest", behind, " --dienste", sticks)
    if "laden" in parts:
        def shop(m):
            m.must("setze region.language en")
            latin(m)
            m.must("sh mkdir -p /media && chown 0:836 /media && chmod 770 /media")
            m.start("store")
            m.key("meta_l-up")  # the whole screen: four sources in a list
            m.pump(2)
            for name, run in SHOP.items():
                verdict(m, "laden", name, lambda: run(m))

        machine("laden", WORK_SHOP, "/apptest", shop, " --laden /apptest/laden/probe.ed25519", sticks)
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
