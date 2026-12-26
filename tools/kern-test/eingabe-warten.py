#!/usr/bin/env python3
"""A program waiting for the keyboard sleeps until a key comes, and gets it at once (OFFEN-PLAN 3.10).

eingabe-warten.py <esp.img>: starts `weckziel eingabe` on the Ultar kernel in QEMU (one thread blocks in
read, one in poll on /dev/input/event1, the PS/2 keyboard), types on the emulated PS/2 keyboard through the QEMU monitor and
takes the time from the key to the line of each thread. Checked: hardly a wake-up while nobody types (before
24.12.2026 each waiter looked every 8 ms), every key reaches both, the median within one timer tick (10 ms)
plus what the serial line takes. Environment: SMP (2), MEM (1024), QARGS, EINGABE_LOG (the serial log), LAST=1: every core computes
meanwhile; STEHT="command": the first core stands still meanwhile, behind this program that stores a large file (`grossdatei warten`,
panik-test.sh, `sperre`, nebenher.sh; `aufrufen`: only a thread stands still); then a byte also goes to the program over the network
and back, and the machine has to run on. PAUSE=ms: the longest time in which nobody read keys and the network, as the program says, is
at most this. TASTATUR=node: listen to this keyboard instead. NEBENBEI="command": goes to the QEMU monitor once the file is being
stored. DANACH="command": this program afterwards (`grossdatei rechnen`).
What the host held the machine up for is no fault of the kernel and does not count (wirt.py).
Verdict: "EINGABE-WARTEN: ALLES OK"."""
import os, random, re, select, shutil, socket, statistics, subprocess, sys, tempfile, time
import wirt

STANDS = os.environ.get("STEHT")
KEYS = 20 if STANDS else 60
RUHE_MAX = 40       # wake-ups a second in all, this program's own naps and the services of the test start included
MEDIAN_MAX = 25.0   # ms
WORST_MAX = 250.0   # ms; far below the second after which every wait is looked at again
WAY = 5             # threads of the machine a key goes through: QEMU, the core that reads it, that of the program, and back
# A question for a file waits for two pieces of the one that is stored: 2 x 87 ms on a drive with 750 kB/s, 700 ms with pieces of
# 256 KiB, 2.8 s with 1 MiB. A program that its host does not run at the right moment waits for the next ones as well
QUESTION_MAX = 400  # ms on average
LONGEST_MAX = int(os.environ.get("LAENGSTE", 1000))  # ms for the longest
SPEED_MIN = 50      # % of its speed that a thread that only computes keeps beside one that stores a file

