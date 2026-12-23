#!/usr/bin/env python3
"""The life cycle of one installation in QEMU (called by lebenszyklus.sh, which describes the steps):

   lebenszyklus.py <work dir> <uverity-mk>

The work dir holds vars.fd (variable store with Secure Boot on), medium-1.img and medium-2.img (releases N and N+1),
stick.img (update bundles 1.uup, 2.uup, 3.uup; the orders of each start are written onto it) and the program
lebenslauf. One target disk, one variable store and one swtpm state pass through every start. The PIN is typed at the
loader's prompt on the serial console; the machine ends each start by itself (QEMU runs with -no-reboot)."""
import importlib.util, os, re, shutil, socket, struct, subprocess, sys, tempfile, time, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import startbild as sb  # noqa: E402  same argv: work dir and uverity-mk
import tpmnv  # noqa: E402

_spec = importlib.util.spec_from_file_location("seal_e2e", os.path.join(HERE, "seal-e2e.py"))
seal = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(seal)

W = sys.argv[1]
CODE = "/usr/share/OVMF/OVMF_CODE_4M.secboot.fd"
PIN = b"20262026"  # ultar_slots::seal::LAB_PIN, what `encrypt = labor` of the spec installs with
KVM = os.environ.get("LZ_KVM", "1") != "0" and os.access("/dev/kvm", os.R_OK | os.W_OK)
# seconds without one visible character after which the firmware counts as stuck (secureboot.py, SILENT_S)
SILENT_S = 60 if KVM else 120
WAIT = float(os.environ.get("LZ_WAIT", "420" if KVM else "1500"))
check = sb.check
part = sb.part
INSTALL = ("disk = nvme0n1\nerase = nvme0n1\nuser = anas\nfull_name = Anas Kara\npassword = {pw}\nlang = en\n"
           "keyboard = us\ntimezone = UTC\ndevice = leben\nencrypt = labor\n")
REPAIR = "disk = nvme0n1\nrepair = nvme0n1\nrequire = ultar-data\n"
INSTALLED = r"\[install-headless\] (installed: A/B layout|repaired: |failed: )[^\n]*\n"
OPENED = seal.OPENED


def tail(log, n=700):
    return log[-n:].replace("\n", " | ")


def monitor(path, command):
    s = socket.socket(socket.AF_UNIX)
    s.settimeout(5)
    s.connect(path)
    time.sleep(0.2)
    s.sendall(command.encode() + b"\n")
    time.sleep(0.2)
    try:
        s.recv(65536)
    except OSError:
        pass
    s.close()


