#!/usr/bin/env python3
"""Ultar-Kern in QEMU starten und Befehle über die serielle Konsole schicken.
   qtest.py <esp.img> "befehl1" "befehl2" ...   (Umgebung: PREARGS=Geräte vor dem NIC (z. B. ein USB-Controller), SMP=4, MEM=1024, CPU=max,+smep,+smap (Vorgabe), MACHINE=q35, DEV=…, NETDEV=tap,id=n,…, NIC=e1000, WAIT=s,
   QTEST_VARS=<Datei> Firmware-Variablen an fester Stelle; sonst eine eigene Kopie je Lauf unter TMPDIR;
   QTEST_KEEP_VARS=1: eine vorhandene QTEST_VARS-Datei weiterverwenden (Variablen über mehrere Läufe, panik-test.sh);
   REBOOT=1: ein Neustart des Gasts startet neu statt QEMU zu beenden (ohne -no-reboot))
   UNTIL=<Text>: nicht auf die Eingabeaufforderung warten, sondern auf diesen Text in der Ausgabe - danach wird QEMU
   hart beendet, während das Programm noch läuft (harter Stopp mitten in der Arbeit, tools/kern-test/ext4-gross.sh).
   "!befehl" geht an den QEMU-Monitor (MONITOR=<unix-socket>, z. B. "!set_link nic0 off"); QARGS braucht dann
   "-monitor unix:<socket>,server,nowait".
   "%<s>" setzt WAIT für die Schritte danach (erst kurz auf eine Kennwortfrage warten, dann lange auf die Arbeit).
   START=<Text>: am Anfang auf diesen Text statt auf die Eingabeaufforderung warten (Kern ohne Konsole, konsole-zu.sh),
   höchstens ANFANG s (60).
   "=text" sendet genau diese Zeichen ohne Enter und wartet nicht (einzelne Tasten; danach "?text" oder "%<s>").
   "?text" sendet nichts und wartet höchstens WAIT s, bis der Text in der Ausgabe steht (Zeile eines Hintergrundprozesses).
   WIRT=1: am Ende eine Zeile, wie lange QEMU Prozessoren des Wirts hatte und wie lange es auf einen wartete (mehrkern.sh)."""
import atexit, codecs, os, re, socket, subprocess, sys, tempfile, time, select

img = sys.argv[1]
cmds = sys.argv[2:]
code = "/usr/share/OVMF/OVMF_CODE_4M.fd"
# own copy per run under TMPDIR: a fixed /tmp name collided between runs and users (CI runner: Permission denied)
vars_ = os.environ.get("QTEST_VARS")
if not vars_:
    fd, vars_ = tempfile.mkstemp(prefix="qtest-vars-", suffix=".fd")
    os.close(fd)
    atexit.register(lambda: os.path.exists(vars_) and os.remove(vars_))
if not (os.environ.get("QTEST_KEEP_VARS") == "1" and os.environ.get("QTEST_VARS") and os.path.getsize(vars_) > 0):
    subprocess.run(["cp", "/usr/share/OVMF/OVMF_VARS_4M.fd", vars_], check=True)
args = ["qemu-system-x86_64", "-machine", os.environ.get("MACHINE", "q35"), "-m", os.environ.get("MEM", "1024"), "-smp", os.environ.get("SMP", "4"),
        "-cpu", os.environ.get("CPU", "max,+smep,+smap"), "-display", "none", *([] if os.environ.get("REBOOT") == "1" else ["-no-reboot"]),
        "-drive", f"if=pflash,format=raw,readonly=on,file={code}", "-drive", f"if=pflash,format=raw,file={vars_}",
        *os.environ.get("PREARGS", "").split(), "-drive", f"file={img},if=none,id=b,format=raw", "-device", os.environ.get("DEV", "virtio-blk-pci") + ",drive=b",
        "-netdev", os.environ.get("NETDEV", "user,id=n"), "-device", os.environ.get("NIC", "virtio-net-pci") + ",netdev=n", "-serial", "stdio"] + os.environ.get("QARGS", "").split()
p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
buf = b""
# The serial output arrives in arbitrary pieces: decode incrementally, so a UTF-8 character split across
# two reads is not turned into replacement characters (the gate greps the log for texts with umlauts).
decoder = codecs.getincrementaldecoder("utf-8")("replace")

