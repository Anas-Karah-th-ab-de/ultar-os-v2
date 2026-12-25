#!/usr/bin/env python3
"""The desktop session on the Ultar kernel in QEMU, judged from screenshots and driven by keys.

The image carries the static programs of the session and examples/desktoptest (the driver):
ultar-init starts logd, bus, the seat helper, authd, the compositor, the lock screen, the system
dialogs and the desktop shell from the shipped service files. When the driver prints
`DESKTOP-TREIBER: BEREIT` this script
  0. takes a screenshot: the session starts locked (`--start-locked-in system`), the lock screen covers
     everything; Space and the test password unlock it,
  1. takes a screenshot: the desktop's bar (token `bar` of the dark theme over the bottom 56 points) with the
     brand mark (accent_text #D4A72C) must be on the screen,
  2. presses Super+L through the virtual USB keyboard (QEMU monitor `sendkey`): the compositor
     locks, the lock screen covers everything (no bar; the mark of the sign-in heading shows),
  3. presses Space (the cover opens the sign-in), types a wrong password and Enter: still locked,
  3b. lets the phone ring twice through the stand-in modem (console line `modem klingeln <number>`): the call band
     of the system dialogs lies over the top of the lock screen; "Decline" ends the first call, "Answer" makes the
     second one active, the band goes each time and the session is still locked,
  3c. ends the lock screen's process twice while the session is locked (console line `sperre toeten`, OFFEN-PLAN
     4.16): in no picture meanwhile is the desktop, keys typed in the gap change nothing, ultar-init starts the lock
     screen again, a wrong password still does not unlock,
  4. types the test password and Enter: authd checks it (Argon2id), the lock screen unlocks, and the
     desktop's bar is back,
and prints one verdict line, `DESKTOP: ALLES OK` or `DESKTOP: FEHLER <step>`.

   desktop-qemu.py <esp.img> <shot-prefix>

Environment: SMP (2), MEM (1536), WAIT (seconds for the driver, 600), COMMAND (driver line),
AFTER (text the driver line prints when the machine may stop; AFTER_WAIT seconds, 600),
MACHINE (q35), DEV (virtio-blk-pci), NIC (virtio-net-pci), VGA (std; none: a computer without a screen - the
screenshots are then the kernel's stand-in behind /dev/fb0, read from the guest's memory).
Screenshots: <shot-prefix>-desktop.ppm, -locked.ppm, -wrong.ppm, -unlocked.ppm."""
import os, re, select, socket, subprocess, sys, time

img, prefix = sys.argv[1], sys.argv[2]
PASSWORD = os.environ.get("PASSWORD", "739104826153")
mon = f"/tmp/ultar-desk-mon-{os.getpid()}.sock"
code = "/usr/share/OVMF/OVMF_CODE_4M.fd"
vars_ = f"/tmp/ultar-desk-vars-{os.getpid()}.fd"
subprocess.run(["cp", "/usr/share/OVMF/OVMF_VARS_4M.fd", vars_], check=True)
# MACHINE, DEV (disk device), NIC, VGA: VMware-like hardware without virtio (tools/kern-test/vmware-like.sh)
args = ["qemu-system-x86_64", "-machine", os.environ.get("MACHINE", "q35"), "-m", os.environ.get("MEM", "1536"),
        "-smp", os.environ.get("SMP", "2"), "-display", "none", "-no-reboot",
        # ACCEL=kvm: hardware virtualisation (slow runners: under TCG the i440FX/SVGA desktop misses its ready deadlines)
        *(["-accel", "kvm", "-cpu", "host"] if os.environ.get("ACCEL") == "kvm" else ["-cpu", "max"]),
        "-vga", os.environ.get("VGA", "std"),
        "-drive", f"if=pflash,format=raw,readonly=on,file={code}", "-drive", f"if=pflash,format=raw,file={vars_}",
        "-drive", f"file={img},if=none,id=b,format=raw", "-device", os.environ.get("DEV", "virtio-blk-pci") + ",drive=b",
        "-netdev", "user,id=n", "-device", os.environ.get("NIC", "virtio-net-pci") + ",netdev=n",
        "-device", "qemu-xhci,id=xh", "-device", "usb-kbd,bus=xh.0", "-device", "usb-tablet,bus=xh.0",
        "-monitor", f"unix:{mon},server,nowait", "-qmp", f"unix:{mon}.qmp,server,nowait", "-serial", "stdio"]
