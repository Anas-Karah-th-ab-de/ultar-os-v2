#!/usr/bin/env python3
"""Every system app on the Ultar kernel in QEMU, judged from screenshots (tools/kern-test/apps-e2e.sh).

The image carries the static programs of the run, the image's app manifests in /apptest and
examples/appstest (the driver, system/core/ultar-launcher/examples/appstest.rs): ultar-init starts the log
service, the bus, the seat helper, the compositor and the launcher from the shipped service files, the driver
installs every app as a signed package and starts one after the other through the launcher. For each app
this script
  1. takes the empty screen and answers `weiter` on the console (the driver starts the app),
  2. waits until a window shows: the box of what changed against the empty screen covers at least NEED of
     the screen, at least a third of NEED changed (a window may use the screen's ground colour), and inside
     the box drawn content - many colours, edges of text and symbols, not black (`content`),
  3. HOLD seconds later takes the screen again: the window and its content must still be there,
  4. answers `weiter` (the driver checks that the instance still runs with the same process, then stops it).
A window must not show the same picture as another app's. Prints one line per app
(`APP <id>: OK …` or `APP <id>: FEHLER …`) and the verdict `APPS: ALLES OK` or `APPS: FEHLER <ids>`.

   apps-qemu.py <esp.img> <shot-prefix> "<command>"

Screenshots: <shot-prefix>-<id>.png (the window as found), and on a failure -<id>-later.png / -<id>-none.png.
Environment: SMP (2), MEM (3072), WAIT (seconds until the driver is ready, 900), WINDOW_WAIT (seconds for a
window, 300), HOLD (seconds the window must stay, 15), NEED (share of the screen, 0.10), VGA (std)."""
import hashlib
import os
import re
import select
import socket
import struct
import subprocess
import sys
import time
import zlib

img, prefix, command = sys.argv[1], sys.argv[2], sys.argv[3]
mon = f"/tmp/ultar-apps-mon-{os.getpid()}.sock"
ppm = f"/tmp/ultar-apps-{os.getpid()}.ppm"
code = "/usr/share/OVMF/OVMF_CODE_4M.fd"
vars_ = f"/tmp/ultar-apps-vars-{os.getpid()}.fd"
WINDOW_WAIT = float(os.environ.get("WINDOW_WAIT", "300"))
HOLD = float(os.environ.get("HOLD", "15"))
NEED = float(os.environ.get("NEED", "0.10"))
subprocess.run(["cp", "/usr/share/OVMF/OVMF_VARS_4M.fd", vars_], check=True)
args = ["qemu-system-x86_64", "-machine", "q35", "-m", os.environ.get("MEM", "3072"),
        "-smp", os.environ.get("SMP", "2"), "-cpu", "max", "-display", "none", "-no-reboot",
        "-vga", os.environ.get("VGA", "std"),
        "-drive", f"if=pflash,format=raw,readonly=on,file={code}", "-drive", f"if=pflash,format=raw,file={vars_}",
        "-drive", f"file={img},if=none,id=b,format=raw", "-device", "virtio-blk-pci,drive=b",
        "-netdev", "user,id=n", "-device", "virtio-net-pci,netdev=n",
        "-device", "qemu-xhci,id=xh", "-device", "usb-kbd,bus=xh.0", "-device", "usb-tablet,bus=xh.0",
        "-monitor", f"unix:{mon},server,nowait", "-serial", "stdio"]
p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
log = b""
seen = 0  # how far the driver's lines were read (read_until looks only at what came after)
PROMPT = re.compile(rb"ultar-kern[^\n>]*> ")


def read_until(pattern, timeout):
    """The first match of `pattern` after the last one found, waiting up to `timeout` seconds."""
    global log, seen
    end = time.time() + timeout
    while True:
        m = re.compile(pattern).search(log, seen)
        if m:
            seen = m.end()
            return m
        if time.time() >= end:
            return None
        r, _, _ = select.select([p.stdout], [], [], 0.2)
        if r:
            d = os.read(p.stdout.fileno(), 65536)
            if not d:
                return None
            log += d
            sys.stdout.write(d.decode("utf-8", "replace"))
            sys.stdout.flush()


