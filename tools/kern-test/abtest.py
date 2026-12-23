#!/usr/bin/env python3
"""A/B gate in QEMU (called by ab-test.sh): abtest.py <work dir with medium.img, target.img, stick.img>.
   Every check prints "ok    …" or "FAIL  …"; the last line is the verdict (see ab-test.sh)."""
import os, random, re, select, shutil, struct, subprocess, sys, time, zlib

W = sys.argv[1]
CODE = "/usr/share/OVMF/OVMF_CODE_4M.fd"
TARGET, MEDIUM, STICK = f"{W}/target.img", f"{W}/medium.img", f"{W}/stick.img"
VARS = f"{W}/vars.fd"
PROMPT = re.compile(rb"ultar-kern[^\n>]*> ")
START_PAGE = b"[oberflaeche] Startseite"
PROMPT_OR_PAGE = re.compile(rb"ultar-kern[^\n>]*> |\[oberflaeche\] Startseite")
AGENT = "/bin/ab-agent - /usr/bin/ultar-updated /usr/bin/uupdate /etc/ultar/update.conf"
BUNDLE = "/media/vda-0"
PARTS = "/dev/ultar/part"
# entry → StartImage under QEMU TCG. Since the start-image signature (P3.2/P3.5) this includes reading the whole
# kernel (about 4.5 MiB) and hashing it with software SHA-256, which TCG emulates at some 10-15 MB/s:
# startbild-signatur.sh measured 530-600 ms (06.12.2026; before the check: median about 20 ms). On hardware the same
# work is a few milliseconds of SHA-256; the budget here only catches a loader that grew far beyond that.
LOADER_BUDGET_US = 1_500_000
# trial deadline and TCO time-out the kernel was built with (ab-test.sh: ULTAR_PROBE_S, ULTAR_WDT_S)
PROBE_S = int(os.environ.get("ULTAR_PROBE_S", "200"))
WDT_S = int(os.environ.get("ULTAR_WDT_S", "20"))
results, loader_us = [], []
LOG = open(f"{W}/serial.log", "ab")


def check(name, ok, detail=""):
    results.append(ok)
    print(("ok    " if ok else "FAIL  ") + name + ("" if ok or not detail else f"  [{detail}]"), flush=True)
    return ok


class Vm:
    def __init__(self, disks, install=False, protokoll=None):
        # fresh firmware variables per start: the firmware then finds the disk's start partition itself
        shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", VARS)
        args = ["qemu-system-x86_64", "-machine", "q35", "-m", "1024", "-smp", os.environ.get("SMP", "2"), "-cpu", "max",
                "-display", "none", "-no-reboot", "-serial", "stdio",
                # the TCO watchdog of the ICH9 may restart the machine (QEMU's default holds NO_REBOOT)
                "-global", "ICH9-LPC.noreboot=false",
                "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}", "-drive", f"if=pflash,format=raw,file={VARS}"]
        args += ["-netdev", "user,id=n", "-device", "virtio-net-pci,netdev=n"] if install else ["-nic", "none"]
        for i, (f, dev) in enumerate(disks):
            if protokoll and f == TARGET:
                # every write and every flush of the installed disk also goes into the log (dm-log-writes format)
                args += ["-blockdev", f"driver=blklogwrites,node-name=d{i},file.driver=file,file.filename={f},log.driver=file,"
                         f"log.filename={protokoll},log-sector-size=512", "-device", f"{dev},drive=d{i},serial=ultar"]
                continue
            args += ["-drive", f"file={f},if=none,id=d{i},format=raw", "-device", f"{dev},drive=d{i}" + (",serial=ultar" if dev == "nvme" else "")]
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.buf = b""
        self.log = b""
        self.started = time.time()

    def read_until(self, pat, timeout):
        """pat: bytes, compiled regex, or None (until exit). True when found; 'exit' when QEMU ended."""
        end = time.time() + timeout
        while time.time() < end:
            r, _, _ = select.select([self.p.stdout], [], [], 0.05)
            if r:
                d = os.read(self.p.stdout.fileno(), 65536)
                if not d:
                    self.p.wait()
                    return "exit"
                self.buf += d
                self.log += d
                LOG.write(d)
                if pat is not None and (pat.search(self.buf) if hasattr(pat, "search") else pat in self.buf):
                    return True
            elif self.p.poll() is not None:
                return "exit"
        return False

    def cmd(self, line, timeout=60):
        """Runs a console command; returns its output (until the next prompt)."""
        self.buf = b""
        self.p.stdin.write(line.encode() + b"\r")
        self.p.stdin.flush()
        self.read_until(PROMPT, timeout)
        return self.buf.decode("utf-8", "replace")

    def key(self, k, pause=1.2):
        self.p.stdin.write(k.encode())
        self.p.stdin.flush()
        self.read_until(b"\x00never", pause)

    def kill(self):
        if self.p.poll() is None:
            self.p.kill()
        self.p.wait()

    def reboot(self):
        self.p.stdin.write(b"neustart\r")
        self.p.stdin.flush()
        ok = self.read_until(None, 60) == "exit"
        self.kill()
        return ok