class Device:
    """What a device keeps between starts: target disk, firmware variables, TPM."""

    def __init__(self, name, mib=6144):
        self.dir = os.path.join(W, name)
        os.makedirs(self.dir, exist_ok=True)
        self.disk = os.path.join(self.dir, "ziel.img")
        with open(self.disk, "wb") as f:
            f.truncate(mib << 20)
        self.vars = shutil.copy(os.path.join(W, "vars.fd"), os.path.join(self.dir, "vars.fd"))
        self.tpm = os.path.join(self.dir, "tpm")
        os.makedirs(self.tpm, exist_ok=True)
        self.name, self.n = name, 0

    def start(self, what, until=None, medium=None, orders=None, pin=True, cut=1.0, target=None, act=None,
              timeout=None, zweit=None):
        """One start; returns (serial log, True when the machine ended by itself).
        `until`: stop (cut the power) `cut` seconds after this pattern was seen; without it wait for the end.
        `medium`: installation medium on USB, first in the boot order. `orders`: lines for lebenslauf.
        `target`: other -blockdev options of the target disk. `act`: (pattern, monitor command), once.
        `zweit`: a USB stick that is not started from."""
        for _ in range(4):
            log, ended, silent = self._once(what, until, medium, orders, pin, cut, target, act, timeout or WAIT,
                                           zweit)
            if not silent:
                break
            print(f"note  {what}: the firmware stayed silent or reset before its boot option, started again", flush=True)
        return log, ended

    def _args(self, sock, mon, medium, orders, target, zweit):
        disk = target or f"driver=raw,node-name=ziel,file.driver=file,file.filename={self.disk}"
        args = ["qemu-system-x86_64", "-machine", "q35,smm=on", "-m", "1536", "-smp", os.environ.get("LZ_SMP", "2"),
                "-cpu", "max", "-display", "none", "-vga", "none", "-no-reboot", "-serial", "stdio", "-nic", "none",
                "-monitor", f"unix:{mon},server,nowait",
                "-global", "driver=cfi.pflash01,property=secure,value=on", "-global", "ICH9-LPC.noreboot=false",
                "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}",
                "-drive", f"if=pflash,format=raw,file={self.vars}",
                "-chardev", f"socket,id=chrtpm,path={sock}", "-tpmdev", "emulator,id=tpm0,chardev=chrtpm",
                "-device", "tpm-tis,tpmdev=tpm0", "-device", "qemu-xhci,id=xh",
                "-blockdev", disk, "-device", "nvme,serial=LEBENSZYKLUS,drive=ziel,bootindex=2"]
        if KVM:
            args += ["-accel", "kvm"]
        if medium:
            args += ["-drive", f"file={medium},if=none,id=med,format=raw",
                     "-device", "usb-storage,id=stick,bus=xh.0,drive=med,bootindex=1"]
        if zweit:
            args += ["-drive", f"file={zweit},if=none,id=zw,format=raw",
                     "-device", "usb-storage,bus=xh.0,drive=zw,bootindex=3"]
        if orders is not None:
            stick = os.path.join(W, "stick.img")
            path = os.path.join(self.dir, "auftrag.txt")
            with open(path, "w") as f:
                f.write("\n".join(orders) + "\n")
            subprocess.run(["mcopy", "-o", "-i", stick, path, "::/auftrag.txt"], check=True)
            args += ["-drive", f"file={stick},if=none,id=upd,format=raw", "-device", "virtio-blk-pci,drive=upd"]
        return args

    def _once(self, what, until, medium, orders, pin, cut, target, act, timeout, zweit):
        self.n += 1
        sw, sock = seal.swtpm(self.tpm)
        mon = os.path.join(tempfile.mkdtemp(prefix="lzmon."), "mon")  # short: a unix socket's path is limited
        args = self._args(sock, mon, medium, orders, target, zweit)
        env = dict(os.environ, ULTAR_KVM="0")  # not through the wrapper of ci.sh: KVM is chosen above
        p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env)
        os.set_blocking(p.stdout.fileno(), False)
        log, begin, pins = b"", time.time(), 0
        stop = re.compile(until.encode()) if until else None
        ended, silent = False, False
        raw = open(os.path.join(W, "log", f"{self.name}-{self.n:02d}.log"), "wb")
        raw.write(f"== {what}\n".encode())
        while time.time() - begin < timeout:
            chunk = p.stdout.read(65536)
            if chunk:
                log += chunk
                raw.write(chunk)
                raw.flush()
                if pin and log.count(b"PIN: ") > pins:
                    pins += 1
                    time.sleep(0.3)
                    for ch in PIN + b"\r":
                        p.stdin.write(bytes([ch]))
                        p.stdin.flush()
                        time.sleep(0.04)
                if act and re.search(act[0].encode(), log):
                    monitor(mon, act[1])
                    act = None
                if stop and stop.search(log):
                    time.sleep(cut)
                    rest = p.stdout.read(1 << 20) or b""
                    log += rest
                    raw.write(rest)
                    break
            elif p.poll() is not None:
                ended = True
                break
            else:
                visible = re.sub(rb"\x1b\[[0-9;?=]*[A-Za-z]", b"", log).strip()
                if not visible and time.time() - begin > SILENT_S:
                    silent = True
                    break
                time.sleep(0.02)
        p.kill()
        p.wait()
        time.sleep(0.5)  # let swtpm see the cut (seal-e2e.py)
        sw.kill()
        sw.wait()
        shutil.rmtree(os.path.dirname(mon), ignore_errors=True)
        text = re.sub(r"\x1b\[[0-9;?=]*[A-Za-z]", "", log.decode("utf-8", "replace")).replace("\r", "")
        silent = silent or (ended and not text.strip())
        raw.close()
        return text, ended, silent

    def table(self):
        found = [t for t in sb.tables(self.disk) if t]
        return max(found, key=lambda t: t["seq"]) if found else None

    def read(self, name, at, n):
        off, _ = part(self.disk, name)
        with open(self.disk, "rb") as f:
            f.seek(off + at)
            return f.read(n)

    def poke(self, name, at, data):
        off, _ = part(self.disk, name)
        with open(self.disk, "r+b") as f:
            f.seek(off + at)
            f.write(data)

    def break_kernels(self):
        """One byte inside each slot's kernel changed (its headers and signature stay readable)."""
        for s in "ab":
            at = (1 << 20) + 17
            b = self.read(f"ultar-kernel-{s}", at, 1)
            self.poke(f"ultar-kernel-{s}", at, bytes([b[0] ^ 0x5A]))

    def floor(self):
        with tpmnv.Tpm(self.tpm) as t:
            f = t.floor()
        return f and f["floor"]