def pump(seconds):
    """Reads what the machine says for `seconds` (the log keeps it for later matches)."""
    global log
    end = time.time() + seconds
    while time.time() < end:
        r, _, _ = select.select([p.stdout], [], [], 0.2)
        if r:
            d = os.read(p.stdout.fileno(), 65536)
            if not d:
                return
            log += d
            sys.stdout.write(d.decode("utf-8", "replace"))
            sys.stdout.flush()


def answer():
    p.stdin.write(b"weiter\r")
    p.stdin.flush()


def monitor(text):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(mon)
    s.settimeout(10)
    s.recv(4096)  # greeting
    s.sendall(text.encode() + b"\n")
    time.sleep(0.5)
    s.close()


class Screen:
    def __init__(self, w, h, px):
        self.w, self.h, self.px = w, h, px


def shot():
    if os.path.exists(ppm):
        os.remove(ppm)
    monitor(f"screendump {ppm}")
    for _ in range(20):
        pump(0.3)
        if os.path.exists(ppm) and os.path.getsize(ppm) > 0:
            break
    data = open(ppm, "rb").read() if os.path.exists(ppm) else b""
    head = data.split(b"\n", 3)
    if len(head) < 4:
        return None
    w, h = map(int, head[1].split())
    px = head[3][:w * h * 3]
    return Screen(w, h, px) if len(px) == w * h * 3 else None