def table(path=None):
    """Newest valid slot table copy on the target disk (host side), or None."""
    with open(path or TARGET, "rb") as f:
        f.seek(512)
        h = f.read(512)
        f.seek(struct.unpack_from("<Q", h, 72)[0] * 512)
        ents = f.read(128 * 128)
        first = None
        for i in range(128):
            e = ents[i * 128:(i + 1) * 128]
            if e[56:128].decode("utf-16-le").rstrip("\0") == "ULTAR-BOOTCTL":
                first = struct.unpack_from("<Q", e, 32)[0]
        copies = []
        for off in (0, 32768):
            f.seek(first * 512 + off)
            b = f.read(64)
            ok = b[:5] == b"USLT\x01" and zlib.crc32(b[:60]) & 0xffffffff == struct.unpack_from("<I", b, 60)[0]
            copies.append(dict(default="ab"[b[5]], trial=None if b[6] == 0xFF else ("ab"[b[6]], b[7]),
                               flags=(b[8], b[9]), last="ab"[b[10]] if b[10] < 2 else "-", seq=struct.unpack_from("<I", b, 12)[0]) if ok else None)
    valid = [c for c in copies if c]
    if not valid:
        return None
    if len(valid) == 2:
        a, b = valid
        return b if 0 < (b["seq"] - a["seq"]) % 2**32 < 2**31 else a
    return valid[0]


def part(name):
    """(byte offset, byte size) of GPT partition `name` on the target disk."""
    with open(TARGET, "rb") as f:
        f.seek(512)
        h = f.read(512)
        f.seek(struct.unpack_from("<Q", h, 72)[0] * 512)
        ents = f.read(128 * 128)
    for i in range(128):
        e = ents[i * 128:(i + 1) * 128]
        if e[56:128].decode("utf-16-le").rstrip("\0") == name:
            first, last = struct.unpack_from("<QQ", e, 32)
            return first * 512, (last + 1 - first) * 512
    return None


def flip_probe(slot):
    """Flips one byte of /verity-probe in the system partition of `slot` (host side); returns its offset."""
    off, size = part(f"ultar-system-{slot}")
    with open(TARGET, "r+b") as f:
        f.seek(off)
        data = f.read(size)
        at = data.find(b"VERITY-PROBE-")
        if at < 0:
            return None
        f.seek(off + at + 3)
        b = f.read(1)
        f.seek(off + at + 3)
        f.write(bytes([b[0] ^ 0x20]))
        return off + at + 3


def unflip(at):
    with open(TARGET, "r+b") as f:
        f.seek(at)
        b = f.read(1)
        f.seek(at)
        f.write(bytes([b[0] ^ 0x20]))


def verity(vm, slot, version):
    """Checks that the running slot was mounted verified with the image's signed version."""
    out = vm.cmd("zeige /proc/ultar/verity").replace("\r", "")
    return check(f"verity: slot {slot} verified (signed version {version})", "zustand geprueft" in out and f"fassung {version}\n" in out
                 and f"[verity] Slot {slot} geprueft" in vm.log.decode("utf-8", "replace"), out[-300:])


