#!/usr/bin/env python3
"""The graphical installation from A to Z on VMware-like hardware (q35, OVMF, AHCI + NVMe, e1000e, xHCI with
USB tablet, PS/2 keyboard, no virtio):

   installer-e2e.py MEDIUM.img TARGET.raw LOGPREFIX

1. The installation medium (AHCI) starts with the empty target (NVMe). The Ultar kernel starts the installer
   session (ultar-init, profile installer: logd, bus, devd, seat, compositor, ultar-installer-ui). The installer
   reports step, focus and the Next button on the console (--report); this driver presses keys through the QEMU
   monitor (sendkey: the PS/2 keyboard -> the kernel's event node -> the compositor -> the installer) and follows
   those lines: Tab until Next has the focus, Enter; on the account step it types the full name, the user name
   (Latin layout: Super+Space), the password twice and the PC's SSH key; on the summary it ticks the erase line (Space) and presses
   Install. Step 8 must show the assistant's two pages (size of the model, source; a pack on a stick below
   /media). Then it waits for "installation written", presses Restart on the last step and waits until the
   machine restarts (the service manager ends every service, the kernel resets; QEMU has -no-reboot).
   The machine has a TPM (swtpm, one state for both starts, as on a device): the encryption step offers the device
   chip first and the driver types the PIN twice (VS-1: the installer always encrypts).
2. The target alone (NVMe) starts: the loader seals the data key in the TPM from the installer's enrolment record
   (and clears it), the kernel opens the LUKS2 data partition with it -> ultar-init (profile system) ->
   ultar-firstboot turns the installer's answers into the first account and the settings (language, keyboard,
   time zone, accessibility, device name) plus the selection record; the image's check service lists the accounts.
Verdict line: "INSTALLER-E2E: OK …" (exit 0) or "INSTALLER-E2E: FEHLER (…)".
Environment: SMP (2), MEM (1024), WAIT (seconds per phase, 900), USER_NAME (anas).
FERN=<other disk>: remote installation – the medium carries ultar-fern.conf (installer-e2e.sh writes it), no key is
pressed; the installer installs onto the target (which holds an old ultar-data) by itself and restarts; <other disk>
(a second, foreign disk) stays unchanged. Its data is not encrypted (the spec installs plain), so the first start
does not check the TPM sealing.
FEHLT=1 with FERN: the spec cannot be carried out (installer-e2e.sh) – the reason, the log on the medium and the two
ways out (Ctrl+Alt+Del, Cancel) are checked instead of an installation.
ABSTURZ=1 with FERN: the installer is killed while it writes (service absturz of the test tree) – it opens again and
cancelling says that the target is partly written."""
import os, re, select, shutil, socket, subprocess, sys, tempfile, time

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
                # loses keys typed through the monitor (open point in docs/integration/installer-boot.md)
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
        self.vm.monitor(f"sendkey {key} {HOLD_MS}")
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


