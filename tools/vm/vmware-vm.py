#!/usr/bin/env python3
"""QEMU on VMware-like hardware (q35, OVMF, AHCI/NVMe, e1000e, xHCI, no virtio) for tools/vm/make-vmware.sh.

   vmware-vm.py part DISK.raw NAME
       prints first sector and sector count of the GPT partition NAME (exit 1 when the disk has none).
   vmware-vm.py check DISK raw|vmdk nvme|ahci PREFIX
       starts the disk (on a copy-on-write layer: the file is not changed), waits until the service manager
       reports every service of the image as started and every system app as installed, takes a screenshot
       through the QEMU monitor (PREFIX.ppm, PREFIX.png when Pillow is there; serial log PREFIX.log) and prints
       one verdict line: "VMWARE-CHECK: OK …" when the slot, the services, the apps and the locked session
       (lock screen, no desktop bar) are there. Input is driven by tools/vm/vmware-input.py.
   vmware-vm.py installer MEDIUM.img PREFIX
       starts the installation image (AHCI, on a copy-on-write layer) with an empty NVMe disk, waits until the
       graphical installer reports its first step (--report line) and takes a screenshot (PREFIX.ppm/.png);
       "INSTALLER-CHECK: OK …" when the step line came, no service of the installer session ended and the
       screen is not empty.
   vmware-vm.py zip FOLDER OUT.zip
       packs the folder (with its name as the top entry) without needing the zip program.
   vmware-vm.py selftest
       checks the fixed content id of a .vmdk on descriptors as qemu-img leaves them (needs no QEMU):
       "VMDK-CID: OK …" or "VMDK-CID: FAIL …".
   Environment: OHNE_VERBUND=1 (an image without the device mesh: `check` fails when a mesh service is started),
   SMP (4, as the .vmx), MEM (1024), WAIT (seconds per step, 600), VGA (std | vmware: the VMware
   SVGA II adapter, for which the kernel has no driver and keeps the firmware's frame buffer),
   ACCEL (tcg | kvm; kvm uses the processor of the build computer)."""
import os, re, select, shutil, socket, subprocess, sys, tempfile, time, zipfile

CODE = "/usr/share/OVMF/OVMF_CODE_4M.fd"
VARS = "/usr/share/OVMF/OVMF_VARS_4M.fd"
WAIT = float(os.environ.get("WAIT", "600"))
# the session services of the edition (EDITION=phone: the phone's own shell); the system's dialogs
# (sysdialog, mobile-dialog) start with the first question, not with the system
SESSION = ["mobile-lock", "mobile"] if os.environ.get("EDITION") == "phone" else ["lock", "desktop"]
SERVICES = ["logd", "bus", "settingsd", "devd", "seat", "authd", "compositor", *SESSION,
            "launcher", "sessiond", "powerd", "notifyd", "audiod", "mediad", "netd", "btd",
            "volumed", "displayd", "accountd", "mesh", "agentd", "llmbus", "llmcloud"]
# an image built with OHNE_VERBUND=1 (tools/vm/ohne-verbund.sh): the service must not be there at all
FORBIDDEN = ["mesh"] if os.environ.get("OHNE_VERBUND") == "1" else []
SERVICES = [s for s in SERVICES if s not in FORBIDDEN]
# one-shot services: the system apps are installed with the launcher (each must end with code 0)
APPS = ["settings", "files", "store", "phone", "browser"]
# the session on the screen: it starts locked, so the lock screen (ground colour over the whole screen) with
# the brand mark (accent_text) and no desktop bar (token bar, dark theme)
def _dark(*names):
    """Colours of the dark theme from design/tokens.toml (the screen checks follow the design, never a copy)."""
    import tomllib
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
    with open(os.environ.get("ULTAR_TOKENS") or os.path.join(root, "design", "tokens.toml"), "rb") as f:
        theme = tomllib.load(f)["theme"]["dark"]
    return [bytes.fromhex(theme[n].lstrip("#")) for n in names]


WINDOWS = dict(zip(("bar", "mark", "ground"), _dark("bar", "accent_text", "ground")))


