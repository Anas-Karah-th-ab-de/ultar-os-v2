#!/usr/bin/env python3
"""What the everyday system apps really do on the Ultar kernel in QEMU (tools/kern-test/apps-funktion.sh).

apps-e2e.sh shows that every app starts with a window; here each app is used as a person uses it: keys and pointer
go through QEMU's emulated USB keyboard and tablet, the windows are read from the screen (tesseract), and what an
app claims is checked where it counts – in the files, the processes and the settings' store, asked as root outside
the app's cell through `appstest --konsole` (system/core/ultar-launcher/examples/appstest/konsole.rs).

   apps-funktion.py <esp.img> <data disk> <output prefix> <part> …

Parts:
   funktion    every app's work (editor, Files, terminal, pictures, PDF, media, tasks, browser, settings)
One line `FUNKTION <part> <app>: OK …` / `FEHLER …` per app and part, last line `APPS-FUNKTION: ALLES OK (…)`.
Environment: MEM (3072), SMP (4), APPS_ONLY."""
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
MARK = "Ultar 4711"  # what the test writes
ONLY = os.environ.get("APPS_ONLY", "").split()


class Fehler(Exception):
    """A step did not do what it should."""


class Machine(vmin.Vm):
    """The test image with the emulated keyboard and tablet, the serial console as command line."""

    def __init__(self, img, disk, prefix, net):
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
                "-qmp", f"unix:{self.qmp_path},server,nowait", "-serial", "stdio"]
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
        end = time.time() + seconds
        while True:
            text = screen_text.norm(self.read(name))
            low = text.lower().replace(" ", "")
            missing = [w for w in words if screen_text.norm(w).lower().replace(" ", "") not in low]
            if not missing:
                return text
            if time.time() > end:
                raise Fehler(f"not on the screen: {missing} (read: {text[:300]})")
            self.pump(0.5)

    def click_text(self, name, phrase):
        _, png = self.picture(name)
        at = screen_text.find(png, phrase, (0, 0, *self.size))
        if at is None:
            raise Fehler(f"“{phrase}” is not on the screen (read: {self.read(name)[:300]})")
        self.click(*at)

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
    m.says("editor-wieder", [MARK])
    m.key("ctrl+end")
    m.type(" plus")
    m.key("ctrl+s")
    m.wait("the second save did not arrive", lambda: cat(m, file) == MARK + " plus")
    return "typed, named, saved, opened again, changed, saved"


def files(m):
    doc = f"{AREAS}/documents"
    m.start("files", "files://documents")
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
    m.pump(1)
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
    m.type("zweite.txt")
    m.key("ret")
    m.wait("the copy was not renamed", lambda: ls(m, doc + "/projekt") == ["zweite.txt"])
    m.pump(0.5)
    m.click_text("files-zweite", "zweite")
    m.key("delete")
    m.wait("not in the trash", lambda: ls(m, doc + "/projekt") == [])
    m.key("ctrl+z")
    m.wait("not taken back", lambda: ls(m, doc + "/projekt") == ["zweite.txt"])
    # search from the folder above
    m.key("alt+up")
    m.pump(1)
    m.key("ctrl+f")
    m.type("zweite")
    m.says("files-suche", ["zweite.txt"])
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
    m.says("images-auf", ["BILD 4711"])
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
    m.stop("terminal")
    return "processes listed"


def settings(m):
    m.start("settings", "settings://appearance")
    m.says("settings-seite", ["Appearance"])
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
    m.key("ctrl+l")
    m.type(SITE + "/paket.bin")
    m.key("ret")
    m.wait("the download did not arrive", lambda: "paket.bin" in ls(m, f"{AREAS}/downloads"), 20)
    want = m.sh(f"wc -c < {AREAS}/downloads/paket.bin")
    if want != [str(len(DOWNLOAD))]:
        raise Fehler(f"the download has {want} bytes, not {len(DOWNLOAD)}")
    return "local page shown, file downloaded whole"


FUNKTION = {"editor": editor, "files": files, "terminal": terminal, "images": images, "pdf": pdf, "media": media,
            "tasks": tasks, "browser": browser, "settings": settings}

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
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    # the browser's own gate reaches only public addresses: the emulated network has one, its host is this computer
    net = "net=11.7.7.0/24,host=11.7.7.2,dns=11.7.7.3,dhcpstart=11.7.7.15"
    SITE = f"http://11.7.7.2:{server.server_address[1]}"
    bad, good = [], []

    def verdict(part, app, run):
        t = time.time()
        try:
            said = run()
            print(f"FUNKTION {part} {app}: OK ({said}; {time.time() - t:.0f} s)", flush=True)
            good.append(app)
        except Fehler as e:
            print(f"FUNKTION {part} {app}: FEHLER {e}", flush=True)
            bad.append(f"{part}/{app}")

    command = f"/bin/appstest --bin /bin --work {WORK} --apps /apptest --group-root /sys/fs/cgroup --konsole"
    if "funktion" in parts:
        m = Machine(img, disk, f"{prefix}-funktion", net)
        try:
            m.boot(command)
            m.must("sh sh /apptest/daten/anlegen.sh " + AREAS)
            for app, run in FUNKTION.items():
                if ONLY and app not in ONLY:
                    continue
                verdict("funktion", app, lambda: run(m))
                m.ask(f"stop {app}")
                m.pump(0.5)
        except Fehler as e:
            print(f"FUNKTION start: FEHLER {e}")
            bad.append("funktion/start")
        finally:
            m.close()
    print(f"APPS-FUNKTION: FEHLER {' '.join(bad)}" if bad or not good else f"APPS-FUNKTION: ALLES OK ({len(good)})")
    return 1 if bad or not good else 0


if __name__ == "__main__":
    sys.exit(main())