def install(medium, target, prefix, tpm):
    vm = Vm([(medium, "ahci"), (target, "nvme")], prefix + "-install.log", tpm)
    d = Driver(vm)
    try:
        if not vm.wait_for(REPORT, WAIT):
            return "the installer did not report (session not started)"
        vm.pump(3)
        latin = False
        typed_pin = False
        seen = set()
        for _ in range(60):
            r = last_report(vm)
            step, focus, nxt, _ = r
            seen.add(step)
            if step == "Account" and nxt.startswith("off"):
                if not latin:
                    vm.monitor(f"sendkey meta_l-spc {HOLD_MS}")  # Super+Space: the Latin layout for the names
                    vm.pump(TYPE_GAP)
                    latin = True
                for field, text in (("AccountField(0)", FULL), ("AccountField(1)", USER), ("Password(0)", PASSWORD), ("Password(1)", PASSWORD), ("AccountField(3)", SSH_KEY)):
                    if not d.focus(field):
                        return f"Tab does not reach {field}"
                    d.type(text)
                d.press("tab")
                # the last keys may still be on their way through the session
                end = time.time() + 15
                while last_report(vm)[2] != "on" and time.time() < end:
                    vm.pump(0.2)
                if last_report(vm)[2] != "on":
                    vm.monitor(f"screendump {prefix}-account.ppm")
                    vm.pump(2)
                    return "the account step stays blocked after typing name and password: " + last_report(vm)[2]
                continue
            if step in ("Disk", "Encryption") and nxt.startswith("off") and not typed_pin:
                # VS-1: always encrypted; with the TPM the device chip is preselected - its PIN twice
                for field in ("EncPass(0)", "EncPass(1)"):
                    if not d.focus(field):
                        return f"Tab does not reach {field} (the device chip's PIN)"
                    d.type(PIN)
                typed_pin = True
                d.press("tab")
                end = time.time() + 15
                while last_report(vm)[2] != "on" and time.time() < end:
                    vm.pump(0.2)
                if last_report(vm)[2] != "on":
                    return "the encryption step stays blocked after typing the PIN twice"
                continue
            if step == "Summary" and nxt.startswith("off"):
                if not d.focus("Confirm"):
                    return "Tab does not reach the erase confirmation"
                d.press("spc")
                if last_report(vm)[2] != "on":
                    return "the summary stays blocked after the confirmation"
                continue
            if step == "Install":
                break
            if nxt != "on":
                return f"Next is disabled on step {step}"
            if not d.focus("Next"):
                return f"Tab does not reach Next on step {step}"
            d.press("ret", settle=5)
            if step == "Summary":
                break
            # on a busy computer the next page takes longer than that; a second Enter would wait in the
            # queue and pass that page before it is drawn once (ComponentsTier, 23.12.2026)
            end = time.time() + 60
            while last_report(vm)[0] == step and time.time() < end:
                vm.pump(0.2)
        # step 8 with the component Assistant: the size of the model, then its source (installer-e2e.sh puts a
        # signed pack on a stick below /media)
        # every report counts, not only the ones the loop above looked at: with a key still on its way it can
        # press Next twice and pass a page between two looks
        seen |= {m.group(1).decode() for m in REPORT.finditer(vm.buf)}
        pages = {"ComponentsTier", "ComponentsSource"}
        if not pages <= seen:
            return "the assistant's pages were not shown: " + ", ".join(sorted(pages - seen))
        done = vm.wait_for(re.compile(rb"\[installer-ui\] installation (written|failed[^\n]*)"), WAIT)
        if not done:
            return "the installation did not end"
        if done.group(1) != b"written":
            return done.group(1).decode(errors="replace").strip()
        if re.search(rb"\[treiber\] .* -> virtio", vm.buf):
            return "a virtio device is present"
        # the last step: Restart ends every service in order and restarts the machine (init.power);
        # QEMU runs with -no-reboot, so the restart ends it
        if not vm.wait_for(re.compile(rb"\[installer-ui\] step=Done"), WAIT):
            return "no Done step after the installation"
        vm.pump(2)
        if not d.focus("Restart"):
            return "Tab does not reach Restart on the Done step"
        mark = len(vm.buf)
        vm.monitor(f"sendkey ret {HOLD_MS}")
        if not vm.wait_for(re.compile(rb"\[installer-ui\] restart requested"), 120, mark):
            return "Restart on the Done step did nothing"
        end = time.time() + WAIT
        while time.time() < end and vm.p.poll() is None:
            vm.pump(0.5)
        while vm.pump(0.1):
            pass
        refused = re.search(rb"\[installer-ui\] restart not possible[^\n]*", vm.buf[mark:])
        if refused:
            return refused.group(0).decode(errors="replace").strip()
        if vm.p.poll() is None:
            return "the machine did not restart after Restart"
        if not re.search(rb"halt Reboot", vm.buf[mark:]):
            return "the machine ended without the service manager's ordered restart"
        return None
    finally:
        vm.end()