def medium_with(source, spec, name):
    """A copy of the installation medium `source` with the spec of this test on ULTAR-INSTALL."""
    dst = os.path.join(W, name)
    subprocess.run(["cp", "--sparse=always", os.path.join(W, source), dst], check=True)
    path = os.path.join(W, "spec.conf")
    with open(path, "w") as f:
        f.write(spec)
    off, _ = part(dst, "ULTAR-INSTALL")
    subprocess.run(["mcopy", "-o", "-i", f"{dst}@@{off}", path, "::/ultar-install.conf"], check=True)
    os.unlink(path)
    return dst


def install_spec():
    # a password of this run only; nothing signs in with it
    return INSTALL.format(pw="k" + os.urandom(8).hex() + "-Zx")


def sums(log):
    return re.findall(r"LEBEN SUMME ([0-9a-f]{64} \d+)", log)


def slot(log):
    m = re.search(r"\[boot\] slot ([ab])( \(trial\))?", log)
    return (m.group(1) + ("?" if m.group(2) else "")) if m else "-"


def master_key(dev):
    """The data's master key from the installer's enrolment record, before the first start wipes it."""
    rec = dev.read("ULTAR-BOOTCTL", 160 << 10, 512)
    if rec[:8] != b"USEAL\x00\x00\x01" or zlib.crc32(rec[:97]) & 0xFFFFFFFF != struct.unpack_from("<I", rec, 97)[0]:
        return None
    path = os.path.join(dev.dir, "key")
    with open(os.open(path, os.O_CREAT | os.O_WRONLY | os.O_TRUNC, 0o600), "wb") as f:
        f.write(rec[33:97])
    return path


def host_view(dev, key):
    """(e2fsck exit code, its output, sum of the person's files) of the decrypted data partition on the host."""
    off, size = part(dev.disk, "ultar-data")
    plain = os.path.join(dev.dir, "daten.ext4")
    tool = os.path.join(W, "lebenslauf")
    r = subprocess.run([tool, "entschluesseln", dev.disk, str(off), str(size), key, plain], capture_output=True, text=True)
    if r.returncode:
        return 99, r.stderr.strip(), None
    with open(plain + ".unlesbar") as f:  # the test's disk was empty: every block was either written or is zero
        if bad := f.read().strip():
            return 99, "blocks whose checksum does not match: " + bad[:200], None
    # its journal first, as at every mount (7.35 a)
    subprocess.run(["e2fsck", "-y", "-E", "journal_only", plain], capture_output=True)
    f = subprocess.run(["e2fsck", "-fn", plain], capture_output=True, text=True)
    out = tempfile.mkdtemp(prefix="daten.", dir=dev.dir)
    subprocess.run(["debugfs", "-R", f"rdump /lebenslauf {out}", plain], capture_output=True)
    s = subprocess.run([tool, "summe", os.path.join(out, "lebenslauf")], capture_output=True, text=True).stdout.strip()
    return f.returncode, f.stdout + f.stderr, s


