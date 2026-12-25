#!/usr/bin/env python3
"""A remote test always gives the machine back (kernel/ultar-kern/src/ferntest.rs), run by ferntest-ende.sh.

ferntest-ende.py <laboratory.img> <shipped.img> <work directory>: both images carry `ultar/ferntest` ("900 kalt")
and an empty `ultar/kernlog.txt`; <shipped.img> has a kernel without the feature `ferntest` (counter-check).
Keys go through the QEMU monitor (sendkey); how the guest ended comes from QMP: "guest-reset" (restart),
"guest-shutdown" (switched off) or nothing (still running). NUR=<part of a name>: only those cases. Environment: QARGS.
Verdict: "FERNTEST-ENDE: ALLES OK (<n> checks)"."""
import json, os, re, select, shutil, socket, subprocess, sys, time

LAB, SHIPPED, WORK = sys.argv[1:4]
PROMPT = rb"ultar-kern[^\n>]*> "
USB = ["-device", "qemu-xhci,id=x", "-device", "usb-kbd,bus=x.0"]
# a surface that hangs: a program holds the input nodes and is stopped, two more compute without end
HANG = ("/bin/busybox sh -c '/bin/weckziel eingabe 60 & sleep 3; kill -STOP $!; echo STEHT; "
        "(while :; do :; done) & while :; do :; done'")