def remote(medium, target, other, prefix, tpm):
    """FERN: nothing typed – the installer finds the spec on the medium, installs and restarts."""
    before = sha(other)
    # G1: the disks as on the test device - the other system's disk first, the medium a USB stick
    disks = [(other, "nvme"), (target, "nvme"), (medium, "usb")] if G1 else [(medium, "ahci"), (target, "nvme"), (other, "nvme")]
    vm = Vm(disks, prefix + "-install.log", tpm)
    try:
        done = vm.wait_for(re.compile(rb"\[installer-ui\] remote: (installed[^\n]*|failed[^\n]*)"), WAIT)
        if not done:
            return "the installer did not install from the spec on the medium"
        if not done.group(1).startswith(b"installed"):
            return done.group(1).decode(errors="replace").strip()
        if not vm.wait_for(re.compile(rb"\[installer-ui\] restart requested"), 120):
            return "no restart after the remote installation"
        end = time.time() + WAIT
        while time.time() < end and vm.p.poll() is None:
            vm.pump(0.5)
        if vm.p.poll() is None:
            return "the machine did not restart after the remote installation"
        if not re.search(rb"halt Reboot", vm.buf):
            return "the machine ended without the service manager's ordered restart"
    finally:
        vm.end()
    if sha(other) != before:
        return "the other disk was changed"
    text = fern_log(medium)
    if "\ninstalled: " not in text or "\nwriting\n" not in text:
        return "ultar-fern.log on the medium does not tell of the installation: " + repr(text[-300:])
    return spec_left(medium)


def fern_log(medium):
    """ultar-fern.log on the medium's first partition, without the spaces it is filled up with."""
    first = 0
    with open(medium, "rb") as f:
        f.seek(1024)
        first = int.from_bytes(f.read(128)[32:40], "little")
    r = subprocess.run(["mtype", "-i", f"{medium}@@{first * 512}", "::/ultar-fern.log"], capture_output=True)
    return "\n".join(x.rstrip() for x in r.stdout.decode(errors="replace").splitlines() if x.strip()) + "\n"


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


def click_cancel(vm):
    """Moves the relative mouse into the lower right corner of the 1280x800 screen, up to the footer of the installer's
    window (768x496 in the middle: 32 above its lower edge) and left along it, clicking, until the dialog is open
    (Arabic: the steps are on the right, Cancel is the first button left of them)."""
    for _ in range(24):
        vm.kombi.mouse(127, 127)
    for _ in range(46):
        vm.kombi.mouse(0, -4)
    for _ in range(120):
        for _ in range(2):
            vm.kombi.mouse(-5, 0)
        vm.kombi.mouse(0, 0, 1)
        vm.kombi.mouse(0, 0, 0)
        vm.rest(0.7)
        if last_report(vm)[1].startswith("Cancel"):
            vm.rest(1)
            return last_report(vm)[1] in ("CancelNo", "CancelYes")
    return False


def cancel_by_kombi(vm):
    """Cancel with mouse and keys of the combined device (one interface, report ids): click it, then Tab, Enter."""
    if not click_cancel(vm):
        return "the mouse of the combined device does not reach Cancel"
    for _ in range(6):
        if last_report(vm)[1] == "CancelYes":
            vm.kombi.key([0x28])  # Enter
            return None
        vm.kombi.key([0x2B])  # Tab
        vm.rest(1)
    return "the keys of the combined device do not reach the dialog's Cancel"