class Vm:
    """One QEMU run; the serial console is its standard input and output."""

    def __init__(self, disks, log):
        self.dir = tempfile.mkdtemp(prefix="ultar-vmware-")
        self.monitor_path = os.path.join(self.dir, "monitor")
        shutil.copy(VARS, os.path.join(self.dir, "vars.fd"))
        kvm = os.environ.get("ACCEL", "tcg") == "kvm"
        args = ["qemu-system-x86_64", "-machine", "q35", "-accel", "kvm" if kvm else "tcg", "-cpu", "host" if kvm else "max",
                "-m", os.environ.get("MEM", "1024"), "-smp", os.environ.get("SMP", "4"),
                "-display", "none", "-no-reboot", "-vga", os.environ.get("VGA", "std"),
                "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}",
                "-drive", f"if=pflash,format=raw,file={self.dir}/vars.fd",
                "-netdev", "user,id=n", "-device", "e1000e,netdev=n",
                "-device", "qemu-xhci,id=xh", "-device", "usb-kbd,bus=xh.0", "-device", "usb-tablet,bus=xh.0",
                "-monitor", f"unix:{self.monitor_path},server,nowait", "-serial", "stdio"]
        for i, (path, fmt, controller, snapshot) in enumerate(disks):
            args += ["-drive", f"file={path},if=none,id=d{i},format={fmt}" + (",snapshot=on" if snapshot else "")]
            args += ["-device", f"nvme,serial=ultar{i},drive=d{i}" if controller == "nvme" else f"ide-hd,bus=ide.{i},drive=d{i}"]
        env = dict(os.environ, TMPDIR=self.dir)  # the copy-on-write layer lives and dies with this run
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env)
        self.buf = b""
        self.log = open(log, "wb")

    def read_until(self, pattern, timeout):
        """True when the compiled pattern is in the output, False on timeout, None when QEMU ended."""
        end = time.time() + timeout
        while time.time() < end:
            ready, _, _ = select.select([self.p.stdout], [], [], 0.2)
            if ready:
                data = os.read(self.p.stdout.fileno(), 65536)
                if not data:
                    return None
                self.buf += data
                self.log.write(data)
                self.log.flush()
            if pattern is not None and pattern.search(self.buf):
                return True
            if not ready and self.p.poll() is not None:
                return None
        return False

    def key(self, key, pause):
        self.p.stdin.write(key.encode())
        self.p.stdin.flush()
        self.read_until(None, pause)

    def monitor(self, command):
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(self.monitor_path)
        s.settimeout(10)
        s.recv(4096)  # greeting
        s.sendall(command.encode() + b"\n")
        time.sleep(2.0)
        s.close()

    def end(self):
        if self.p.poll() is None:
            self.p.kill()
        self.p.wait()
        self.log.close()
        shutil.rmtree(self.dir, ignore_errors=True)


def part(disk, name):
    """Prints "<first sector> <sectors>" of the GPT partition `name` of a raw disk file (512-byte sectors)."""
    with open(disk, "rb") as f:
        f.seek(512)
        head = f.read(92)
        if head[:8] != b"EFI PART":
            return 1
        first, count, size = int.from_bytes(head[72:80], "little"), int.from_bytes(head[80:84], "little"), int.from_bytes(head[84:88], "little")
        f.seek(first * 512)
        table = f.read(min(count, 128) * size)
    for i in range(0, len(table), size):
        entry = table[i:i + size]
        if any(entry[:16]) and entry[56:128].decode("utf-16-le").rstrip("\0") == name:
            start, last = int.from_bytes(entry[32:40], "little"), int.from_bytes(entry[40:48], "little")
            print(start, last - start + 1)
            return 0
    return 1


def windows_on(path):
    """How many pixels of each window colour a binary PPM (P6) screenshot holds."""
    data = open(path, "rb").read()
    head = data.split(b"\n", 3)
    width, height = map(int, head[1].split())
    pixels = head[3]
    counts = {name: 0 for name in WINDOWS}
    for name, colour in WINDOWS.items():
        at = pixels.find(colour)
        while at != -1:
            if at % 3 == 0:
                counts[name] += 1
            at = pixels.find(colour, at + 1)
    return width, height, counts