# Eingabeaufforderung: "ultar-kern:/pfad> " (optional mit Tastatur-Kennung)
PROMPT = re.compile(rb"ultar-kern[^\n>]*> ")

def read_until(pat, timeout):
    global buf
    end = time.time() + timeout
    while time.time() < end:
        r, _, _ = select.select([p.stdout], [], [], 0.2)
        if r:
            d = os.read(p.stdout.fileno(), 65536)
            if not d:
                break
            buf += d
            sys.stdout.write(decoder.decode(d)); sys.stdout.flush()
            if (re.search(PROMPT, buf) if pat == "PROMPT" else pat.encode() in buf):
                return True
    return False

# (the start may take minutes on a busy computer: a first prompt that came later than this was taken for the end of the first
# command, and that ran unseen – 60 s until 25.12.2026)
ok = read_until(os.environ.get("START", "PROMPT"), float(os.environ.get("ANFANG", "240")))
for c in cmds:
    # the output of the step before: a background line may arrive before that step's prompt ("?text")
    prev, buf = buf, b""
    if re.fullmatch(r"%\d+", c):
        os.environ["WAIT"] = c[1:]
        buf = prev
        continue
    if c.startswith("!"):  # QEMU-Monitor (Kabel ziehen/stecken, Geräte)
        m = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        m.connect(os.environ["MONITOR"]); m.sendall(c[1:].encode() + b"\n"); time.sleep(0.5); m.close()
        print(f"\n[qtest] Monitor: {c[1:]}", flush=True)
        continue
    if c.startswith("?"):  # auf einen Text warten (Ausgabe eines Hintergrundprozesses), höchstens WAIT s
        if c[1:].encode() in prev:  # schon mit dem Schritt davor gekommen
            buf = prev[prev.index(c[1:].encode()) + len(c[1:].encode()):]  # der Rest für ein weiteres "?"
            continue
        if not read_until(c[1:], float(os.environ.get("WAIT", "40"))):
            # (spaced out: a check that looks for the text in the log must not find it here)
            print(f"\n[qtest] nicht erschienen: {' '.join(c[1:])}", flush=True)
        continue
    if c.startswith("="):
        p.stdin.write(c[1:].encode()); p.stdin.flush()
        read_until("\0nie", 1.5)  # was darauf kommt, abholen, ohne darauf zu warten
        continue
    if c.startswith("@"):  # Eingabe ohne auf Bereitschaft zu warten
        time.sleep(1.0)
        p.stdin.write(c[1:].encode().replace(b"\\n", b"\n") + b"\r"); p.stdin.flush()
        read_until("PROMPT", 5)  # Bereitschaft abholen, sonst gilt sie für den nächsten Befehl
        continue
    p.stdin.write(c.encode() + b"\r"); p.stdin.flush()
    read_until(os.environ.get("UNTIL", "PROMPT"), float(os.environ.get("WAIT", "40")))
# how short of processors the host is: what QEMU's threads used of them, and what they waited in the host's queues
if os.environ.get("WIRT") == "1" and p.poll() is None:
    rechnete = wartete = 0
    for t in os.listdir(f"/proc/{p.pid}/task"):
        try:
            with open(f"/proc/{p.pid}/task/{t}/schedstat") as f:
                a = [int(x) for x in f.read().split()]
            rechnete, wartete = rechnete + a[0] / 1e9, wartete + a[1] / 1e9
        except (OSError, ValueError, IndexError):  # a thread that just ended, a host without these numbers
            continue
    print(f"\nWIRT: QEMU rechnete {rechnete:.0f} s und wartete {wartete:.0f} s auf einen Prozessor "
          f"({100 * wartete / max(rechnete + wartete, 1):.0f} %)", flush=True)
# QEMU ended by itself (power off, or reset with -no-reboot): report it for tools/kern-test/ausschalten.sh
rc = p.poll()
if rc is None:
    time.sleep(0.5); rc = p.poll()
print(f"\nQEMU-ENDE: {'selbst ' + str(rc) if rc is not None else 'lief noch'}", flush=True)
p.kill()
# wait until QEMU is gone: it holds a write lock on the image, and the next run of the same image
# (vmware-like.sh, ci.sh) fails with "Failed to get write lock" while it still ends
try:
    p.wait(timeout=30)
except subprocess.TimeoutExpired:
    pass