work = tempfile.mkdtemp(prefix="eingabe-")
sock = f"{work}/mon"
shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", f"{work}/vars.fd")
smp = os.environ.get("SMP", "2")
p = subprocess.Popen(
    ["qemu-system-x86_64", "-machine", "q35", "-m", os.environ.get("MEM", "1024"), "-smp", smp, "-cpu", os.environ.get("CPU", "max"),
     "-display", "none", "-no-reboot", "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
     "-drive", f"if=pflash,format=raw,file={work}/vars.fd", "-drive", f"file={sys.argv[1]},if=none,id=b,format=raw,snapshot=on",
     "-device", "virtio-blk-pci,drive=b", "-serial", "stdio", "-monitor", f"unix:{sock},server,nowait"]
    + os.environ.get("QARGS", "").split(), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
computer = wirt.Host(p.pid)
buf = b""
log = open(os.environ.get("EINGABE_LOG", f"{work}/log"), "wb")


def until(want, seconds):
    """Waits for the regular expression `want`; the match (its text is taken out of the buffer) or None."""
    global buf
    end = time.monotonic() + seconds
    while True:
        m = re.search(want, buf)
        if m:
            buf = buf[m.end():]
            return m
        left = end - time.monotonic()
        if left <= 0 or p.poll() is not None:
            return None
        if select.select([p.stdout], [], [], min(left, 0.5))[0]:
            new = os.read(p.stdout.fileno(), 65536)
            buf += new
            log.write(new)
            log.flush()


def say(line):
    p.stdin.write(line.encode() + b"\n")
    p.stdin.flush()


fails = []


def check(ok, what):
    print(("ok    " if ok else "FAIL  ") + what)
    if not ok:
        fails.append(what)


def late(t0):
    return (time.monotonic() - t0) * 1000


try:
    if not until(rb"ultar-kern[^\n>]*> ", 90):
        sys.exit("FAIL  EINGABE-WARTEN (no prompt)")
    if STANDS or os.environ.get("LAST") == "1":  # (the kernel's own console starts nothing beside something else)
        say("/bin/busybox sh")
        if not until(rb"ultar\$ ", 30):
            sys.exit("FAIL  EINGABE-WARTEN (no shell)")
    if os.environ.get("LAST") == "1":
        for _ in range(int(smp)):
            say("while :; do :; done &")
            until(rb"ultar\$ ", 10)
    host = socket.create_server(("127.0.0.1", 0))
    host.settimeout(30)
    node = os.environ.get("TASTATUR", "/dev/input/event1")
    say(f"/bin/weckziel eingabe 90 {host.getsockname()[1]} {node} &" if STANDS else "/bin/weckziel eingabe 60")
    m = until(rb"WECKZIEL-EINGABE: (\w+), in Ruhe (\d+) Weckungen/s", 40)
    check(m is not None and m[1] == b"bereit", "both threads wait for the keyboard")
    quiet = int(m[2]) if m else -1
    if STANDS:
        try:
            guest = host.accept()[0]
        except OSError:
            sys.exit("FAIL  EINGABE-WARTEN (the program does not reach the host)")
        guest.settimeout(3)
        say(STANDS)
        check(until(rb"GROSSDATEI: SPEICHERT", 120), "the file is being stored")
        storing = computer.times()
        computer.watch()
        time.sleep(1)
    elif os.environ.get("LAST") != "1":
        check(0 <= quiet <= RUHE_MAX, f"{quiet} wake-ups a second while nobody types (at most {RUHE_MAX})")
    mon = socket.socket(socket.AF_UNIX)
    mon.connect(sock)
    mon.sendall(os.environ.get("NEBENBEI", "").encode() + b"\n")
    rnd = random.Random(1)
    times = {"READ": [], "POLL": []} | ({"NETZ": []} if STANDS else {})
    lost, typed = 0, computer.times()
    if not STANDS:
        computer.watch()
    for _ in range(KEYS):
        time.sleep(0.15 + rnd.random() * 0.1)
        buf = b""
        t0 = time.monotonic()
        mon.sendall(b"sendkey a 20\n")
        left = {b"READ", b"POLL"}
        while left:
            m = until(rb"(READ|POLL)-TASTE 30", 3)
            if not m:
                lost += len(left)
                if lost <= 2:  # what came instead
                    print("      guest:", buf[-600:])
                break
            times[m[1].decode()].append(late(t0))
            left.discard(m[1])
        if STANDS:
            time.sleep(rnd.random() * 0.02)
            t0 = time.monotonic()
            guest.sendall(b"x")
            try:
                assert guest.recv(1) == b"x"
            except (OSError, AssertionError):
                lost += 1
            times["NETZ"].append(late(t0))
    mid_max, worst_max = MEDIAN_MAX + WAY * computer.wait(typed), WORST_MAX + WAY * computer.longest
    if STANDS:
        check(b"GEWARTET" not in open(log.name, "rb").read(), "all of it while the file was being stored")
    check(lost == 0, f"{KEYS} keys reached both threads ({lost} lost)")
    for who, ms in times.items():
        if ms:
            mid, worst = statistics.median(ms), max(ms)
            what = "a byte to the program and back" if who == "NETZ" else "key to program"
            check(mid <= mid_max and worst <= worst_max,
                  f"{who}: {what} {mid:.1f} ms (median, allowed: {mid_max:.0f}), {worst:.1f} ms (longest, allowed: {worst_max:.0f})")
    if STANDS and "PAUSE" in os.environ:
        m = until(rb"GROSSDATEI: PAUSE (\d+\.\d) ms", 120)
        most = float(os.environ["PAUSE"]) + computer.longest
        check(m and float(m[1]) <= most, f"keys and the network were left alone for {m[1].decode() if m else '?'} ms at most (allowed: {most:.0f})")
    if STANDS:
        m = until(rb"GROSSDATEI: (?:GEWARTET (\d+ s)(?:, \d+ Fragen, im Mittel (\d+) ms, hoechstens (\d+) ms)?|FEHLER)[^\r\n]*[\r\n]", 120)
        check(m and m[1] and p.poll() is None, f"it was stored, and the machine runs on ({m[1 if m[1] else 0].decode().strip() if m else 'no end'})")
        if m and m[2]:
            mid, worst = computer.allows(QUESTION_MAX, storing), computer.allows(LONGEST_MAX, storing)
            check(int(m[2]) <= mid and int(m[3]) <= worst, f"a question for a file waits {int(m[2])} ms on average (allowed: {mid:.0f}), "
                  f"{int(m[3])} ms at most (allowed: {worst:.0f})")
    if "DANACH" in os.environ:
        before = computer.times()
        say(os.environ["DANACH"])
        m = until(rb"GROSSDATEI: (?:GERECHNET (\d+) %|FEHLER)", 120)
        least = SPEED_MIN * (1 - computer.share(before))
        check(m and m[1] and int(m[1]) >= least, "a thread that only computes goes on beside one that stores a file, "
              f"at {(m and m[1] or b'?').decode()} % of its speed (at least {least:.0f} here)")
finally:
    computer.over = True
    p.kill()
    p.wait()
    shutil.rmtree(work, ignore_errors=True)
print("EINGABE-WARTEN: " + ("ALLES OK" if not fails else f"{len(fails)} FEHLER"))
sys.exit(bool(fails))