# The exit line of a one-time step that ended well: code 0 (no launch failure, no signal), then the
# mark ultar-init writes for every oneshot unit (supervisor_exit.rs). The app installations are
# matched by their name as well, for images whose init does not write the mark yet.
ONE_TIME_DONE = re.compile(rb"\] exit (?:[\w.-]+ pid=\d+ code=0 ran_ms=\d+ one-time step done(?:$|:)|app-[a-z]+ pid=\d+ code=0 )")
# a service nobody needs ends by itself and is woken again (`idle_stop`, `wake`; docs/archiv/architecture/dienste-bei-bedarf.md):
# ultar-init marks the end it expects
AT_REST = re.compile(rb"\] exit [\w.-]+ pid=\d+ code=0 ran_ms=\d+ at rest$")
# driver processes for a card QEMU does not have (rootfs/etc/ultar/services/netztreiber-e610*.toml)
# and for one the kernel keeps where it cannot isolate it (netztreiber-e1000.toml) or where no
# switch names it (usbtreiber.toml, tontreiber.toml, anzeigetreiber.toml)
NO_DEVICE = ("netztreiber-e610", "netztreiber-e610-b", "netztreiber-e1000", "usbtreiber", "netztreiber-rtl8139", "tontreiber",
             "netztreiber-vmxnet3", "netztreiber-igb", "anzeigetreiber", "netztreiber-rtl8168",
             "netztreiber-ixgbe", "usb4treiber", "usbtreiber-b", "wlantreiber",
             "npu-treiber")
NO_DEVICE_DONE = re.compile(rb"\] exit (?:" + "|".join(NO_DEVICE).encode() + rb") pid=\d+ code=0 ")


def lock_screen(width, height, counts):
    """The lock screen covers everything: ground nearly everywhere, the mark, no desktop bar."""
    return counts.get("ground", 0) >= 0.6 * width * height and counts.get("mark", 0) >= 10 \
        and counts.get("bar", 0) < 0.3 * width * 56


def check(disk, fmt, controller, prefix):
    vm = Vm([(disk, fmt, controller, True)], prefix + ".log")
    problems = []
    try:
        # the service manager's journal on the console: "ready NAME" for a service that reports readiness,
        # "start NAME" for the others, "settled" when nothing is left to start
        def line(service, word=b"start"):
            return re.compile(rb"\[ultar-init[^\]]*\] " + word + b" " + re.escape(service.encode()) + rb"( |$)", re.M)
        settled = re.compile(rb"\[ultar-init[^\]]*\] settled")
        if vm.read_until(settled, WAIT) is None:
            problems.append("QEMU ended")
        missing = [s for s in SERVICES if not line(s).search(vm.buf)]
        if missing:
            problems.append("services not running: " + " ".join(missing))
        there = [s for s in FORBIDDEN if line(s).search(vm.buf)]
        if there:
            problems.append("services that must not be in this image: " + " ".join(there))
        # the app installations end (with code 0) after "settled" was reported: wait for them
        installed = [re.compile(rb"\[ultar-init[^\]]*\] exit app-" + a.encode() + rb" pid=\d+ code=0 ") for a in APPS]
        end = time.time() + WAIT
        while time.time() < end and not all(r.search(vm.buf) for r in installed):
            if vm.read_until(None, 2) is None:
                break
        not_installed = [a for a, r in zip(APPS, installed) if not r.search(vm.buf)]
        if not_installed:
            problems.append("apps not installed: " + " ".join(not_installed))
        # a service may not end; a one-time step (oneshot = true: the app installations, ident,
        # firstboot - ultar-init marks their exit line "one-time step done") ends on purpose, and with
        # code 0 that is no problem. Any other code or a signal stays a failure.
        # A driver process whose device is not in the machine ends with success and stays off (its
        # definition says so, `restart = "on-failure"`): the virtual machine has no E610. Only code 0.
        ended = [m.group(0).decode(errors="replace") for m in re.finditer(rb"\[ultar-init[^\]]*\] (refused|exit|failed|output) [^\r\n]*", vm.buf)
                 if not any(r.search(m.group(0)) for r in (ONE_TIME_DONE, NO_DEVICE_DONE, AT_REST))]
        if ended:
            problems.append("a service was refused or ended: " + "; ".join(ended[:3]))
        slot = re.search(rb"\[boot\] slot ([ab])", vm.buf)
        if not slot:
            problems.append("no [boot] slot line (the loader did not start the kernel from its slot)")
        if re.search(rb"kernel panic|PANIK", vm.buf, re.I):
            problems.append("kernel panic")
        if re.search(rb"\[treiber\] .* -> virtio", vm.buf):
            problems.append("a virtio device is present")
        width = height = 0
        counts = {}
        if vm.p.poll() is None:
            # give the session time for its first frame, then look at the screen
            shot_end = time.time() + WAIT
            while time.time() < shot_end:
                vm.read_until(None, 5)
                vm.monitor(f"screendump {prefix}.ppm")
                if os.path.exists(prefix + ".ppm"):
                    width, height, counts = windows_on(prefix + ".ppm")
                    if lock_screen(width, height, counts):
                        break
            if not counts or not lock_screen(width, height, counts):
                problems.append(f"the session's lock screen is not on the screen: {counts}")
            try:
                from PIL import Image
                Image.open(prefix + ".ppm").save(prefix + ".png")
            except Exception:  # Pillow is optional: the PPM stays
                pass
    finally:
        vm.end()
    detail = f"{fmt} on {controller}, display {os.environ.get('VGA', 'std')}, slot {slot.group(1).decode() if slot else '?'}, screen {width}x{height}, window pixels {counts}"
    if problems:
        print(f"VMWARE-CHECK: FEHLER ({'; '.join(problems)}) [{detail}]")
        return 1
    print(f"VMWARE-CHECK: OK ({len(SERVICES)} services, {len(APPS)} apps installed, locked session; {detail})")
    return 0


