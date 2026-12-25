"""The machine of installer-e2e.py: QEMU with firmware, TPM, disks and keyboard, and the lines the installer reports."""
import os, re, select, shutil, socket, subprocess, tempfile, time

from hid_kombi import Kombi

CODE = "/usr/share/OVMF/OVMF_CODE_4M.fd"
VARS = "/usr/share/OVMF/OVMF_VARS_4M.fd"
WAIT = float(os.environ.get("WAIT", "900"))
# Values the first start stores from the installer defaults (language, 2x keyboard, 2x time zone,
# 2x accessibility, device name, chosen components: firstboot_settings.rs)
SETTINGS_STORED = 9
USER = os.environ.get("USER_NAME", "anas")
# G1=1 with FERN: disks and spec of the device check (tools/geraet-lebenszyklus) - installer-e2e.sh
G1 = os.environ.get("G1") == "1"
FULL = "Anas Kara"
# the password of this run (installer-e2e.sh makes one); run alone: one of its own
PASSWORD = os.environ.get("INSTALL_PW") or "k" + os.urandom(6).hex() + "-Zx"
# the PC's public SSH key typed on the account step; the first start puts it into the developer access
SSH_KEY = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl pc"
# the device chip's PIN typed on the encryption step (VS-1)
PIN = "482915"
# The kernel polls the USB keyboard (no interrupts): a key is held long enough to be seen down and up.
HOLD_MS = int(os.environ.get("HOLD_MS", "300"))
# Pause after each typed character: under TCG one frame of the installer takes long, and the kernel polls the
# keyboard (no interrupts) - characters typed faster than the frames are lost (open point, installer-boot.md).
TYPE_GAP = float(os.environ.get("TYPE_GAP", "2.5"))
# whole lines only: a line read half ("next=of") is not a report yet
REPORT = re.compile(rb"\[installer-ui\] step=(\w+) focus=(\S+) next=(\S+)\r?\n")