def begin_life(dev):
    """Steps 1 and 2; (master key file, sum of the files) or None."""
    log, _ = dev.start("1 installation", until=INSTALLED, medium=medium_with("medium-1.img", install_spec(), "m1.img"),
                       pin=False)
    check("1 installation from the medium under Secure Boot", "] installed: A/B layout" in log, tail(log))
    if "] installed" not in log:
        return None
    key = master_key(dev)
    check("1 the data is encrypted, the key waits for the TPM (enrolment record)", key is not None
          and dev.read("ultar-data", 0, 6) == b"LUKS\xba\xbe")
    if not key:
        return None
    # the installation stick stays plugged in, as people do: its own plain ultar-data must not count
    log, end = dev.start("2 first start", orders=["schreiben", "warten Running version: 0.7.0 (slot a)", "neustart"],
                         pin=False, zweit=os.path.join(W, "m1.img"))
    check("2 first start: slot a verified", slot(log) == "a" and "[verity] Slot a geprueft" in log, tail(log))
    check("2 the account of the installer is there", re.search(r"\[firstboot\] account anas created", log) is not None
          and re.search(r"\[firstboot\] account anas\n", log) is not None, tail(log))
    check("2 the loader sealed the data key in the TPM, the kernel opened /data with it",
          "data key sealed in the TPM" in log and re.search(OPENED, log) is not None, tail(log))
    check("2 the enrolment record is wiped from the disk", dev.read("ULTAR-BOOTCTL", 160 << 10, 512) == bytes(512))
    check("2 the person's files are written", len(sums(log)) == 1, tail(log))
    check("2 orderly restart (TPM2_Shutdown)", end and seal.TPM_ENDE in log, tail(log))
    return (key, sums(log)[0]) if sums(log) else None


def updates(dev, want):
    """Steps 3 to 7: update, trial, floor, broken update, return, older release."""
    log, _ = dev.start("3 update", orders=["pruefen", "update offline stick:2.uup", "update apply", "neustart"])
    check("3 second start: the PIN opens /data, the files are unchanged", "PIN: " in log and sums(log) == [want],
          tail(log))
    t = dev.table()
    check("3 update to N+1 applied, slot b waits for its trial", "LEBEN ENDE apply 0" in log and t
          and t["trial"] == ("b", 3), f"{t} {tail(log)}")

    log, _ = dev.start("4 trial of N+1", orders=["pruefen", "warten Running version: 0.8.0 (slot b)",
                                                 "warten-bestaetigt", "neustart"])
    t = dev.table()
    check("4 N+1 starts from slot b on trial, verified", slot(log) == "b?" and "[verity] Slot b geprueft" in log, tail(log))
    check("4 the start is confirmed (services answered)", "trial start of slot b confirmed" in log and t
          and t["trial"] is None and t["b"] == 3, f"{t} {tail(log)}")
    check("4 the files are unchanged", sums(log) == [want], tail(log))

    log, _ = dev.start("5 broken update", orders=["pruefen", "update offline stick:3.uup", "update apply",
                                                  "neustart"])
    check("5 N+1 is the ordinary start, the loader's floor rises to 2", slot(log) == "b"
          and "rollback floor raised to 2" in log, tail(log))
    t = dev.table()
    check("5 the broken release is applied to slot a (its fault shows only at the start)", "LEBEN ENDE apply 0" in log
          and t and t["trial"] == ("a", 3), f"{t} {tail(log)}")

    failed = 0
    for i in range(3):
        log, end = dev.start(f"6 trial {i + 1} of the broken release", orders=[])
        failed += int(end and slot(log) == "a?" and "failed - restarting" in log)
    check("6 the broken release ends each of its 3 trials by itself", failed == 3, f"{failed} of 3: {tail(log)}")
    strikes = seal.da_count(dev.tpm)
    check("6 the failed trials cost no try of the PIN (TPM dictionary counter 0)", strikes == 0, f"counter {strikes}")

    log, _ = dev.start("7 return", orders=["pruefen", "warten Running version: 0.8.0 (slot b)", "update history 1",
                                           "update offline stick:1.uup", "update apply", "neustart"])
    check("7 the device returned to N+1 by itself, history says so", slot(log) == "b"
          and "returned to the previous version" in log, tail(log))
    codes = dict(re.findall(r"LEBEN ENDE (offline|apply)[^\n]* (-?\d+)\n", log))
    check("7 the older release N-1 is refused", len(codes) == 2 and codes["apply"] != "0", f"{codes} {tail(log)}")
    t = dev.table()
    check("7 the slot table names N+1, nothing pending", t and t["trial"] is None and t["b"] == 3, str(t))
    check("7 the files are unchanged", sums(log) == [want], tail(log))