def installer(medium, prefix):
    target = prefix + "-target.raw"
    with open(target, "wb") as f:
        f.truncate(8 << 30)
    vm = Vm([(medium, "raw", "ahci", True), (target, "raw", "nvme", False)], prefix + ".log")
    problems, step, colours = [], None, 0
    try:
        found = vm.read_until(re.compile(rb"\[installer-ui\] step=(\w+) focus=(\S+) next=(\S+)"), WAIT)
        m = re.search(rb"\[installer-ui\] step=(\w+)", vm.buf)
        step = m.group(1).decode() if m else None
        if found is not True:
            problems.append("no step line of ultar-installer-ui")
        ended = [x.group(0).decode(errors="replace") for x in re.finditer(rb"\[ultar-init[^\]]*\] (refused|failed) [^\r\n]*", vm.buf)]
        if ended:
            problems.append("refused/failed: " + "; ".join(ended[:3]))
        if re.search(rb"kernel panic|PANIK", vm.buf, re.I):
            problems.append("kernel panic")
        if vm.p.poll() is None:
            vm.read_until(None, 20)  # the first frame
            vm.monitor(f"screendump {prefix}.ppm")
            if os.path.exists(prefix + ".ppm"):
                with open(prefix + ".ppm", "rb") as f:
                    data = f.read()
                body = data[data.index(b"255\n") + 4:] if b"255\n" in data else data
                colours = len({body[i:i + 3] for i in range(0, min(len(body), 6 << 20), 3 * 97)})
                try:
                    from PIL import Image
                    Image.open(prefix + ".ppm").save(prefix + ".png")
                except Exception:
                    pass
            if colours < 3:
                problems.append(f"screen empty ({colours} colours)")
    finally:
        vm.end()
        os.remove(target)
    if problems:
        print(f"INSTALLER-CHECK: FEHLER ({'; '.join(problems)}) [step {step}]")
        return 1
    print(f"INSTALLER-CHECK: OK (installer session up, first step {step}, {colours} colours on screen)")
    return 0