def crashed(medium, target, other, prefix, tpm):
    """ABSTURZ: killed while writing, started again, cancelled."""
    before = sha(other)
    disks = [(other, "nvme"), (target, "nvme"), (medium, "usb")]
    vm = Vm(disks, prefix + "-install.log", tpm, kombi=True)
    try:
        killed = vm.wait_for(re.compile(rb"\[absturz\] killed"), WAIT)
        if not killed or not re.search(rb"remote: writing\r?\n", vm.buf):
            return "the installer was not killed while writing"
        if re.search(rb"remote: installed", vm.buf):
            return "the installation was finished before the kill"
        if not vm.wait_for(REPORT, WAIT, killed.end()):
            return "the installer did not open again after the crash"
        vm.rest(3)
        mark = len(vm.buf)
        err = cancel_by_kombi(vm) or ends_in_order(vm, mark)
        if err:
            return err
        said = re.search(rb"\[installer-ui\] cancelled \(([^)]*)\)", vm.buf[mark:])
        if not said or said.group(1) != b"the target disk is partly written":
            return f"cancelled after a crash while writing, but it says: {said and said.group(1)}"
    finally:
        vm.end()
    return None if sha(other) == before else "the other disk was changed"


def refused(medium, target, other, prefix, tpm):
    """FEHLT: nothing is installed, the person learns why and gets out of the installer twice."""
    before = sha(other), sha(target)
    disks = [(other, "nvme"), (target, "nvme"), (medium, "usb")] if G1 else [(medium, "ahci"), (target, "nvme"), (other, "nvme")]
    for log, reason, way in (("install", "no offered disk holds", "Ctrl+Alt+Del"), ("again", "password missing", "Cancel")):
        vm = Vm(disks, f"{prefix}-{log}.log", tpm, kombi=way == "Cancel")
        d = Driver(vm)
        try:
            failed = vm.wait_for(re.compile(rb"\[installer-ui\] remote: failed: ([^\n]*)\n"), WAIT)
            if not failed or reason.encode() not in failed.group(1):
                return f"{way}: not the expected reason: {failed and failed.group(1)}"
            if not vm.wait_for(REPORT, WAIT):
                return "the graphical installer did not open after the failure"
            vm.rest(5)
            vm.monitor(f"screendump {prefix}-{log}.ppm")
            mark = len(vm.buf)
            if way == "Cancel":
                err = cancel_by_kombi(vm)
                if err:
                    return err
            else:
                vm.monitor(f"sendkey ctrl-alt-delete {HOLD_MS}")
            err = ends_in_order(vm, mark)
            if err:
                return f"{way}: {err}"
            if way == "Cancel" and b"cancelled (nothing written)" not in vm.buf[mark:]:
                return "cancelled without writing, but it does not say so"
        finally:
            vm.end()
        text = fern_log(medium)
        if reason not in text:
            return f"ultar-fern.log does not give the reason ({reason}): {text[-300:]!r}"
    if text.count("--- start") != 2:
        return "ultar-fern.log does not hold both starts"
    if (sha(other), sha(target)) != before:
        return "a disk was changed"
    with open(medium, "rb") as f:
        return "the password of the spec is still on the medium (N-16)" if PASSWORD.encode() in f.read() else None


def spec_left(medium):
    """Register N-16: the password of the spec is gone from the medium (anywhere on it), its line is a comment of the
    same length and the rest of the spec is still there. The value is never printed."""
    with open(medium, "rb") as f:
        data = f.read()
    if PASSWORD.encode() in data:
        return "the password of the spec is still on the medium (N-16)"
    at = data.find(b"require = ultar-data\nuser = anas\n")
    if at < 0 or b"\n#" + b" " * (len("password = " + PASSWORD) - 1) + b"\n" not in data[at:at + 512]:
        return "the spec on the medium was not blackened in place (N-16)"
    return None