def png(path, s):
    raw = b"".join(b"\x00" + s.px[y * s.w * 3:(y + 1) * s.w * 3] for y in range(s.h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", s.w, s.h, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b""))


def changed(a, b):
    """Share of the screen that differs between a and b, and the box of the differences (x0, y0, x1, y1)."""
    if a is None or b is None or (a.w, a.h) != (b.w, b.h):
        return 0.0, None
    n = 0
    x0, y0, x1, y1 = a.w, a.h, -1, -1
    row = a.w * 3
    for y in range(a.h):
        ra, rb = a.px[y * row:(y + 1) * row], b.px[y * row:(y + 1) * row]
        if ra == rb:
            continue
        for x in range(a.w):
            i = x * 3
            if ra[i:i + 3] != rb[i:i + 3]:
                n += 1
                x0, x1 = min(x0, x), max(x1, x)
        y0, y1 = min(y0, y), y
    box = (x0, y0, x1 + 1, y1 + 1) if x1 >= 0 else None
    return n / (a.w * a.h), box


def content(s, box):
    """What is drawn inside box: distinct colours (5 bits a channel), edges (neighbours whose brightness
    differs by more than 48: text, symbols, lines) and the share of pure black, every second row."""
    x0, y0, x1, y1 = box
    colours = set()
    edges = black = total = 0
    for y in range(y0, y1, 2):
        row = y * s.w * 3
        last = None
        for x in range(x0, x1):
            i = row + x * 3
            r, g, b = s.px[i], s.px[i + 1], s.px[i + 2]
            if x % 2 == 0:
                colours.add((r >> 3, g >> 3, b >> 3))
                total += 1
                black += (r | g | b) == 0
            lum = (r * 3 + g * 6 + b) // 10
            if last is not None and abs(lum - last) > 48:
                edges += 1
            last = lum
    return {"colours": len(colours), "edges": edges, "black": round(black / max(1, total), 2)}


def window(share, box, s):
    """A window: its box covers NEED of the screen and a third of NEED of the screen changed."""
    if not box:
        return False
    x0, y0, x1, y1 = box
    return (x1 - x0) * (y1 - y0) >= NEED * s.w * s.h and share >= NEED / 3


def has_content(f):
    return f["colours"] >= 12 and f["edges"] >= 400 and f["black"] < 0.5


def crop_hash(s, box):
    x0, y0, x1, y1 = box
    h = hashlib.sha256()
    for y in range(y0, y1):
        h.update(s.px[(y * s.w + x0) * 3:(y * s.w + x1) * 3])
    return h.hexdigest()


results = {}
verdict = None
try:
    if read_until(PROMPT, 120) is None:
        verdict = "APPS: FEHLER no shell prompt"
    else:
        p.stdin.write(command.encode() + b"\r")
        p.stdin.flush()
        m = read_until(rb"APPTEST: (BEREIT \d+ apps|FEHLER[^\r\n]*)", float(os.environ.get("WAIT", "900")))
        if m is None or b"FEHLER" in m.group(0):
            verdict = "APPS: FEHLER " + (m.group(0).decode() if m else "driver not ready")
    hashes = {}
    while verdict is None:
        pump(3)  # the last window is gone
        empty = shot()
        answer()
        m = read_until(rb"APPTEST: (START (\S+) pid=(\d+) uid=(\d+)|ENDE|FEHLER[^\r\n]*)", 120)
        if m is None:
            verdict = "APPS: FEHLER the driver did not go on"
            break
        if m.group(1) == b"ENDE":
            break
        if m.group(1).startswith(b"FEHLER"):
            verdict = "APPS: FEHLER " + m.group(0).decode()
            break
        app = m.group(2).decode()
        started = time.time()
        problems = []
        found = None
        f = {}
        share = 0.0
        while time.time() < started + WINDOW_WAIT:
            s = shot()
            share, box = changed(empty, s)
            if window(share, box, s):
                f = content(s, box)
                if has_content(f):
                    found = (s, box)
                    break
            if re.compile(rb"APPTEST: BEENDET " + re.escape(app.encode()) + rb" ").search(log, seen):
                break
            pump(1)
        took = time.time() - started
        if not found:
            if box and s:
                f = content(s, box)
            problems.append(f"no window with content (changed {share:.2f}, box {box}, {f})")
            if s:
                png(f"{prefix}-{app}-none.png", s)
        else:
            s, box = found
            png(f"{prefix}-{app}.png", s)
            digest = crop_hash(s, box)
            same = [a for a, d in hashes.items() if d == digest]
            if same:
                problems.append(f"the same picture as {same}")
            hashes[app] = digest
            print(f"\nscreen {app}: window after {took:.0f} s, changed {share:.2f}, box {box}, {f}", flush=True)
            pump(HOLD)
            later = shot()
            share2, box2 = changed(empty, later)
            f2 = content(later, box2) if box2 else {}
            print(f"screen {app}: {HOLD:.0f} s later changed {share2:.2f}, box {box2}, {f2}", flush=True)
            if not window(share2, box2, later) or not has_content(f2):
                problems.append(f"the window did not stay (changed {share2:.2f}, {f2})")
                if later:
                    png(f"{prefix}-{app}-later.png", later)
        answer()
        m = read_until(rb"APPTEST: (LAEUFT|LAEUFT-NICHT) " + re.escape(app.encode()) + rb"[^\r\n]*[\r\n]", 180)
        if m is None or m.group(1) != b"LAEUFT":
            problems.append("not running until stopped: " + (m.group(0).decode() if m else "no answer"))
        ran = m.group(0).decode().strip().split(" ", 3)[-1] if m and m.group(1) == b"LAEUFT" else ""
        if read_until(rb"APPTEST: GESTOPPT " + re.escape(app.encode()), 180) is None:
            problems.append("not stopped")
        results[app] = problems
        print(f"\nAPP {app}: " + ("FEHLER " + "; ".join(problems) if problems
                                 else f"OK (launcher pid, window after {took:.0f} s with content, still there "
                                      f"{HOLD:.0f} s later, running {ran})"), flush=True)
    if verdict is None:
        # the driver ends init and the services: a machine that restarts by itself then ends QEMU (-no-reboot). In the CI
        # run of 25.12.2026 (kernel before e081fe382) that looked like services that do not stop
        ended = read_until(rb"APPTEST: (ALLES OK|FEHLER[^\r\n]*)", 300)
        bad = [a for a, pr in results.items() if pr]
        if not results:
            verdict = "APPS: FEHLER no app was started"
        elif bad:
            verdict = f"APPS: FEHLER {' '.join(bad)}"
        elif ended is None:
            try:
                code = p.wait(2)
            except subprocess.TimeoutExpired:
                code = None
            verdict = ("APPS: FEHLER every app was fine, then " + (
                "the services did not stop within 300 s" if code is None else f"the machine ended by itself (QEMU {code})"))
        elif ended.group(1) != b"ALLES OK":
            verdict = "APPS: FEHLER " + ended.group(0).decode("utf-8", "replace")
        else:
            verdict = f"APPS: ALLES OK ({len(results)} apps: {' '.join(results)})"
    if b"PANIK" in log or b"kernel panic" in log.lower():
        verdict = "APPS: FEHLER kernel panic"
finally:
    p.kill()
    for f in (mon, vars_, ppm):
        if os.path.exists(f):
            os.remove(f)
print()
print(verdict)
sys.exit(0 if verdict.startswith("APPS: ALLES OK") else 1)