def boot(expect_slot=None, trial=None, stick=True, timeout=180, protokoll=None):
    """Starts the installed disk; returns (vm, slot line) once the console is there (vm None if QEMU ended)."""
    disks = ([(STICK, "virtio-blk-pci")] if stick else []) + [(TARGET, "nvme")]
    vm = Vm(disks, protokoll=protokoll)
    got = vm.read_until(PROMPT_OR_PAGE, timeout)
    if got is True and START_PAGE in vm.buf:
        # an installed system may open the start page first: tile 1 is the terminal
        vm.p.stdin.write(b"1")
        vm.p.stdin.flush()
        got = vm.read_until(PROMPT, 60)
    m = re.search(rb"\[boot\] slot ([ab])( \(trial\))?, loader (\d+) us", vm.buf)
    if m:
        loader_us.append(int(m.group(3)))
    if got is not True:
        vm.kill()
        return None, m
    if expect_slot:
        slot = vm.cmd("zeige /proc/ultar/boot_slot")
        check(f"start: slot {expect_slot}{' (trial)' if trial else ''}", m is not None and m.group(1).decode() == expect_slot
              and bool(m.group(2)) == bool(trial) and f"\n{expect_slot}" in slot.replace("\r", ""),
              (m.group(0).decode() if m else "no [boot] line") + " / " + slot.strip()[-40:])
    return vm, m


def agent(vm, *groups, timeout=900):
    line = AGENT + " " + " -- ".join(groups)
    return vm.cmd(line, timeout)