def fixed_cid(path, epoch):
    """qemu-img writes a random content id (CID) into the descriptor of a .vmdk, printed without leading
    zeros: one in sixteen has fewer than eight digits and the text after it then sits earlier. One from the
    file name and SOURCE_DATE_EPOCH instead, always eight digits; the descriptor area (place and size from
    the sparse header) is written again as that text and NUL up to its end."""
    import hashlib, struct
    cid = hashlib.sha256(f"ultar-vmdk:{epoch}:{os.path.basename(path)}".encode()).hexdigest()[:8].encode()
    with open(path, "r+b") as f:
        head = f.read(512)
        if head[:4] != b"KDMV":
            sys.exit(f"vmware-vm.py: {path} is not a sparse .vmdk, its content id cannot be fixed")
        start, sectors = struct.unpack_from("<QQ", head, 28)
        f.seek(start * 512)
        area = f.read(sectors * 512)
        text, found = re.subn(rb"(?m)^CID=[0-9a-f]{1,8}$", b"CID=" + cid, area.split(b"\0", 1)[0], count=1)
        if found != 1 or len(text) >= len(area):
            sys.exit(f"vmware-vm.py: no CID line in the descriptor of {path}")
        f.seek(start * 512)
        f.write(text.ljust(len(area), b"\0"))


def pack(folder, out):
    """The zip of a machine. With SOURCE_DATE_EPOCH (make-vmware.sh) reproducible: entries in name order with
    that time and fixed modes, fixed .vmdk content ids (docs/archiv/integration/release.md)."""
    folder = os.path.normpath(folder)
    top = os.path.basename(folder)
    epoch = os.environ.get("SOURCE_DATE_EPOCH")
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:
        for name in sorted(os.listdir(folder)):
            path = os.path.join(folder, name)
            if not epoch:
                z.write(path, f"{top}/{name}")
                continue
            if name.endswith(".vmdk"):
                fixed_cid(path, epoch)
            info = zipfile.ZipInfo(f"{top}/{name}", time.gmtime(max(int(epoch), 315532800))[:6])
            info.compress_type = zipfile.ZIP_DEFLATED
            # Python 3.13 names the slot compress_level, older versions _compresslevel (ubuntu-24.04: 3.12).
            setattr(info, "compress_level" if hasattr(info, "compress_level") else "_compresslevel", 6)
            info.external_attr = 0o644 << 16
            big = os.path.getsize(path) > 0x7FFFFFFF
            with open(path, "rb") as src, z.open(info, "w", force_zip64=big) as dst:
                shutil.copyfileobj(src, dst, 1 << 20)
    return 0


def selftest():
    """fixed_cid on descriptors as qemu-img leaves them: a content id of eight digits, of seven (the text after
    it one byte earlier) and of six (the last byte of the longer text still behind the NUL) give one file."""
    import hashlib, struct
    text = ('# Disk DescriptorFile\nversion=1\nCID={}\nparentCID=ffffffff\ncreateType="monolithicSparse"\n\n'
            '# Extent description\nRW 131072 SPARSE "UltarOS-v2-medium.vmdk"\n\nddb.adapterType = "lsilogic"\n')
    head = (b"KDMV" + struct.pack("<IIQQQQ", 1, 3, 131072, 128, 1, 20)).ljust(512, b"\0")
    grains = bytes(range(256)) * 2
    want = hashlib.sha256(b"ultar-vmdk:1765400000:UltarOS-v2-medium.vmdk").hexdigest()[:8]
    results = set()
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "UltarOS-v2-medium.vmdk")
        for cid, behind in (("9f3c5a17", b""), ("5c49b62", b""), ("d4015d", b"\0\n")):
            with open(path, "wb") as f:
                f.write(head + (text.format(cid).encode() + behind).ljust(20 * 512, b"\0") + grains)
            fixed_cid(path, "1765400000")
            with open(path, "rb") as f:
                results.add(f.read())
    if results != {head + text.format(want).encode().ljust(20 * 512, b"\0") + grains}:
        print(f"VMDK-CID: FAIL ({len(results)} different files from 3 descriptors, or not the expected one)")
        return 1
    print("VMDK-CID: OK (content ids of 8, 7 and 6 digits give the same file)")
    return 0


def main():
    a = sys.argv[1:]
    if a == ["selftest"]:
        return selftest()
    if len(a) == 3 and a[0] == "zip" and os.path.isdir(a[1]):
        return pack(a[1], a[2])
    if len(a) == 3 and a[0] == "installer":
        return installer(a[1], a[2])
    if len(a) == 3 and a[0] == "part":
        return part(a[1], a[2])
    if len(a) == 5 and a[0] == "check" and a[2] in ("raw", "vmdk") and a[3] in ("nvme", "ahci"):
        return check(a[1], a[2], a[3], a[4])
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main())
