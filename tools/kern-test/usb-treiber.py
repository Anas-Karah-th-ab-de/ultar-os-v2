#!/usr/bin/env python3
"""The USB controller's driver as a process (usb-treiber.sh): boots the Ultar kernel in QEMU with an xHCI
controller behind VT-d and interrupt remapping, a USB keyboard and a USB mouse, starts the driver from the
kernel console and plays the user: types and moves through the QEMU monitor whenever `/bin/usbproz` says
"USBPROZ: BEREIT (…)", pulls the keyboard and plugs it in again, kills the driver and starts it again.
Prints the serial log.
   usb-treiber.py <esp.img> <command> ...   ("?text" waits until the log has `text` once more: a line of
                                  a program in the background; "!command" goes to the QEMU monitor;
                                  environment: SMP, MEM, WAIT = seconds for one console command,
                                  IOMMU=0: without VT-d – the kernel keeps the controller,
                                  HUB=1: keyboard and mouse sit behind a USB hub,
                                  NETZ=1: the only network card is a USB adapter (`usb-net`, id unet) at the controller,
                                  TABLETT=1: a USB tablet (`usb-tablet`, id tab) at the controller,
                                  SPEICHER=<image>: a USB stick (`usb-storage`, id stick) with that image)"""
import codecs, json, os, re, socket, subprocess, sys, tempfile, time, select

img = sys.argv[1]
work = tempfile.mkdtemp()
mon_path = os.path.join(work, "monitor")
qmp_path = os.path.join(work, "qmp")
tablett = os.environ.get("TABLETT") == "1"
speicher = os.environ.get("SPEICHER")
vars_ = os.path.join(work, "vars.fd")
subprocess.run(["cp", "/usr/share/OVMF/OVMF_VARS_4M.fd", vars_], check=True)
iommu = os.environ.get("IOMMU", "1") != "0"
# where the keyboard and the mouse are plugged in: at root ports, or at ports 1 and 2 of a hub at root port 2
hub = os.environ.get("HUB") == "1"
kbd = "usb-kbd,bus=xhci.0,id=kbd" + (",port=2.1" if hub else "")
maus = "usb-mouse,bus=xhci.0,id=maus" + (",port=2.2" if hub else "")
# the network card: virtio-net with the kernel's driver, or a USB adapter the driver process finds
netz = os.environ.get("NETZ") == "1"
karte = "usb-net,netdev=n,bus=xhci.0,id=unet" if netz else "virtio-net-pci,netdev=n" + (",disable-legacy=on,iommu_platform=on" if iommu else "")
args = ["qemu-system-x86_64", "-machine", "q35,kernel-irqchip=split" if iommu else "q35", "-m", os.environ.get("MEM", "1024"),
        "-smp", os.environ.get("SMP", "2"), "-cpu", "max,+smep,+smap", "-display", "none", "-no-reboot",
        "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd", "-drive", f"if=pflash,format=raw,file={vars_}",
        *(["-device", "intel-iommu,intremap=on,eim=off,caching-mode=on"] if iommu else []),
        "-drive", f"file={img},if=none,id=b,format=raw", "-device", "virtio-blk-pci,drive=b" + (",disable-legacy=on,iommu_platform=on" if iommu else ""),
        "-netdev", "user,id=n", *([] if netz else ["-device", karte]),
        "-device", "qemu-xhci,id=xhci", *(["-device", "usb-hub,bus=xhci.0,port=2,id=hub"] if hub else []),
        "-device", kbd, "-device", maus, *(["-device", karte] if netz else []),
        *(["-device", "usb-tablet,bus=xhci.0,id=tab"] if tablett else []),
        # (a block node, not -drive: it stays when the stick is pulled, so that it can be plugged in again)
        *(["-blockdev", f"driver=file,filename={speicher},node-name=usf", "-blockdev", "driver=raw,file=usf,node-name=us",
           "-device", "usb-storage,bus=xhci.0,drive=us,id=stick"] if speicher else []), *os.environ.get("QARGS", "").split(), "-qmp", f"unix:{qmp_path},server,nowait",
        "-monitor", f"unix:{mon_path},server,nowait", "-serial", "stdio"]
p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
buf = b""
seen = b""  # the whole log so far
# decode incrementally: a character split across two reads stays whole
decoder = codecs.getincrementaldecoder("utf-8")("replace")
PROMPT = re.compile(rb"ultar-kern[^\n>]*> ")

