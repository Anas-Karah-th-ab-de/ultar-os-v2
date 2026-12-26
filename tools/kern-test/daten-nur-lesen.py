#!/usr/bin/env python3
"""The installed system when nothing can be stored on its data partition (daten-nur-lesen.sh).
   daten-nur-lesen.py <disk.vmdk> <work dir> <prefix of the logs and screenshots>     (PASSWORD_FILE: the account's)
The disk of the private image (tools/vm/make-vmware.sh): the A/B start, every shipped service, driven through emulated
devices only (tools/vm/vmware-input.py).
1. As it is: the person signs in for the first time – now there is something on /data.
2. For each harm of ext4_schaden.py that leaves the files readable: the same start with that /data. The kernel mounts it
   read-only, the session comes to its lock screen, the person signs in with the password as before, the message that
   nothing can be saved is on the desktop, the Files app opens, every service stays – none is refused or falls because it
   cannot write –, and not one byte of the data partition was written.
3. Without a file system on it: the system comes to its sign-in all the same, which says that the accounts cannot be read.
   Only the device mesh stays away, for want of its key, and no app can be stored; and not one byte was written.
Verdict line: DATEN-NUR-LESEN: ALLES OK."""
import importlib.util
import json
import os
import re
import subprocess
import sys

import ext4_schaden
from qemu_konsole import Checks

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
VM_TOOLS = os.path.join(ROOT, "tools", "vm")


def tool(name, file):
    spec = importlib.util.spec_from_file_location(name, os.path.join(VM_TOOLS, file))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


os.environ.setdefault("WAIT", "240")  # seconds until every service was started (with KVM about 20)
drive = tool("drive", "vmware-input.py")
steps = tool("steps", "vmware_input_gate.py")
screen_text = tool("screen_text", "screen_text.py")
DISK, WORK, PREFIX = sys.argv[1:4]
check = Checks()
HARMS = [("feature", "an unknown feature", ext4_schaden.unknown_feature),
         ("journal", "a damaged journal", ext4_schaden.damaged_journal)]


def catalogue(key):
    """A text of the desktop in Arabic, the language of the image."""
    with open(os.path.join(ROOT, "platform", "ultar-desktop", "locales", "ar.ftl"), encoding="utf-8") as f:
        return re.search(rf"^{re.escape(key)} = (.+)$", f.read(), re.M).group(1)


def data_partition(disk):
    """First byte and length of the data partition of the raw `disk`."""
    said = subprocess.run([sys.executable, os.path.join(VM_TOOLS, "vmware-vm.py"), "part", disk, "ultar-data"],
                          capture_output=True, text=True, check=True).stdout.split()
    return int(said[0]) * 512, int(said[1]) * 512


def off(vm):
    """The machine is switched off at once: nothing is written any more."""
    vm.command("stop")
    vm.p.kill()
    vm.p.wait()


def written(vm, at, size):
    """How many bytes of the region the machine wrote (into its layer over the disk)."""
    said = subprocess.run(["qemu-img", "map", "--output=json", vm.overlay], capture_output=True, text=True, check=True).stdout
    own = [(m["start"], m["start"] + m["length"]) for m in json.loads(said) if m["depth"] == 0 and m["present"]]
    return sum(max(0, min(b, at + size) - max(a, at)) for a, b in own)


def session(vm, what):
    """From the start to the desktop of the person."""
    if not check(f"{what}: every service was started", drive.boot(vm) is None):
        return False
    ok, s = drive.wait_for(vm, "sperre", lambda x: drive.locked(x.facts()) and x.facts()["mark"] >= 20, 120)
    if not check(f"{what}: the lock screen", ok, str(s.facts())):
        return False
    steps.sign_in(vm)
    vm.type(drive.password())
    vm.key("ret")
    ok, s = drive.wait_for(vm, "schreibtisch", lambda x: drive.desktop(x.facts()), 60)
    return check(f"{what}: the password opens the desktop", ok, str(s.facts()))


def stands(wanted, read):
    """Whether the words of `wanted` stand in a row in what was recognised; one letter too many at a word is forgiven."""
    want, seen = re.findall(r"\w+", screen_text.norm(wanted)), re.findall(r"\w+", read)
    return any(all(w in s for w, s in zip(want, seen[i:])) for i in range(len(seen) - len(want) + 1))