def sha(path):
    import hashlib
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def first_start(target, prefix, tpm):
    vm = Vm([(target, "nvme")], prefix + "-first.log", tpm)
    try:
        created = vm.wait_for(re.compile(rb"\[firstboot\] account (\S+) created"), WAIT)
        listed = vm.wait_for(re.compile(rb"\[firstboot\] account " + re.escape(USER.encode()) + rb"\r?\n"), WAIT)
        settings = re.search(rb"\[firstboot\] settings stored=(\d+) kept=\d+ refused=\[([^\]]*)\] damaged=\[([^\]]*)\] selection=(\w+) ssh_key=(\w+)", vm.buf)
        slot = re.search(rb"\[boot\] slot ([ab])", vm.buf)
        problems = []
        if not created or created.group(1).decode() != USER:
            problems.append("no account created at the first start")
        if not listed:
            problems.append(f"the account {USER} is not in the account file")
        if not settings:
            problems.append("the first start did not report the settings")
        elif int(settings.group(1)) < SETTINGS_STORED or settings.group(2) or settings.group(3) or settings.group(4) != b"true":
            problems.append("settings not applied: " + settings.group(0).decode(errors="replace"))
        elif settings.group(5) != b"Added" and not G1:
            problems.append("the SSH key of the installer was not added: " + settings.group(0).decode(errors="replace"))
        elif os.environ.get("FERN") and not G1 and not re.search(rb"\[firstboot\] settings .*ssh_on=true", vm.buf):
            problems.append("the remote installation's ssh = on did not switch the developer access on")
        if os.environ.get("FERN") and not G1:
            pass  # the spec installs plain data: nothing sealed
        elif not re.search(rb"data key sealed in the TPM", vm.buf):
            problems.append("the loader did not seal the data key in the TPM")
        elif not re.search(rb"\[crypt\] ultar-data opened with the key sealed in the TPM", vm.buf):
            problems.append("the kernel did not open the encrypted data with the TPM-sealed key")
        if not slot:
            problems.append("not started by the A/B loader from a slot")
        # the system the installer copied carries its signed verity area: slot A is mounted verified
        elif not re.search(rb"\[verity\] Slot a geprueft", vm.buf):
            problems.append("slot A not mounted verified (verity)")
        if re.search(rb"kernel panic|PANIK", vm.buf, re.I):
            problems.append("kernel panic")
        return "; ".join(problems) or None
    finally:
        vm.end()


def main():
    medium, target, prefix = sys.argv[1:4]
    if not shutil.which("swtpm"):
        print("INSTALLER-E2E: FEHLER (swtpm missing: the machine needs a TPM, VS-1)")
        return 1
    tpm = tempfile.mkdtemp(prefix="ultar-inst-tpm-")
    t0 = time.time()
    fern = os.environ.get("FERN")
    if fern and os.environ.get("ABSTURZ") == "1":
        err = crashed(medium, target, fern, prefix, tpm)
        print(f"INSTALLER-E2E: FEHLER ({err})" if err else f"INSTALLER-E2E: OK (killed while writing: started again, Cancel "
              f"says the target is partly written, {time.time() - t0:.0f} s)")
        return 1 if err else 0
    if fern and os.environ.get("FEHLT") == "1":
        err = refused(medium, target, fern, prefix, tpm)
        print(f"INSTALLER-E2E: FEHLER ({err})" if err else f"INSTALLER-E2E: OK (refused spec: reason on console and medium, "
              f"Ctrl+Alt+Del and Cancel restart, disks unchanged, {time.time() - t0:.0f} s)")
        return 1 if err else 0
    err = remote(medium, target, fern, prefix, tpm) if fern else install(medium, target, prefix, tpm)
    if err:
        print(f"INSTALLER-E2E: FEHLER (installation: {err}; log {prefix}-install.log)")
        return 1
    t1 = time.time()
    err = first_start(target, prefix, tpm)
    if err:
        print(f"INSTALLER-E2E: FEHLER (first start of the installed disk: {err}; log {prefix}-first.log)")
        return 1
    how = "remotely from the spec on the medium" if fern else "through the graphical installer"
    print(f"INSTALLER-E2E: OK (installed {how} in {t1 - t0:.0f} s, "
          f"first start from the installed disk alone with the account {USER}, {time.time() - t1:.0f} s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