def monitor(cmd):
    """Send one monitor command; returns what the monitor answered."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(mon_path)
    s.settimeout(5)
    time.sleep(0.3)
    s.recv(65536)
    s.sendall(cmd.encode() + b"\n")
    time.sleep(0.5)
    try:
        out = s.recv(65536).decode("utf-8", "replace")
    except socket.timeout:
        out = ""
    s.close()
    print(f"\n[harness] monitor: {cmd}", flush=True)
    return out

def pointer():
    """Make the USB mouse the active one, move it and click its left button."""
    for line in monitor("info mice").splitlines():
        m = re.search(r"Mouse #(\d+): (.*)", line)
        if m and "QEMU HID Mouse" in m.group(2):
            monitor(f"mouse_set {m.group(1)}")
    for _ in range(3):
        monitor("mouse_move 7 5")
    monitor("mouse_button 1")
    monitor("mouse_button 0")

def qmp(*commands):
    """Send commands over the machine protocol (what the monitor cannot say: absolute positions)."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(qmp_path)
    s.settimeout(5)
    f = s.makefile("rw")
    f.readline()
    for c in ({"execute": "qmp_capabilities"}, *commands):
        f.write(json.dumps(c) + "\n"); f.flush()
        f.readline()
        time.sleep(0.3)
    s.close()
    print("\n[harness] qmp: " + ", ".join(c["execute"] for c in commands), flush=True)

def events(*ev):
    return {"execute": "input-send-event", "arguments": {"events": list(ev)}}

def place():
    """Put the tablet's pointer at 12345/23456 and click its left button."""
    axis = lambda a, v: {"type": "abs", "data": {"axis": a, "value": v}}
    btn = lambda down: {"type": "btn", "data": {"button": "left", "down": down}}
    qmp(events(axis("x", 12345), axis("y", 23456)), events(btn(True)), events(btn(False)))

# what the host does when the program in the guest says it is ready for it
STEPS = {
    b"USBPROZ: BEREIT (taste)": lambda: monitor("sendkey a"),
    b"USBPROZ: BEREIT (zeiger)": pointer,
    b"USBPROZ: BEREIT (ab)": lambda: monitor("device_del kbd"),
    b"USBPROZ: BEREIT (an)": lambda: monitor("device_add " + kbd),
    b"USBPROZ: BEREIT (taste2)": lambda: monitor("sendkey b"),
    b"USBPROZ: BEREIT (tablett)": place,
}

def run(cmd, timeout):
    """Type `cmd` at the kernel console and serve the program's requests until the next prompt."""
    global buf, seen
    buf = b""
    done = set()
    if cmd:
        p.stdin.write(cmd.encode() + b"\r"); p.stdin.flush()
    end = time.time() + timeout
    while time.time() < end:
        r, _, _ = select.select([p.stdout], [], [], 0.2)
        if not r:
            continue
        d = os.read(p.stdout.fileno(), 65536)
        if not d:
            return False
        buf += d
        seen += d
        sys.stdout.write(decoder.decode(d)); sys.stdout.flush()
        for marker, act in STEPS.items():
            if marker in buf and marker not in done:
                done.add(marker)
                act()
        if re.search(PROMPT, buf):
            return True
    return False

mark = 0  # where in the log the last "?text" was found

def until(text, timeout):
    """Read on until the log has `text` behind the place the last call found its text."""
    global seen, mark
    end = time.time() + timeout
    while text.encode() not in seen[mark:] and time.time() < end:
        r, _, _ = select.select([p.stdout], [], [], 0.2)
        if r:
            d = os.read(p.stdout.fileno(), 65536)
            if not d:
                break
            seen += d
            sys.stdout.write(decoder.decode(d)); sys.stdout.flush()
    at = seen.find(text.encode(), mark)
    if at < 0:
        return False
    mark = at + len(text)
    return True

def step(c):
    if c.startswith("?"):
        return until(c[1:], 60)
    if c.startswith("!"):
        monitor(c[1:].replace("$KARTE", karte))
        return True
    return run(c, wait)

wait = float(os.environ.get("WAIT", "150"))
try:
    if run("", 60):
        for c in sys.argv[2:]:
            if not step(c):
                break
finally:
    code = p.poll()
    if code is not None:
        sys.stdout.write(f"\n[harness] QEMU ended by itself with code {code}\n"); sys.stdout.flush()
    p.kill()
    p.wait()
    subprocess.run(["rm", "-rf", work])