def reads(vm, shot, key, right, bottom, seconds):
    """Whether the text `key` comes to stand in that part of the screen, from the upper left; and what stood there last."""
    read = [""]

    def shown(s):
        read[0] = screen_text.text(f"{vm.prefix}-{shot}.png", (0, 0, int(s.w * right), int(s.h * bottom)))
        return stands(catalogue(key), read[0])

    return drive.wait_for(vm, shot, shown, seconds)[0], read[0][:200]


def told(vm, what):
    """The message, at the upper left of an Arabic screen; it stays until the person closes it."""
    check(f"{what}: the person is told", *reads(vm, "meldung", "volumed.only_read.title", 1 / 2, 1 / 3, 40))


def files_app(vm, what):
    """The Files app opens: with it the person can copy what is theirs to another drive."""
    before = vm.shot("vor-dateien")
    pos = steps.bar_positions(before)
    if check(f"{what}: the bar", pos is not None):
        vm.click(*pos["files"])
        check(f"{what}: Files opens", steps.app_window(vm, "dateien", before))


def services(vm):
    """What ultar-init said about services that did not stay: refused, failed, ended with another code than 0. Not a
    one-time step that was repeated and then ended well: the launcher calls itself ready a moment before the bus knows it,
    and an `app-*` step that asks in between runs again."""
    lines = [l.decode("utf-8", "replace") for l in re.findall(rb"\[ultar-init[^\]]*\] ([^\r\n]*)", vm.buf)]
    done = {l.split()[1] for l in lines if re.match(r"exit \S+ pid=\d+ code=0 .*one-time step done", l)}
    return [l for l in lines if re.match(r"exit (\S+) pid=\d+ (?!code=0 )|(refused|failed|gave|output) ", l)
            and l.split()[1].rstrip(":") not in done]


def used_disk(to):
    """The disk after the first sign-in."""
    vm = drive.Vm(DISK, "vmdk", f"{PREFIX}-heil")
    try:
        if not session(vm, "whole"):
            return False
        vm.pump(12)
        check("whole: every service stays", not services(vm), "; ".join(services(vm))[:600])
        off(vm)
        subprocess.run(["qemu-img", "convert", "-O", "raw", vm.overlay, to], check=True)
        return True
    finally:
        vm.end()


def harmed(disk, short, what, harm):
    at, size = data_partition(disk)
    harm(disk, at)
    vm = drive.Vm(disk, "raw", f"{PREFIX}-{short}")
    try:
        if session(vm, what):
            told(vm, what)
            files_app(vm, what)
            vm.pump(5)
        check(f"{what}: the kernel mounts /data read-only", b"/data (nur lesen)" in vm.buf)
        check(f"{what}: every service stays", not services(vm), "; ".join(services(vm))[:600])
        off(vm)
        n = written(vm, at, size)
        check(f"{what}: nothing was written to the data partition", n == 0, f"{n} bytes")
    finally:
        vm.end()


def unreadable(disk):
    what = "no file system"
    at, size = data_partition(disk)
    ext4_schaden.no_superblock(disk, at)
    vm = drive.Vm(disk, "raw", f"{PREFIX}-superblock")
    try:
        check(f"{what}: the start comes to its end", drive.boot(vm) is None)
        ok, s = drive.wait_for(vm, "sperre", lambda x: drive.locked(x.facts()) and x.facts()["mark"] >= 20, 60)
        if check(f"{what}: the lock screen", ok, str(s.facts())):
            steps.sign_in(vm)
            check(f"{what}: the sign-in says why nobody can", *reads(vm, "anmeldung", "lock.error.unavailable", 1, 1, 40))
        check(f"{what}: the kernel says it", "Datenpartition ohne lesbares Dateisystem".encode() in vm.buf)
        fell = [line for line in services(vm) if not re.match(r"\S+ (mesh|app-\S+)", line)]
        check(f"{what}: every service stays but the device mesh and the steps that store an app", not fell, "; ".join(fell)[:600])
        off(vm)
        n = written(vm, at, size)
        check(f"{what}: nothing was written to the data partition", n == 0, f"{n} bytes")
    finally:
        vm.end()


used = f"{WORK}/benutzt.raw"
if used_disk(used):
    for name, words, harm in HARMS:
        copy = f"{WORK}/{name}.raw"
        subprocess.run(["cp", "--sparse=always", used, copy], check=True)
        harmed(copy, name, words, harm)
        os.remove(copy)
    unreadable(used)
print("DATEN-NUR-LESEN: " + ("FEHLER" if check.failed else "ALLES OK"))
sys.exit(1 if check.failed else 0)
