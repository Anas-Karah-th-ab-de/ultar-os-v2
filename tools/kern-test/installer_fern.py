"""Remote installations that must not (or not wholly) happen (installer-e2e.py: FEHLT, ABSTURZ, UNTER)."""
import re

import tpmnv
from installer_vm import Driver, G1, HOLD_MS, PASSWORD, REPORT, Vm, WAIT, ends_in_order, fern_log, last_report, sha


def below_floor(medium, target, other, prefix, tpm):
    """UNTER: a medium the installed loader would refuse is refused before the disk is erased."""
    with tpmnv.Tpm(tpm) as t:
        t.provision(2)
        if (t.floor() or {}).get("floor") != 2:
            return "the TPM's floor was not set up"
    before = sha(other), sha(target)
    vm = Vm([(other, "nvme"), (target, "nvme"), (medium, "usb")], prefix + "-install.log", tpm)
    d = Driver(vm)
    try:
        ended = vm.wait_for(re.compile(rb"remote: (failed: [^\n]*|writing)\r?\n"), WAIT)
        if not ended or b"installer.repair.older" not in ended.group(1):
            return f"the remote installation did not refuse the older medium: {ended and ended.group(1)}"
        if not re.search(rb"remote: rollback floor of this machine: 2\r?\n", vm.buf):
            return "the floor is not in the report"
        if not vm.wait_for(REPORT, WAIT):
            return "the graphical installer did not open"
        vm.rest(3)
        for _ in range(20):
            step, _, nxt, _ = last_report(vm)
            if step == "Disk":
                break
            if nxt != "on" or not d.focus("Next"):
                return f"no way on from step {step} ({nxt})"
            d.press("ret", settle=5)
            vm.rest(1)
        if last_report(vm)[2] != "off:installer.repair.older":
            return f"the disk step does not refuse the older medium: {last_report(vm)}"
    finally:
        vm.end()
    return None if (sha(other), sha(target)) == before else "a disk was changed"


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