def eintraege(pfad):
    """The write log of a run: [(flush, force, sector, data)] (dm-log-writes format, QEMU blklogwrites)."""
    aus = []
    with open(pfad, "rb") as f:
        magic, _, n, ss = struct.unpack("<QQQI", f.read(28))
        assert magic == 0x6A736677736872
        f.seek(ss)
        for _ in range(n):
            sektor, sektoren, flags, _ = struct.unpack("<QQQQ", f.read(ss)[:32])
            daten = b"" if flags & (4 | 8) else f.read(sektoren * ss)
            aus.append((bool(flags & 1), bool(flags & 2), sektor * ss // 512, daten))
    return aus


class Zustaende:
    """States a power cut can leave: `basis` plus the log up to a place – what the last flush covered is on the
    disk, of every sector written since then one of its versions, picked with a fixed seed."""

    def __init__(self, basis, protokoll, fest):
        self.log, self.i, self.offen, self.fest = eintraege(protokoll), 0, {}, fest
        subprocess.run(["cp", "--sparse=always", basis, fest], check=True)
        self.rnd = random.Random(7)

    def bis(self, stelle, ziel):
        with open(self.fest, "r+b", buffering=0) as f:
            while self.i < stelle:
                flush, force, sektor, daten = self.log[self.i]
                if flush:
                    for s, v in self.offen.items():
                        f.seek(s * 512)
                        f.write(v[-1])
                    self.offen = {}
                for k in range(0, len(daten), 512):
                    self.offen.setdefault(sektor + k // 512, []).append(daten[k:k + 512])
                if force:
                    for k in range(0, len(daten), 512):
                        f.seek((sektor + k // 512) * 512)
                        f.write(self.offen.pop(sektor + k // 512)[-1])
                self.i += 1
        subprocess.run(["cp", "--sparse=always", self.fest, ziel], check=True)
        with open(ziel, "r+b", buffering=0) as f:
            for s, v in self.offen.items():
                w = self.rnd.randrange(len(v) + 1)
                if w:
                    f.seek(s * 512)
                    f.write(v[w - 1])


def bestaetigung_abgebrochen(neu, alt):
    """I (OFFEN-PLAN 7.26 d): power loss in the trial start, while it is confirmed and while the floor is raised.
    `neu`/`alt`: slot of the pending release (0.14.0, index 8) and of the running one. The confirming start runs once with
    every write logged; then the disk is put together as a cut would leave it, at every write to the slot table, at
    the floor files and at places in between, and started again."""
    basis, log = f"{W}/i-basis.img", f"{W}/i-log.img"
    subprocess.run(["cp", "--sparse=always", TARGET, basis], check=True)
    open(log, "wb").close()
    vm, _ = boot(neu, trial=True, protokoll=log)
    if vm is None:
        return check("I starts", False)
    out = agent(vm, "status")
    check("I confirmed", f"Running version: 0.14.0 (slot {neu})" in out, out[-300:])
    vm.kill()
    fertig = table()
    check("I: slot table after the confirmation", fertig is not None and fertig["default"] == neu and fertig["trial"] is None, str(fertig))
    ab, laenge = part("ULTAR-BOOTCTL")
    z = Zustaende(basis, log, f"{W}/i-fest.img")
    # before and after every write to the slot table, before and after the two floor files (their text holds the new
    # index with its digest), and six places spread over the rest
    boden = b"8 2c624232cdd221771294dfbb310aca000a0df6ac8b66b696d90ef06fdefb64a3\n"
    tab, flr = [], []
    for i, (_, _, sektor, daten) in enumerate(z.log):
        if daten and ab <= sektor * 512 < ab + laenge:
            tab.append(i)
        # the data partition is not encrypted here: the text is in the block as written
        if boden in daten:
            flr.append(i)
    check("I: the log shows the slot table and the floor being written", len(tab) >= 2 and len(flr) >= 1, f"{len(tab)} {len(flr)}")
    stellen = {i + d for i in tab + flr for d in (0, 1)}
    stellen |= {len(z.log) * k // 7 for k in range(1, 7)}
    alle = range(1, len(z.log) + 1)
    schlecht = []
    starts = 0
    for stelle in sorted(stellen | set(z.rnd.sample(alle, min(40, len(alle))))):
        z.bis(stelle, TARGET)
        t = table()
        if t is None or not (t["default"] == alt or (t["default"] == neu and t["trial"] is None)):
            schlecht.append((stelle, t))
        if stelle not in stellen:
            continue
        starts += 1
        vm, m = boot(timeout=240)
        if vm is None or m is None:
            check(f"I: cut before write {stelle} of {len(z.log)}: the device starts", False, str(t))
            continue
        slot = m.group(1).decode()
        floor = vm.cmd("zeige /data/ultar/update/state/rollback.a").replace("\r", "") + vm.cmd("zeige /data/ultar/update/state/rollback.b").replace("\r", "")
        erhoeht = boden.decode() in floor
        out = agent(vm, "status")
        version = "0.14.0" if slot == neu else "0.11.0" if alt == "a" else "0.12.0"
        check(f"I: cut before write {stelle} of {len(z.log)}: slot {slot} runs and says so, "
              f"floor {'raised after the confirmation' if erhoeht else 'not raised'}",
              slot == neu and f"Running version: {version} (slot {slot})" in out and "Verity verweigert" not in vm.log.decode("utf-8", "replace")
              # the floor never runs ahead: raised only once the table calls the new slot confirmed
              and (not erhoeht or (t is not None and t["default"] == neu and t["trial"] is None)), f"{t} {out[-200:]}")
        vm.kill()
        t = table()
        check(f"I: … and is confirmed afterwards", t is not None and t["default"] == neu and t["trial"] is None, str(t))
    check(f"I: a valid slot table in every state ({starts} started, 40 more looked at)", not schlecht, str(schlecht[:3]))
    z.bis(len(z.log), TARGET)
    for f in (basis, log, z.fest):
        os.remove(f)


def run():
    # a fresh, empty target disk (a disk with a system on it would make the medium start that system)
    with open(TARGET, "wb") as f:
        f.truncate(1 << 30)
    # --- installation: the medium's service manager runs ultar-install-headless (installer user, right raw_device)
    vm = Vm([(MEDIUM, "virtio-blk-pci"), (TARGET, "nvme")], install=True)
    check("installer started", vm.read_until(b"[install-headless] disks offered: 1", 180) is True, vm.buf[-300:].decode("utf-8", "replace"))
    end = re.compile(rb"\[install-headless\] (installed: A/B layout, \d+ partitions, slot A active|failed: [^\r\n]*)")
    vm.read_until(end, 900)
    done = end.search(vm.buf)
    check("installation in the A/B layout", done is not None and done.group(1).startswith(b"installed"), vm.buf[-300:].decode("utf-8", "replace"))
    vm.kill()
    t = table()
    check("factory slot table on ULTAR-BOOTCTL", t is not None and t["default"] == "a" and t["trial"] is None and t["flags"] == (3, 0), str(t))

    # --- slot A, raw access rules, offline update to B
    vm, _ = boot("a")
    if vm is None:
        return check("installed system starts", False)
    verity(vm, "a", 1)
    out = vm.cmd(f"/bin/ab-agent rawcheck {PARTS}/ultar-system-a {PARTS}/ultar-system-b {PARTS}/ULTAR-BOOTCTL")
    check("raw: running slot not writable (EBUSY)", "running-write refused 16" in out, out[-200:])
    check("raw: other slot writable, fsync = device flush", "other-write ok size" in out and "fsync true" in out, out[-200:])
    check("raw: slot table readable", "AGENT RAW table USLT" in out, out[-200:])
    out = agent(vm, "status", f"offline {BUNDLE}/b.uup", "apply", "status")
    # the agent starts the daemon as init does from updated.toml (SECURITY-AUDIT S-09, plan 5.6)
    m = re.search(r"AGENT DAEMON uid=\S+ rights=\S+ filter=\S+", out)
    check("updater as its own user 841, right raw_device only, system call filter app",
          m is not None and m.group(0) == "AGENT DAEMON uid=841 rights=20 filter=app", m.group(0) if m else out[-300:])
    check("slot A runs 0.7.0", "Running version: 0.7.0 (slot a)" in out, out[-400:])
    check("update B applied (offline .uup)", "AGENT EXIT apply 0" in out and "Pending version: 0.8.0" in out, out[-600:])
    t = table()
    check("B is a pending trial with 3 attempts", t and t["trial"] == ("b", 3) and t["flags"][1] == 1, str(t))
    check("restart", vm.reboot())
    vm, _ = boot("b", trial=True)
    if vm is None:
        return check("B starts", False)
    verity(vm, "b", 2)
    out = agent(vm, "status")
    check("B confirmed after its health check", "Running version: 0.8.0 (slot b)" in out, out[-400:])
    # read throughput: the same 32 MiB file from the verified slot (twice: hash blocks cold, then cached) and from the
    # unverified data partition (same disk, same ext4 code)
    mess = {}
    for name, path in (("verity1", "/verity-mess"), ("verity2", "/verity-mess"), ("plain", "/data/verity-mess")):
        out = vm.cmd(f"lesezeit {path}", 300).replace("\r", "")
        m = re.search(r"lesezeit \S+: (\d+) Bytes in (\d+) us", out)
        mess[name] = (int(m.group(1)), int(m.group(2))) if m else None
    ok = all(v is not None and v[0] == 32 << 20 for v in mess.values())
    line = ", ".join(f"{k} {v[0] / v[1]:.1f} MB/s" for k, v in mess.items() if v and v[1]) if ok else str(mess)
    stat = vm.cmd("zeige /proc/ultar/verity").replace("\r", "")
    counters = re.search(r"bloecke \d+.*", stat)
    print(f"VERITY-MESSUNG: {line}; {counters.group(0) if counters else '-'}", flush=True)
    check("verity: 32 MiB read from the verified slot and from the data partition (throughput measured)", ok, line)
    t = table()
    check("B is default and successful, trial over", t and t["default"] == "b" and t["trial"] is None and t["flags"][1] == 3, str(t))
    vm.reboot()
    # --- a block of the running (confirmed) slot changed on the disk: that file reads as EIO, the rest works
    at = flip_probe("b")
    check("verity: probe file found in slot B on the disk", at is not None)
    vm, _ = boot("b")
    if vm is None:
        return check("B starts with a changed block (regular start)", False)
    out = vm.cmd("zeige /verity-probe").replace("\r", "")
    stat = vm.cmd("zeige /proc/ultar/verity").replace("\r", "")
    check("verity: changed block reads as EIO, logged, counted", "E/A-Fehler (EIO)" in out and "VERITY-PROBE" not in out
          and "passt nicht zum Hash-Baum" in vm.log.decode("utf-8", "replace") and re.search(r"fehler [1-9]", stat) is not None, out[-200:] + stat[-200:])
    out = vm.cmd("zeige /etc/ultar/release")
    check("verity: other files of the slot still read", "b 0.8.0" in out, out[-200:])
    vm.reboot()
    if at is not None:
        unflip(at)
    vm, _ = boot("b")
    if vm is None:
        return check("B starts again", False)

    # --- C: the new kernel panics; 3 attempts, then back to B
    out = agent(vm, f"offline {BUNDLE}/c.uup", "apply")
    check("C applied to slot A", "AGENT EXIT apply 0" in out, out[-400:])
    vm.reboot()
    panics = 0
    for _ in range(3):
        vm = Vm([(STICK, "virtio-blk-pci"), (TARGET, "nvme")])
        r = vm.read_until(PROMPT, 180)
        panics += int(r == "exit" and b"ab-test-panic" in vm.buf and b"trial start of slot a failed" in vm.buf)
        vm.kill()
    check("C: kernel panic restarts the machine on each of its 3 attempts", panics == 3, f"{panics} of 3")
    vm, _ = boot("b")
    if vm is None:
        return check("fallback to B after C", False)
    out = agent(vm, "status", "history 1")
    check("C given up: B runs, history says it went back", "Running version: 0.8.0 (slot b)" in out and "returned to the previous version" in out, out[-500:])

    # --- D: starts, but never confirms (no health report); 3 attempts, then back to B
    out = agent(vm, f"offline {BUNDLE}/d.uup", "apply")
    check("D applied to slot A", "AGENT EXIT apply 0" in out, out[-400:])
    vm.reboot()
    # nobody confirms D: each trial is ended by the TCO watchdog (no longer reloaded after PROBE_S), not by a command
    for attempt in range(3):
        vm, _ = boot("a", trial=True)
        if vm is None:
            return check(f"D attempt {attempt + 1} starts", False)
        armed = b"trial watchdog armed" in vm.log and b"TCO hardware watchdog" in vm.log
        ended = vm.read_until(None, PROBE_S + 2 * WDT_S + 180) == "exit"
        took = time.time() - vm.started
        vm.kill()
        check(f"D attempt {attempt + 1}: hangs unconfirmed, the TCO restarts it after {took:.0f} s (deadline {PROBE_S} s)",
              armed and ended and took >= PROBE_S and b"trial start of slot a failed" not in vm.log, vm.log[-300:].decode("utf-8", "replace"))
    vm, _ = boot("b")
    if vm is None:
        return check("fallback to B after D", False)
    out = agent(vm, "status", "history 1")
    check("D given up after its attempts: B runs, history says it went back", "Running version: 0.8.0 (slot b)" in out and "returned to the previous version" in out, out[-500:])

    # --- E: power loss while the bundle is staged and while the slot is written (apply)
    # Every attempt stages again from the stick: a staged bundle that the kernel's ext4 writer could not
    # put on the disk (see boot-ab.md, findings) does not survive the cut – the updater then refuses to
    # apply (safe), and the next attempt fetches it again.
    e_running = False
    for marker, delay in ((b"AGENT DAEMON ready", 2.0), (b"Installing the update", 0.3), (b"Installing the update", 1.5),
                          (b"Installing the update", 4.0)):
        vm.buf = b""
        vm.p.stdin.write((AGENT + f" offline {BUNDLE}/e.uup -- apply\r").encode())
        vm.p.stdin.flush()
        seen = vm.read_until(marker, 600) is True
        vm.read_until(b"\x00never", delay)
        vm.kill()
        where = f"{delay:.1f} s after '{marker.decode()}'"
        t = table()
        check(f"power loss {where}: table valid, A not startable or E complete",
              seen and t is not None and (t["flags"][0] == 0 or t["trial"] == ("a", 3)), str(t))
        vm, m = boot()
        check(f"power loss {where}: device starts a valid slot", vm is not None and m is not None and
              (m.group(1) == b"b" or (m.group(1) == b"a" and m.group(2))), m.group(0).decode() if m else "no start")
        if vm is None:
            return
        if m.group(1) == b"a":
            e_running = True  # the cut came after the apply had completed: E is on its trial start
            break
    if not e_running:
        out = agent(vm, f"offline {BUNDLE}/e.uup", "apply")
        check("E applied after the interruptions", "AGENT EXIT apply 0" in out and "Pending version: 0.11.0" in out, out[-400:])
        vm.reboot()
        vm, _ = boot("a", trial=True)
        if vm is None:
            return check("E starts", False)
    out = agent(vm, "status")
    check("E confirmed in slot A", "Running version: 0.11.0 (slot a)" in out, out[-300:])

    # --- F pending in slot B: power loss while the loader writes the slot table
    out = agent(vm, f"offline {BUNDLE}/f.uup", "apply")
    check("F applied to slot B", "AGENT EXIT apply 0" in out, out[-400:])
    vm.reboot()
    for delay in (0.0, 0.003, 0.01, 0.03, 0.1, 0.3):
        vm = Vm([(STICK, "virtio-blk-pci"), (TARGET, "nvme")])
        seen = vm.read_until(re.compile(rb"BdsDxe: starting Boot"), 120) is True
        time.sleep(delay)
        vm.kill()
        t = table()
        check(f"power loss {delay * 1000:.0f} ms after the firmware starts the loader: a valid table "
              f"({'trial ' + str(t['trial']) if t else '-'})", seen and t is not None, str(t))
    t = table()
    vm, m = boot()
    want = "b" if t and t["trial"] and t["trial"][0] == "b" and t["trial"][1] > 0 else (t["default"] if t else "?")
    check("after the loader cuts the device starts the slot the table names", vm is not None and m is not None and
          m.group(1).decode() == want, f"{m.group(0).decode() if m else '-'} {t}")
    if vm is None:
        return
    out = agent(vm, "status")
    if want == "b":
        check("F confirmed in slot B", "Running version: 0.12.0 (slot b)" in out, out[-300:])
    else:
        check("F given up (the cuts spent its attempts), E runs", "Running version: 0.11.0 (slot a)" in out, out[-300:])
    # --- G: a block changed after signing (installed through the updater like any release): every trial start
    # refuses the block (EIO in the kernel, the trial restarts), after 3 attempts the device returns
    running = want
    out = agent(vm, f"offline {BUNDLE}/g.uup", "apply")
    check(f"G applied to slot {'a' if running == 'b' else 'b'}", "AGENT EXIT apply 0" in out, out[-400:])
    vm.reboot()
    refused = 0
    for _ in range(3):
        vm = Vm([(STICK, "virtio-blk-pci"), (TARGET, "nvme")])
        r = vm.read_until(PROMPT, 240)
        refused += int(r == "exit" and b"passt nicht zum Hash-Baum" in vm.log and b"failed - restarting" in vm.log)
        vm.kill()
    check("G: the changed block ends each of its 3 trial starts (verity, restart)", refused == 3, f"{refused} of 3")
    vm, m = boot()
    check("fallback after G", vm is not None and m is not None and m.group(1).decode() == running and not m.group(2),
          m.group(0).decode() if m else "-")
    if vm is None:
        return
    out = agent(vm, "status", "history 1")
    check("G given up: history says it went back", "returned to the previous version" in out, out[-400:])
    # --- H (OFFEN-PLAN 7.26 d): bundles the updater must refuse; the slot table stays as it was
    before = table()
    for name, what in (("x", "changed after signing"), ("y", "signed by an untrusted key"), ("b", "older, below the floor")):
        out = agent(vm, f"offline {BUNDLE}/{name}.uup", "apply")
        check(f"H: bundle {what} refused, nothing applied", "AGENT EXIT apply 0" not in out and "AGENT EXIT" in out,
              out[-400:])
    check("H: slot table unchanged after the refused bundles", before is not None and table() == before, f"{before} {table()}")
    # --- I (OFFEN-PLAN 7.26 d): power loss in the trial start, while confirming and while raising the floor
    out = agent(vm, f"offline {BUNDLE}/i.uup", "apply")
    ok = check("I applied to the other slot", "AGENT EXIT apply 0" in out, out[-400:])
    vm.reboot()
    if ok:
        bestaetigung_abgebrochen("a" if running == "b" else "b", running)
    # QEMU without KVM on a shared host: single starts vary a lot; the median is the loader's cost
    times = sorted(loader_us)
    median = times[len(times) // 2] if times else None
    check(f"loader adds < {LOADER_BUDGET_US // 1000} ms (median {median} us, min {times[0] if times else '-'}, "
          f"max {times[-1] if times else '-'} us over {len(times)} starts, QEMU TCG)",
          median is not None and median < LOADER_BUDGET_US)


if __name__ == "__main__":
    try:
        run()
    finally:
        LOG.close()
    failed = results.count(False)
    if failed == 0 and results:
        print(f"AB-TEST: ALLES OK ({len(results)} checks)")
        sys.exit(0)
    print(f"AB-TEST: FEHLER ({failed} of {len(results)} checks failed)")
    sys.exit(1)