def rescue_and_repair(dev):
    """Steps 8 and 9: both kernels damaged, rescue image, repair from a medium."""
    dev.break_kernels()
    log, _ = dev.start("8 rescue", until=r"\[boot\] rescue mode[^\n]*\n", cut=3)
    check("8 both kernels damaged: none starts, the rescue image does", "rescue mode" in log
          and "image-changed" in log and slot(log) == "-", tail(log))
    check("8 the rescue image gets no data key", re.search(OPENED, log) is None, tail(log))

    names = ("ULTAR-EFI", "ULTAR-BOOTCTL", "ultar-kernel-a", "ultar-system-a")
    before = [dev.read(n, 0, 1 << 20) for n in names]
    log, _ = dev.start("9 repair, older medium", until=INSTALLED, medium=medium_with("medium-1.img", REPAIR, "m1.img"))
    check("9 a medium older than the installed system is refused, nothing written",
          "failed: installer.repair.older" in log and before == [dev.read(n, 0, 1 << 20) for n in names], tail(log))
    log, _ = dev.start("9 repair", until=INSTALLED, medium=medium_with("medium-2.img", REPAIR, "m2.img"))
    check("9 the medium of N+1 writes the system anew", "] repaired: " in log, tail(log))


def after_repair(dev, want):
    """Step 10: the repaired system with the old data."""
    log, end = dev.start("10 repaired", orders=["pruefen", "warten Running version: 0.8.0 (slot a)", "neustart"])
    check("10 the repaired system starts from slot a, verified", slot(log) == "a"
          and "[verity] Slot a geprueft" in log, tail(log))
    check("10 the TPM still opens /data with the same PIN", re.search(OPENED, log) is not None, tail(log))
    check("10 the account is still there, none was made anew", re.search(r"\[firstboot\] account anas\n", log) is not None
          and re.search(r"\[firstboot\] account \S+ created", log) is None, tail(log))
    check("10 the update service runs N+1 again", "LEBEN ERREICHT Running version: 0.8.0 (slot a)" in log, tail(log))
    check("10 the files are unchanged (SHA-256 in the machine)", sums(log) == [want], f"{want} {sums(log)}")
    check("10 orderly end", end and seal.TPM_ENDE in log, tail(log))


def run():
    dev, t0 = Device("leben"), time.time()
    begun = begin_life(dev)
    if not begun:
        return
    key, want = begun
    updates(dev, want)
    rescue_and_repair(dev)
    if os.environ.get("LZ_STOERUNG") == "daten":
        # counter check of this test: the data region changed behind the system's back - the run must fail
        dev.poke("ultar-data", (16 << 20) + (24 << 20), os.urandom(24 << 20))
    after_repair(dev, want)
    code, out, host = host_view(dev, key)
    check("11 every checksum of the data partition holds, e2fsck finds nothing", code == 0, f"{code}: {out[-400:]}")
    check("11 the files are unchanged (SHA-256 on the host)", host == want, f"{want} {host}")
    floor = dev.floor()
    check("11 the TPM's rollback floor stands at N+1", floor == 2, str(floor))
    print(f"note  {dev.n} starts in {time.time() - t0:.0f} s ({'KVM' if KVM else 'TCG'})")


def verdict(name):
    n, bad = len(sb.RESULTS), sb.RESULTS.count(False)
    print(f"{name}: ALLES OK ({n} checks)" if n and not bad else f"{name}: FEHLER ({bad} of {n})")
    sys.exit(1 if bad or not n else 0)


if __name__ == "__main__":
    run()
    verdict("LEBENSZYKLUS")