class Guest:
    def __init__(self, name, image, extra, smp=2):
        base = f"{WORK}/{name}"
        self.image, self.buf, self.seen = f"{base}.img", b"", b""
        shutil.copy(image, self.image)
        shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", f"{base}.fd")
        self.log = open(f"{base}.log", "wb")
        self.p = subprocess.Popen(
            ["qemu-system-x86_64", "-machine", "q35", "-m", "1024", "-smp", str(smp), "-cpu", os.environ.get("CPU", "max"),
             "-display", "none", "-no-reboot", "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
             "-drive", f"if=pflash,format=raw,file={base}.fd", "-drive", f"file={self.image},if=none,id=b,format=raw",
             "-device", "virtio-blk-pci,drive=b", "-serial", "stdio", "-qmp", f"unix:{base}.qmp,server,nowait"]
            + extra + os.environ.get("QARGS", "").split(), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        end = time.monotonic() + 20
        self.qmp = socket.socket(socket.AF_UNIX)
        while True:
            try:
                self.qmp.connect(f"{base}.qmp")
                break
            except OSError:
                if time.monotonic() > end:
                    raise
                time.sleep(0.1)
        self.answers = b""
        self.command("qmp_capabilities")

    def command(self, what, **args):
        self.qmp.sendall(json.dumps({"execute": what, "arguments": args}).encode() + b"\n")

    def read(self, seconds):
        for s in select.select([self.p.stdout, self.qmp], [], [], seconds)[0]:
            new = os.read(s.fileno(), 65536)
            if s is self.qmp:
                self.answers += new
            else:
                self.buf += new
                self.seen += new
                self.log.write(new)
                self.log.flush()

    def until(self, want, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            m = re.search(want, self.buf)
            if m:
                self.buf = self.buf[m.end():]
                return True
            if self.p.poll() is not None:
                return False
            self.read(0.3)
        return False

    def say(self, line):
        self.p.stdin.write(line.encode() + b"\n")
        self.p.stdin.flush()

    def cad(self, pause):
        self.command("human-monitor-command", **{"command-line": "sendkey ctrl-alt-delete 60"})
        self.wait(time.monotonic() + pause)

    def wait(self, end):
        while time.monotonic() < end:
            self.read(0.1)

    def typed(self, letter):
        """Types a letter at the prompt; when it comes back, the kernel has taken every key sent before it, too."""
        self.buf = b""
        self.command("human-monitor-command", **{"command-line": f"sendkey {letter} 60"})
        return self.until(letter.encode(), 30)

    def over(self, seconds):
        """Whether the guest ended within `seconds`."""
        end = time.monotonic() + seconds
        while time.monotonic() < end and b'"SHUTDOWN"' not in self.answers and self.p.poll() is None:
            self.read(0.3)
        return b'"SHUTDOWN"' in self.answers or self.p.poll() is not None

    def end(self, seconds):
        """How the guest ended within `seconds`, and after how long; then QEMU is gone."""
        t0 = time.monotonic()
        why = "laeuft"
        while time.monotonic() - t0 < seconds:
            m = re.search(rb'"SHUTDOWN".*?"reason": "([a-z-]+)"|"reason": "([a-z-]+)"[^\n]*"SHUTDOWN"', self.answers)
            if m:
                why = (m[1] or m[2]).decode()
                break
            if self.p.poll() is not None:
                why = "QEMU weg"
                break
            self.read(0.3)
        took = time.monotonic() - t0
        self.p.kill()
        self.p.wait()
        self.log.close()
        return why, took

    def kernlog(self):
        return subprocess.run(["mtype", "-i", self.image, "::/ultar/kernlog.txt"], capture_output=True).stdout


n, fails = 0, []


def check(ok, what):
    global n
    n += 1
    print(("ok    " if ok else "FAIL  ") + what, flush=True)
    if not ok:
        fails.append(what)


def guest(name, image=LAB, extra=(), **kw):
    if os.environ.get("NUR", "") not in name:
        return None
    g = Guest(name, image, list(extra), **kw)
    if not g.until(PROMPT, 90):
        check(False, f"{name}: no prompt")
        g.end(0)
        return None
    return g


def keys(name, extra, hang):
    g = guest(name, extra=extra)
    if not g:
        return
    if hang:
        g.say(HANG)
        check(g.until(rb"\nSTEHT", 30), f"{name}: the reader of the keys stands still")
    # on a busy computer the guest may stand still for seconds in between, and the three presses come to it more than five
    # seconds apart (CI run 51762113224, 10 s from start to prompt): whoever sits there presses again
    for _ in range(3):
        for _ in range(3):
            g.cad(0.7)
        if g.over(8 if not hang else 14):
            break
    why, took = g.end(40)
    check(why == "guest-reset", f"{name}: three times Ctrl+Alt+Del restarts the machine ({why} after {took:.0f} s)")
    text = g.kernlog()
    check(b"Strg+Alt+Entf dreimal" in text and b"Dateisysteme abgeschlossen" in text, f"{name}: the record on the start partition holds the end")


keys("ps2", [], False)
keys("ps2-haengt", [], True)
keys("usb", USB, False)
keys("usb-haengt", USB, True)

if g := guest("zwei"):
    g.cad(0.7)
    g.cad(0.7)
    why, _ = g.end(15)
    check(why == "laeuft", f"two presses end nothing ({why})")
if g := guest("langsam"):
    # the third press is sent once the first was taken more than five seconds ago: a busy computer that hands keys on late
    # cannot bring three of them within the five seconds
    sent, taken = 0, [0, 0]
    for letter in "qxjw":
        g.wait(max(sent + 3.2, taken[-2] + 5.6))
        sent = time.monotonic()
        g.cad(0)
        if not g.typed(letter):
            break
        taken.append(time.monotonic())
    why, _ = g.end(10)
    check(why == "laeuft", f"presses 3 s apart end nothing ({why})")
if g := guest("gehalten"):
    # held down: the keyboard repeats Del, that is one press
    g.command("human-monitor-command", **{"command-line": "sendkey ctrl-alt-delete 4000"})
    why, _ = g.end(12)
    check(why == "laeuft", f"the keys held down for 4 s end nothing ({why})")

if g := guest("aus"):
    g.say("/bin/ausschalttest aus")
    why, _ = g.end(40)
    check(why == "guest-reset", f"power-off by a program during the test restarts the machine ({why})")
if g := guest("panik"):
    g.say("testfehler panik")
    why, _ = g.end(40)
    check(why == "guest-reset", f"a kernel stop during the test restarts the machine ({why})")
if g := guest("schleife"):
    g.say("testfehler schleife")
    why, took = g.end(60)
    check(why == "guest-reset" and took > 8, f"core 0 turning in the kernel: the heartbeat restarts ({why} after {took:.0f} s)")
if g := guest("steht"):
    g.say("testfehler wachhund")
    why, took = g.end(60)
    check(why == "guest-reset" and took > 8, f"core 0 dead with interrupts off, no watchdog: another core restarts ({why} after {took:.0f} s)")
if g := guest("ruhe"):
    why, _ = g.end(50)
    check(why == "laeuft", f"an idle kernel keeps its heartbeat ({why})")
if g := guest("rechnet"):
    g.say("/bin/busybox sh -c '(while :; do :; done) & (while :; do :; done) & while :; do :; done'")
    why, _ = g.end(50)
    check(why == "laeuft", f"computing programs on every core keep the heartbeat ({why})")

# counter-check: the same image with a kernel without the feature
if g := guest("release-tasten", SHIPPED):
    for _ in range(3):
        g.cad(0.7)
    why, _ = g.end(30)
    check(why == "laeuft" and b"[ferntest]" not in g.seen, f"kernel without ferntest: the keys do nothing ({why})")
    check(b"ultar" not in g.kernlog(), "kernel without ferntest: nothing written to the start partition")
if g := guest("release-aus", SHIPPED):
    g.say("/bin/ausschalttest aus")
    why, _ = g.end(40)
    check(why == "guest-shutdown", f"kernel without ferntest: power-off switches off ({why})")

if fails:
    print(f"FERNTEST-ENDE: FEHLER ({len(fails)} of {n})")
    sys.exit(1)
print(f"FERNTEST-ENDE: ALLES OK ({n} checks)")
