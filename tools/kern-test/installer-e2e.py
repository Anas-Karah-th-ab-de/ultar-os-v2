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
cancelling says that the target is partly written.
UNTER=1 with FERN: the TPM's rollback floor is 2, the medium's version 1 – refused before writing, remotely and on the
disk step."""
import os, re, shutil, sys, tempfile, time

from installer_fern import below_floor, crashed, refused
from installer_vm import Driver, FULL, G1, HOLD_MS, PASSWORD, PIN, REPORT, SETTINGS_STORED, SSH_KEY, TYPE_GAP, USER, Vm, WAIT, fern_log, last_report, sha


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
            # queue and pass that page before it is drawn once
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
            return ("the assistant's pages were not shown (no size page: the installer found no pack it trusts): "
                    + ", ".join(sorted(pages - seen)))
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
    if fern and os.environ.get("UNTER") == "1":
        err = below_floor(medium, target, fern, prefix, tpm)
        print(f"INSTALLER-E2E: FEHLER ({err})" if err else f"INSTALLER-E2E: OK (medium below the rollback floor refused remotely "
              f"and on the disk step, disks unchanged, {time.time() - t0:.0f} s)")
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