p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
log = b""
PROMPT = re.compile(rb"ultar-kern[^\n>]*> ")
def _dark(*names):
    """Colours of the dark theme from design/tokens.toml (the screen checks follow the design, never a copy)."""
    import tomllib
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
    with open(os.environ.get("ULTAR_TOKENS") or os.path.join(root, "design", "tokens.toml"), "rb") as f:
        theme = tomllib.load(f)["theme"]["dark"]
    return [bytes.fromhex(theme[n].lstrip("#")) for n in names]


BAR, MARK, GROUND = _dark("bar", "accent_text", "ground")
RAISED, ACCENT, DANGER = _dark("raised", "accent", "danger")


def read_until(pattern, timeout):
    global log
    end = time.time() + timeout
    while time.time() < end:
        r, _, _ = select.select([p.stdout], [], [], 0.2)
        if r:
            d = os.read(p.stdout.fileno(), 65536)
            if not d:
                return None
            log += d
            sys.stdout.write(d.decode("utf-8", "replace"))
            sys.stdout.flush()
            m = re.search(pattern, log)
            if m:
                return m
    return None


def monitor(command):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(mon)
    s.settimeout(10)
    s.recv(4096)  # greeting
    s.sendall(command.encode() + b"\n")
    time.sleep(0.5)
    s.close()


# VGA=none: where the stand-in picture lies in the guest's memory (address, width, height, bytes per line)
stand_in = None


def shot_stand_in(name):
    base, width, height, line = stand_in
    raw = f"{prefix}-{name}.raw"
    monitor(f"pmemsave {base:#x} {line * height} \"{raw}\"")
    time.sleep(2)
    data = open(raw, "rb").read() if os.path.exists(raw) else b""
    if len(data) < line * height:
        return None
    os.remove(raw)
    rgb = bytearray(width * height * 3)
    pixels = b"".join(data[y * line:y * line + width * 4] for y in range(height))
    rgb[0::3], rgb[1::3], rgb[2::3] = pixels[2::4], pixels[1::4], pixels[0::4]
    with open(f"{prefix}-{name}.ppm", "wb") as f:
        f.write(b"P6\n%d %d\n255\n" % (width, height) + rgb)
    return width, height, bytes(rgb)


def shot(name):
    if stand_in:
        return shot_stand_in(name)
    path = f"{prefix}-{name}.ppm"
    monitor(f"screendump {path}")
    time.sleep(2)
    data = open(path, "rb").read() if os.path.exists(path) else b""
    head = data.split(b"\n", 3)
    if len(head) < 4:
        return None
    width, height = map(int, head[1].split())
    return width, height, head[3]


def facts(screen):
    """Share of bar-coloured pixels in the bottom 56 rows, mark pixels in them and on the screen."""
    width, height, px = screen
    row = width * 3
    bottom = px[(height - 56) * row:height * row]
    def count(data, c, tol=0):
        n = 0
        for i in range(0, len(data) - 2, 3):
            if all(abs(data[i + k] - c[k]) <= tol for k in range(3)):
                n += 1
        return n
    bar = count(bottom, BAR) / max(1, width * 56)
    # the mark is drawn with edge smoothing: near the token colour counts
    return {"bar": round(bar, 2), "mark_bar": count(bottom, MARK, 40), "mark": count(px, MARK, 40),
            "ground": round(count(px, GROUND) / max(1, width * height), 2)}