class Vm:
    def __init__(self, disks, log, tpm=None, kombi=False):
        self.dir = tempfile.mkdtemp(prefix="ultar-inst-e2e-")
        self.mon = os.path.join(self.dir, "monitor")
        self.swtpm = None
        shutil.copy(VARS, os.path.join(self.dir, "vars.fd"))
        args = ["qemu-system-x86_64", "-machine", "q35", "-accel", "tcg", "-cpu", "max",
                "-m", os.environ.get("MEM", "1024"), "-smp", os.environ.get("SMP", "2"),
                "-display", "none", "-no-reboot", "-vga", "std",
                "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}",
                "-drive", f"if=pflash,format=raw,file={self.dir}/vars.fd",
                "-netdev", "user,id=n", "-device", "e1000e,netdev=n",
                # keys through the i8042 (PS/2) keyboard, which a VMware machine has too; the USB keyboard path
                # loses keys typed through the monitor (open point in docs/archiv/integration/installer-boot.md)
                "-device", "qemu-xhci,id=xh", "-device", "usb-tablet,bus=xh.0",
                "-monitor", f"unix:{self.mon},server,nowait", "-serial", "stdio"]
        self.kombi = Kombi(os.path.join(self.dir, "kombi.sock")) if kombi else None
        if kombi:
            args += self.kombi.args("xh.0")
        if tpm:
            # a TPM 2.0 (swtpm) whose state `tpm` outlives this start, as the chip of a device
            os.makedirs(tpm, exist_ok=True)
            sock = os.path.join(self.dir, "tpm.sock")
            self.swtpm = subprocess.Popen(["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={tpm}", "--ctrl",
                                           f"type=unixio,path={sock}", "--flags", "startup-clear", "--terminate"],
                                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            for _ in range(300):
                if os.path.exists(sock):
                    break
                time.sleep(0.1)
            args += ["-chardev", f"socket,id=chrtpm,path={sock}", "-tpmdev", "emulator,id=tpm0,chardev=chrtpm",
                     "-device", "tpm-tis,tpmdev=tpm0"]
        for i, (path, controller) in enumerate(disks):
            args += ["-drive", f"file={path},if=none,id=d{i},format=raw"]
            args += ["-device", {"nvme": f"nvme,serial=ultar{i},drive=d{i}", "ahci": f"ide-hd,bus=ide.{i},drive=d{i}",
                                 "usb": f"usb-storage,bus=xh.0,drive=d{i},bootindex=0"}[controller]]
        self.p = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.buf = b""
        self.log = open(log, "wb")
        self.sock = None

    def pump(self, timeout):
        """Reads output for at most `timeout` seconds; False when QEMU ended."""
        ready, _, _ = select.select([self.p.stdout], [], [], timeout)
        if ready:
            data = os.read(self.p.stdout.fileno(), 65536)
            if not data:
                return False
            self.buf += data
            self.log.write(data)
            self.log.flush()
        return self.p.poll() is None or bool(ready)

    def rest(self, seconds):
        """Reads output for the whole time (`pump` returns with the first output: keys sent after
        it would overlap the one still held)."""
        end = time.time() + seconds
        while time.time() < end and self.pump(max(0.01, end - time.time())):
            pass

    def wait_for(self, pattern, timeout, start=0):
        end = time.time() + timeout
        while time.time() < end:
            m = pattern.search(self.buf, start)
            if m:
                return m
            if not self.pump(0.2):
                return pattern.search(self.buf, start)
        return None

    def monitor(self, command):
        if self.sock is None:
            for _ in range(50):
                try:
                    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                    s.connect(self.mon)
                    break
                except OSError:
                    time.sleep(0.2)
            s.settimeout(5)
            self.sock = s
            time.sleep(0.3)
            try:
                s.recv(65536)
            except OSError:
                pass
        self.sock.sendall(command.encode() + b"\n")
        time.sleep(0.15)
        try:
            self.sock.recv(65536)
        except OSError:
            pass

    def end(self):
        if self.kombi:
            self.kombi.close()
        if self.sock:
            self.sock.close()
        if self.p.poll() is None:
            self.p.kill()
        self.p.wait()
        if self.swtpm:
            if self.swtpm.poll() is None:
                self.swtpm.kill()
            self.swtpm.wait()
        self.log.close()
        shutil.rmtree(self.dir, ignore_errors=True)


def last_report(vm):
    found = list(REPORT.finditer(vm.buf))
    if not found:
        return None
    m = found[-1]
    return m.group(1).decode(), m.group(2).decode(), m.group(3).decode(), len(found)


KEYS = {" ": "spc", "-": "minus", ".": "dot", "_": "shift-minus"}


def keyname(c):
    if c.isdigit() or ("a" <= c <= "z"):
        return c
    if "A" <= c <= "Z":
        return "shift-" + c.lower()
    return KEYS[c]


class Driver:
    def __init__(self, vm):
        self.vm = vm

    def press(self, key, settle=1.5):
        """Sends a key and waits until the installer reported something new (or `settle` passed)."""
        before = len(REPORT.findall(self.vm.buf))
        # Return a third as long: on a busy computer QEMU lets go of it late, and held for half a second it repeats -
        # two pages at once, the one between them never drawn (ComponentsTier, CI 51788015667)
        self.vm.monitor(f"sendkey {key} {HOLD_MS // 3 if key == 'ret' else HOLD_MS}")
        end = time.time() + settle
        while time.time() < end:
            if len(REPORT.findall(self.vm.buf)) > before:
                # a burst of reports can follow one key: let it finish
                self.vm.pump(0.3)
                return
            self.vm.pump(0.1)

    def focus(self, want, guard=120):
        for _ in range(guard):
            r = last_report(self.vm)
            if r and r[1] == want:
                return True
            self.press("tab")
        r = last_report(self.vm)
        return bool(r and r[1] == want)

    def type(self, text):
        for c in text:
            self.vm.monitor(f"sendkey {keyname(c)} {HOLD_MS}")
            self.vm.rest(TYPE_GAP)
        self.vm.rest(1.0)


def ends_in_order(vm, mark):
    """The machine restarts through the service manager (QEMU: -no-reboot)."""
    end = time.time() + WAIT
    while time.time() < end and vm.p.poll() is None:
        vm.pump(0.5)
    if vm.p.poll() is None:
        return "the machine did not restart"
    while vm.pump(0.1):
        pass
    return None if re.search(rb"halt Reboot", vm.buf[mark:]) else "no ordered restart"


def fern_log(medium):
    """ultar-fern.log on the medium's first partition, without the spaces it is filled up with."""
    first = 0
    with open(medium, "rb") as f:
        f.seek(1024)
        first = int.from_bytes(f.read(128)[32:40], "little")
    r = subprocess.run(["mtype", "-i", f"{medium}@@{first * 512}", "::/ultar-fern.log"], capture_output=True)
    return "\n".join(x.rstrip() for x in r.stdout.decode(errors="replace").splitlines() if x.strip()) + "\n"


def sha(path):
    import hashlib
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()