def desktop(f):
    return f["bar"] >= 0.5 and f["mark_bar"] >= 20


def locked(f):
    # the cover: no bar (its two quiet buttons at the bottom use a similar fill), the ground everywhere
    return f["bar"] < 0.3 and f["mark"] >= 20 and f["ground"] >= 0.8


def wait_screen(name, test, seconds):
    end = time.time() + seconds
    f = None
    while time.time() < end:
        s = shot(name)
        if s:
            f = facts(s)
            if test(f):
                return True, f
        time.sleep(3)
    return False, f


def spots(screen, colour, tol=0):
    """Places (every second pixel) of `colour` in the band's part of the screen: 30 % from the top."""
    width, height, px = screen
    return [(x, y) for y in range(0, height * 3 // 10, 2) for x in range(0, width, 2)
            if all(abs(px[(y * width + x) * 3 + k] - colour[k]) <= tol for k in range(3))]


def click(x, y, size):
    """A click through the emulated tablet (QMP: absolute places)."""
    import json
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(mon + ".qmp")
    f = s.makefile("rw")
    f.readline()

    def say(**order):
        f.write(json.dumps(order) + "\n")
        f.flush()
        while not any(k in f.readline() for k in ('"return"', '"error"')):
            pass

    say(execute="qmp_capabilities")
    place = [{"type": "abs", "data": {"axis": a, "value": v * 0x7fff // n}} for a, v, n in (("x", x, size[0]), ("y", y, size[1]))]
    for events in (place, place, [{"type": "btn", "data": {"down": True, "button": "left"}}],
                   [{"type": "btn", "data": {"down": False, "button": "left"}}]):
        say(execute="input-send-event", arguments={"events": events})
        time.sleep(0.2)
    s.close()


def ring(name, number, colour, answer):
    """A call comes in while the session is locked; the button of `colour` in the band is clicked. Returns what is
    wrong (None: the band came, the modem said `answer`, the band went and the session is still locked)."""
    begin = len(log)

    def said(pattern, seconds):
        until = time.time() + seconds
        while not re.search(pattern, log[begin:]):
            if time.time() > until:
                return False
            read_until(rb"(?!)", 0.3)
        return True

    p.stdin.write(f"modem klingeln {number}\r".encode())
    p.stdin.flush()
    if not said(rb"MODEM: 1 Incoming", 30):
        return "the stand-in modem does not ring"
    end, s, button = time.time() + 60, None, []
    while time.time() < end:
        s = shot(name)
        # the band: its ground over the top of the lock screen, with the button in its colour
        if s and len(spots(s, RAISED)) > s[0] * s[1] * 3 // 10 // 4 // 2:
            button = spots(s, colour, 6)
            if len(button) > 16:  # "Decline" is not filled: only its text has the colour
                break
    if len(button) <= 16:
        return "no call band over the lock screen"
    xs, ys = sorted(x for x, _ in button), sorted(y for _, y in button)
    print(f"screen {name}: band, button at {xs[len(xs) // 2]},{ys[len(ys) // 2]}")
    click((xs[0] + xs[-1]) // 2, (ys[0] + ys[-1]) // 2, s)
    if not said(answer, 30):
        return f"the button does not reach the modem ({answer.decode()})"
    ok, f = wait_screen(name + "-danach", locked, 60)
    return None if ok else f"not the lock screen after the call {f}"


def pictures(name, count, pause):
    """`count` screenshots shortly after one another (read only afterwards), with a key between them."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(mon)
    s.settimeout(10)
    s.recv(4096)
    for i in range(count):
        s.sendall(f"screendump {prefix}-{name}-{i}.ppm\n".encode())
        time.sleep(pause)
        s.sendall(b"sendkey 5\n")
    time.sleep(1)
    s.close()
    found = []
    for i in range(count):
        path = f"{prefix}-{name}-{i}.ppm"
        data = open(path, "rb").read() if os.path.exists(path) else b""
        head = data.split(b"\n", 3)
        if len(head) == 4:
            width, height = map(int, head[1].split())
            if len(head[3]) == width * height * 3:
                found.append(facts((width, height, head[3])))
        if os.path.exists(path):
            os.remove(path)
    return found


def crash(number):
    """The lock screen's process is killed while the session is locked. Returns what is wrong (None: nothing)."""
    begin = len(log)
    p.stdin.write(b"sperre toeten\r")
    p.stdin.flush()
    end = time.time() + 20
    while b"SPERRE: beendet" not in log[begin:]:
        read_until(rb"(?!)", 0.05)
        if time.time() > end or b"SPERRE: FEHLER" in log[begin:]:
            return "the lock screen's process was not ended"
    seen = pictures(f"absturz{number}", 12, 0.1)
    if len(seen) < 6:
        return f"only {len(seen)} pictures while the lock screen was away"
    open_ = [f for f in seen if f["bar"] >= 0.3]
    if open_:
        return f"the desktop showed after the lock screen's end {open_[0]}"
    end = time.time() + 60
    while not re.search(rb"SPERRE: wieder da [^\r\n]*[\r\n]", log[begin:]):
        read_until(rb"(?!)", 0.2)
        if time.time() > end:
            return "the lock screen did not come back"
    ok, f = wait_screen(f"wieder{number}", locked, 60)
    print(f"screen 3c.{number} (lock screen ended and back; {len(seen)} pictures between, none of the desktop): {f}")
    if not ok:
        return f"not the lock screen after its restart {f}"
    # the sign-in of the new process: a wrong password does not unlock
    # (the keys typed in the gap may have opened it or not: Escape goes back to the cover first)
    keys(["esc"])
    time.sleep(1)
    keys(["spc"])
    time.sleep(3)
    keys(["ctrl-a", "backspace"] + list("2468") + ["ret"])
    time.sleep(8)
    s = shot(f"falsch{number}")
    f = facts(s) if s else None
    return None if f and locked(f) else f"a wrong password unlocked after the restart {f}"


ACK = re.compile(rb"EINGABE: (\d+)")


def acked():
    """The compositor's count of key events taken (desktoptest relays `--input-ack`)."""
    read_until(rb"(?!)", 0.05)
    found = ACK.findall(log)
    return int(found[-1]) if found else 0


def keys(names):
    """Each key is sent once and the next waits until the compositor took it: press and release
    of every key of the combination (`meta_l-l`: 4 events). A key lost on its way (QEMU, USB,
    the kernel under load) never reaches the count: only then it is sent again."""
    for k in names:
        want = acked() + 2 * len(k.split("-"))
        for attempt in range(3):
            monitor(f"sendkey {k}")
            end = time.time() + 5
            while time.time() < end and acked() < want:
                pass
            if acked() >= want:
                break
            print(f"key {k}: no input ack after {attempt + 1} send(s)")


verdict = "DESKTOP: FEHLER no shell prompt"
try:
    ready = read_until(PROMPT, 120) is not None
    if ready and os.environ.get("VGA") == "none":
        p.stdin.write(b"/bin/ersatzbild adresse\r")
        p.stdin.flush()
        m = read_until(rb"ERSATZBILD-ADRESSE 0x([0-9a-f]+) (\d+) (\d+) (\d+)\r?\n", 30)
        log = log[m.end():] if m else log  # only a prompt behind the answer counts, perhaps read together with it
        ready = m is not None and (re.search(PROMPT, log) or read_until(PROMPT, 30)) is not None
        stand_in = m and (int(m[1], 16), int(m[2]), int(m[3]), int(m[4]))
        print(f"\nno screen: stand-in {stand_in}")
    if ready:
        log = b""
        command = os.environ.get("COMMAND", "/bin/desktoptest --bin /bin --work /tmp/dt --group-root /sys/fs/cgroup --hold 900")
        p.stdin.write(command.encode() + b"\r")
        p.stdin.flush()
        m = read_until(rb"DESKTOP-TREIBER: (BEREIT|FEHLER[^\r\n]*)", float(os.environ.get("WAIT", "600")))
        if m is None or b"FEHLER" in m.group(0):
            verdict = "DESKTOP: FEHLER " + (m.group(0).decode() if m else "driver not ready")
        else:
            # the session starts locked: the lock screen covers everything, no bar
            ok, f = wait_screen("start", locked, 120)
            print(f"\nscreen 0 (locked at start): {f}")
            if not ok:
                verdict = f"DESKTOP: FEHLER the session did not start locked {f}"
            else:
                cover = f
                keys(["spc"])
                wait_screen("start-signin", lambda g: g != cover, 30)
                keys(list(PASSWORD) + ["ret"])
                ok, f = wait_screen("desktop", desktop, 180)
                print(f"screen 1 (desktop after the first unlock): {f}")
            if not ok and verdict == "DESKTOP: FEHLER no shell prompt":
                verdict = f"DESKTOP: FEHLER no desktop bar after the first unlock {f}"
            if ok:
                keys(["meta_l-l"])
                ok, f = wait_screen("locked", locked, 60)
                print(f"screen 2 (locked): {f}")
                if not ok:
                    verdict = f"DESKTOP: FEHLER not locked by Super+L {f}"
                else:
                    # Space opens the sign-in (the compositor acknowledges the key; the
                    # screenshot shows that the lock screen took it)
                    cover = f
                    keys(["spc"])
                    ok, f = wait_screen("signin", lambda g: g != cover, 30)
                    print(f"screen 2b (sign-in): {f}")
                    # a wrong password first: the session stays locked
                    keys(list("13579") + ["ret"])
                    time.sleep(20)
                    s = shot("wrong")
                    f = facts(s) if s else None
                    print(f"screen 3 (wrong password): {f}")
                    wrong = None
                    if not f or not locked(f):
                        wrong = f"a wrong password unlocked {f}"
                    # VGA=none: the stand-in picture shows the screen, but no pointer is needed twice
                    elif not stand_in:
                        wrong = (ring("anruf-ablehnen", "0933111222", DANGER, rb"MODEM: frei")
                                 or ring("anruf-annehmen", "0933111333", ACCENT, rb"MODEM: 1 Active"))
                    if not wrong and not stand_in:
                        wrong = crash(1) or crash(2)
                    if wrong:
                        verdict = f"DESKTOP: FEHLER {wrong}"
                    else:
                        time.sleep(12)  # the wait after the failures (1 s, doubling)
                        keys(["ctrl-a", "backspace"] + list(PASSWORD) + ["ret"])
                        ok, f = wait_screen("unlocked", desktop, 180)
                        print(f"screen 4 (unlocked): {f}")
                        verdict = "DESKTOP: ALLES OK" if ok else f"DESKTOP: FEHLER not unlocked {f}"
        # AFTER=<text>: keep the machine up until the driver line printed it (tools/kern-test/leerlauf-mess.sh)
        if os.environ.get("AFTER"):
            print(f"\n{verdict} (waiting for {os.environ['AFTER']})", flush=True)
            read_until(re.escape(os.environ["AFTER"].encode()), float(os.environ.get("AFTER_WAIT", "600")))
        times = re.findall(rb"BILD: (\d+) (\d+) (\d+)", log)
        if times:
            n, total, most = map(int, times[-1])
            print(f"input to picture: {n} key presses, mean {total / max(n, 1) / 1000:.1f} ms, longest {most / 1000:.1f} ms")
        if b"PANIK" in log or b"kernel panic" in log.lower():
            verdict = "DESKTOP: FEHLER kernel panic"
finally:
    p.kill()
    for f in (mon, mon + ".qmp", vars_):
        if os.path.exists(f):
            os.remove(f)
print()
print(verdict)
sys.exit(0 if verdict == "DESKTOP: ALLES OK" else 1)
