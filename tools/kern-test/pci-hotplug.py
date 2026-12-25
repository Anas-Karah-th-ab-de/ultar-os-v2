#!/usr/bin/env python3
"""Devices that come, go and fail while the system runs (pci-hotplug.sh, OFFEN-PLAN 3.20, 7.18).
   pci-hotplug.py <esp.img> <work dir> <log dir> [stecken] [prozess] [freigabe] [fehler] [stumm] [ton]"""
import math
import os
import re
import struct
import sys
import time
import uuid
from qemu_konsole import PROMPT, Checks, Gone, Vm

IMG, WORK, OUT = sys.argv[1:4]
SECTORS = 65536
NATIVE = ["-global", "ICH9-LPC.acpi-pci-hotplug-with-bridge-support=off"]
BOOT = ["virtio-blk-pci,drive=b,disable-legacy=on,iommu_platform=on"]
check = Checks()


def port(n, more=""):
    return ["-device", f"pcie-root-port,id=rp{n},chassis={n},slot={n}{more}"]


def numbered(name):
    """A disk whose sectors carry their number."""
    with open(f"{WORK}/{name}.img", "wb") as f:
        f.write(b"".join(n.to_bytes(4, "big") * 128 for n in range(SECTORS)))
    return ["-drive", f"if=none,id={name},format=raw,file={WORK}/{name}.img"]


def fat16(name):
    """A disk with an empty FAT16 (32 MiB, clusters of 2 KiB), written here byte by byte."""
    total, per, res, root = SECTORS, 4, 1, 512
    size = 64
    boot = bytearray(512)
    boot[0:11] = b"\xeb\x3c\x90ULTAR   "
    boot[11:24] = struct.pack("<HBHBHHBH", 512, per, res, 2, root, 0, 0xF8, size)
    boot[24:36] = struct.pack("<HHII", 63, 255, 0, total)
    boot[36:62] = struct.pack("<BBBI", 0x80, 0, 0x29, 0x24122026) + b"STECKPLATZ " + b"FAT16   "
    boot[510:512] = b"\x55\xaa"
    with open(f"{WORK}/{name}.img", "wb") as f:
        f.truncate(total * 512)
        f.write(boot)
        for i in range(2):
            f.seek((res + i * size) * 512)
            f.write(b"\xf8\xff\xff\xff")
    return ["-drive", f"if=none,id={name},format=raw,file={WORK}/{name}.img"]


def fat16_file(name, wanted):
    """The content of the short-named file `wanted` (8+3, padded) in the root of that disk; None: not there."""
    raw = open(f"{WORK}/{name}.img", "rb").read()
    root = (1 + 2 * 64) * 512
    for at in range(root, root + 512 * 32, 32):
        e = raw[at:at + 32]
        if e[:11] == wanted and e[11] & 0x08 == 0:
            first, size = struct.unpack("<H", e[26:28])[0], struct.unpack("<I", e[28:32])[0]
            return raw[root + 512 * 32 + (first - 2) * 2048:][:size]
    return None


def read(vm, disk, sector):
    out = vm.run(f"lesen {disk} {sector}") or ""
    return sector.to_bytes(4, "big").hex() in re.sub(r"[^0-9a-f]", "", out.split("\n", 1)[-1].lower())


def pings(vm):
    """The router answers (the console says „keine Antwort von“ when it does not)."""
    return bool(re.search(r"(?m)^Antwort von 10\.0\.2\.2 in \d+ ms", vm.run("ping 10.0.2.2") or ""))


def reaches(vm, seconds=10):
    """The same within a while: a card that was just set up has its link a moment later (at once under KVM)."""
    end = time.time() + seconds
    while not (good := pings(vm)) and time.time() < end:
        vm.read(0.5)
    return good


def disks(vm):
    return {name: int(number) for number, name in re.findall(r"(?m)^(\d+): (\S+?):? ", vm.run("platten") or "")}


def slots(vm):
    return dict(re.findall(r"steckplatz (\d+) (\S+)", vm.run("zeige /proc/ultar/pcie") or ""))


def wait(vm, text, seconds=20, start=None):
    return vm.read(seconds, re.compile(re.escape(text.encode())), start)


def plug(vm, dev, slot, name="d1", state="bound", seconds=20):
    """Puts `dev` into slot `slot`; whether the kernel added it in `state`."""
    start = len(vm.all)
    vm.monitor(f"device_add {dev},bus=rp{slot},id={name}")
    good = vm.read(seconds, re.compile(rb"\[devices\] \S+ added \(%s\)" % state.encode()), start)
    vm.read(0.5)
    return good


def pull(vm, slot, seconds=15):
    """Slot `slot` loses its device without a word; whether the kernel let go of it."""
    start = len(vm.all)
    vm.run(f"testfehler steckplatz {slot}", 10)
    gone = vm.read(seconds, re.compile(rb"\[devices\] \S+ removed"), start)
    vm.read(0.7)
    return gone


def stand(vm):
    m = re.search(r"stand: frei (\d+) KiB, vektoren (\d+), griffe (\d+), prozesse (\d+), fehlfreigaben (\d+)", vm.run("testfehler stand") or "")
    return tuple(map(int, m.groups())) if m else None


def ticks(vm):
    """Timer ticks of core 0 so far."""
    m = re.search(r"(?m)^cpu0 ([\d ]+)", vm.run("zeige /proc/stat") or "")
    return sum(map(int, m.group(1).split())) if m else -1


def clean(vm, name):
    # (interrupts left off on core 0: its timer stands still, two minutes later the hardware watchdog restarts the machine)
    before = ticks(vm)
    vm.read(1)
    after = ticks(vm)
    check(f"{name}: the timer of core 0 runs", 0 <= before < after, f"{before} -> {after}")
    check(f"{name}: no DMA fault", not re.search(rb"\[iommu\] fault \d+: device", vm.all))
    check(f"{name}: no kernel stop", not re.search(rb"kernel panic|PANIK|AUSNAHME", vm.all))


def begin(name, devices, **kw):
    vm = Vm(IMG, WORK, NATIVE + devices, boot=BOOT, **kw)
    if not check(f"{name}: the kernel starts", vm.read(120, PROMPT, 0)):
        vm.end(f"{OUT}/{name}.log")
        return None
    return vm


def rounds(vm, dev, slot, n, what):
    """`dev` put in and pulled `n` times: what stays behind (after the first round, whose tables are kept)."""
    plug(vm, dev, slot)
    pull(vm, slot)
    vm.run("zeige /proc/ultar/pcie")
    a, good = stand(vm), 0
    for _ in range(n):
        good += plug(vm, dev, slot) and pull(vm, slot)
    b = stand(vm)
    check(f"{what}: put in and pulled {n} times", good == n, f"{good} of {n}")
    check(f"{what}: nothing stays behind", bool(a and b) and a[0] - b[0] <= 24 * n and a[1:] == b[1:], f"{a} -> {b}")


def stecken():
    devs = port(1) + port(2) + port(3, ",bus-reserve=4,mem-reserve=16M") + numbered("h1") + fat16("h2") + ["-netdev", "user,id=n1"]
    vm = begin("stecken", devs)
    if vm is None:
        return
    try:
        check("three empty slots, reported by interrupt", slots(vm) == {"1": "leer", "2": "leer", "3": "leer"} and vm.all.count(b"meldung per unterbrechung") == 3, str(slots(vm)))
        check("a drive put in is set up and bound", plug(vm, "nvme,drive=h1,serial=eins", 1))
        d = disks(vm)
        check("the drive has the name of one that can be taken out", "ext0" in d, str(d))
        check("the drive reads", "ext0" in d and all(read(vm, d["ext0"], n) for n in (0, 7, 5000, 65535)))
        check("the slot is taken", slots(vm).get("1") == "belegt")
        # the button: five seconds, then the drive leaves in order
        start = len(vm.all)
        vm.monitor("device_del d1")
        check("the button is announced", wait(vm, "taste gedrueckt", 5, start))
        check("the drive leaves after five seconds", wait(vm, "ausgeschaltet, kann entnommen werden", 12, start))
        vm.read(1.5)
        check("the slot is empty, the drive gone", slots(vm).get("1") == "leer" and not read(vm, d.get("ext0", 0), 7))
        rounds(vm, "nvme,drive=h1,serial=eins", 1, 8, "drive")
        # a file system on a drive that is put in: mounted, written, let go of in order
        check("a drive with a file system is put in", plug(vm, "nvme,drive=h2,serial=zwei", 2) and wait(vm, "als /media/ext0-0", 15, 0))
        vm.run('/bin/busybox sh -c "echo im steckplatz > /media/ext0-0/NOTIZ.TXT"')
        start = len(vm.all)
        vm.monitor("device_del d1")
        check("it is written out and leaves", wait(vm, "ausgeschaltet, kann entnommen werden", 15, start) and b"/media/ext0-0: ausgehaengt" in vm.all[start:])
        vm.read(1)
        check("the file is on the drive", fat16_file("h2", b"NOTIZ   TXT") == b"im steckplatz\n", str(fat16_file("h2", b"NOTIZ   TXT")))
        # pulled with the file system mounted: the mount goes, the kernel goes on
        plug(vm, "nvme,drive=h2,serial=zwei", 2)
        vm.read(1.5)
        start = len(vm.all)
        check("pulled with its file system mounted", pull(vm, 2) and wait(vm, "datentraeger abgezogen", 10, start))
        # a network card: driven, pulled, back under the same name with its address
        for card in ("e1000e", "virtio-net-pci,disable-legacy=on,iommu_platform=on"):
            kind = card.split(",")[0]
            check(f"{kind}: put in and bound", plug(vm, f"{card},netdev=n1", 2))
            if kind == "e1000e":
                vm.run("ipfest 10.0.2.15/24 10.0.2.2")
            check(f"{kind}: reaches the network", reaches(vm))
            name = re.search(r"eth\d+", vm.run("/bin/busybox ls /sys/class/net") or "")
            check(f"{kind}: is eth0", bool(name) and name.group(0) == "eth0")
            check(f"{kind}: pulled", pull(vm, 2))
        rounds(vm, "e1000e,netdev=n1", 2, 4, "network card")
        # a USB controller with what is behind it
        start = len(vm.all)
        check("a USB controller is put in", plug(vm, "qemu-xhci", 1))
        vm.monitor("device_add usb-kbd,bus=d1.0,id=k1")
        check("a keyboard behind it is found", wait(vm, "device attached (Tastatur", 5, start))
        check("the USB controller is pulled with it", pull(vm, 1))
        clean(vm, "stecken")
    finally:
        vm.end(f"{OUT}/stecken.log")
    bruecke()


def bruecke():
    """A bridge with a card behind it, put in as one (without the IOMMU: QEMU gives a card behind a conventional bridge the
    requester id of the bridge, which no context entry can tell apart)."""
    vm = begin("bruecke", port(3, ",bus-reserve=4,mem-reserve=16M,io-reserve=4K") + ["-netdev", "user,id=n1"], iommu=None)
    if vm is None:
        return
    try:
        start = len(vm.all)
        vm.monitor("stop", "device_add pcie-pci-bridge,id=br,bus=rp3", "device_add e1000,id=c1,bus=br,addr=1,netdev=n1", "cont")
        check("a bridge and the card behind it are found", vm.read(20, re.compile(rb"\[devices\] \S+ added \(bound\)[\s\S]*\[devices\] \S+ added \(bound\)"), start))
        vm.run("ipfest 10.0.2.15/24 10.0.2.2")
        check("the card behind the bridge reaches the network", reaches(vm))
        check("both are pulled", pull(vm, 3) and vm.all[start:].count(b" removed") == 2)
        clean(vm, "bruecke")
    finally:
        vm.end(f"{OUT}/bruecke.log")


def prozess():
    """The same with a card whose driver is a process: it ends when its card leaves, and the slot is free again."""
    vm = begin("prozess", port(1) + ["-netdev", "user,id=n1"], machine="q35,kernel-irqchip=split", iommu="intel-iommu,intremap=on,eim=off,caching-mode=on")
    if vm is None:
        return
    try:
        for how in ("button", "pulled"):
            check(f"process, {how}: the card is left to a driver process", plug(vm, "e1000e,netdev=n1", 1))
            vm.run("treiberprozess /bin/ultar-netztreiber 8086:fffc -- --e1000")
            check(f"process, {how}: the driver is ready", "NETZPROZ-WARTE: ALLES OK" in (vm.run("/bin/netzproz warte 8086:fffc", 40) or ""))
            vm.run("ipfest 10.0.2.15/24 10.0.2.2")
            check(f"process, {how}: reaches the network", reaches(vm))
            start = len(vm.all)
            if how == "button":
                vm.monitor("device_del d1")
                good = wait(vm, "ausgeschaltet, kann entnommen werden", 20, start)
            else:
                good = pull(vm, 1)
            vm.read(1.5)
            check(f"process, {how}: the driver ends and the card leaves", good and b"geraet geht an den kern zurueck" in vm.all[start:] and b"freigegeben" in vm.all[start:])
            check(f"process, {how}: the slot is empty", slots(vm).get("1") == "leer")
        held = re.search(r"griffe (\d+)", vm.run("testfehler stand") or "")
        check("process: no handle stays", bool(held) and held.group(1) == "0")
        clean(vm, "prozess")
    finally:
        vm.end(f"{OUT}/prozess.log")


def aml(op, body):
    """A block of AML with its length in front."""
    n = len(body)
    size = bytes([n + 1]) if n < 0x3f else bytes([0x40 | (n + 2) & 0xF, n + 2 >> 4])
    return op + size + body


def outside(dev):
    """A table that calls the port at device `dev` of the first bus one people plug into from outside, as a machine with
    USB4 does (_DSD of its root port)."""
    def package(*items):
        return aml(b"\x12", bytes([len(items)]) + b"".join(items))
    group = uuid.UUID("efcc06cc-73ac-4bc3-bff0-76143807c389").bytes_le
    says = package(package(b"\x0dExternalFacingPort\0", b"\x01"), package(b"\x0dUID\0", b"\x00"))
    dsd = b"\x08_DSD" + package(aml(b"\x11", b"\x0a\x10" + group), says)
    adr = b"\x08_ADR\x0c" + (dev << 16).to_bytes(4, "little")
    with open(f"{WORK}/aussen.aml", "wb") as f:
        f.write(aml(b"\x10", b"\\\x2e_SB_PCI0" + aml(b"\x5b\x82", b"TRP0" + adr + dsd)))
    return ["-acpitable", f"sig=SSDT,rev=2,oem_id=ULTAR,oem_table_id=AUSSEN,data={WORK}/aussen.aml"]


CONTROL = "/sys/kernel/ultar/usb4"


def consent(vm, line):
    """Writes `line` where the device service writes a person's answer; whether the kernel took it."""
    return "error" not in (vm.run(f'/bin/busybox sh -c "echo {line} > {CONTROL}"') or "error")


def says(vm, line):
    return line in re.sub(r" *\r?\n", "\n", vm.run(f"/bin/busybox cat {CONTROL}") or "").split("\n")


def passes(vm, dev):
    """Bus mastering of the port at `dev`: whether what is behind it reaches memory (read past the kernel)."""
    ecam = int(re.search(rb"ECAM bei (0x[0-9a-f]+)", vm.all).group(1), 16)
    said = vm.monitor(f"xp /1hx {ecam + (dev << 15) + 4:#x}", answer=0.5)
    return bool(int(re.findall(r": (0x[0-9a-f]+)", said)[-1], 16) & 4)


def freigabe():
    """A port to the outside (USB4 docks): nothing behind it is used before somebody said yes, neither what the firmware
    found there nor what is plugged in; a yes ends with the device, and is not taken back under an open file."""
    at, card, disk = 0x15, "e1000e,netdev=n1", "nvme,drive=h5,serial=fuenf"
    vm = begin("freigabe", outside(at) + port(1, f",addr={at:#x}") + ["-netdev", "user,id=n1", "-device", f"{card},bus=rp1,id=c1"] + fat16("h5"))
    if vm is None:
        return
    try:
        added = re.compile(rb"\[devices\] \S+ added \(bound\)")
        check("outside: what the firmware found there stays out", b"anschluss nach aussen" in vm.all and b"1 geraet(e) dahinter bleiben aussen vor" in vm.all)
        check("outside: no driver, not in the list", "10d3" not in (vm.run("zeige /sys/kernel/ultar/devices") or "10d3"))
        vm.read(1.5)
        check("outside: it waits, and somebody is told", says(vm, "port 00:15.0 waits") and "usb4 WAITS=1" in (vm.run("zeige /sys/kernel/ultar/uevents") or ""))
        check("outside: nothing passes the port", not passes(vm, at))
        check("outside: nonsense is refused", not any(consent(vm, w) for w in ("allow 00:16.0", "allow x", "pcie all", "pcie", "yes")))
        start = len(vm.all)
        check("yes: taken", consent(vm, "allow 00:15.0"))
        check("yes: the card is set up and bound", vm.read(20, added, start) and passes(vm, at) and says(vm, "port 00:15.0 on"))
        vm.run("ipfest 10.0.2.15/24 10.0.2.2")
        check("yes: it reaches the network", reaches(vm))
        start = len(vm.all)
        check("no: the card is let go of", consent(vm, "forbid 00:15.0") and vm.read(15, re.compile(rb"\[devices\] \S+ removed"), start))
        vm.read(1.5)
        check("no: it waits again, nothing passes", says(vm, "port 00:15.0 waits") and not passes(vm, at))
        start = len(vm.all)
        check("yes again: it is back", consent(vm, "allow 00:15.0") and vm.read(20, added, start) and reaches(vm))
        # the yes was for what was there
        check("pulled", pull(vm, 1) and not says(vm, "port 00:15.0 on"))
        start = len(vm.all)
        vm.monitor(f"device_add {disk},bus=rp1,id=d1")
        check("another device waits", wait(vm, "wartet auf ein ja", 15, start) and not vm.read(3, added, start) and says(vm, "port 00:15.0 waits"))
        start = len(vm.all)
        check("off: nobody is asked, no yes counts", consent(vm, "pcie off") and not says(vm, "port 00:15.0 waits") and not consent(vm, "allow 00:15.0"))
        check("ask: it waits", consent(vm, "pcie ask") and says(vm, "port 00:15.0 waits"))
        check("yes: the drive is there, its file system is mounted", consent(vm, "allow 00:15.0") and wait(vm, "als /media/ext0-0", 25, start))
        said = vm.run(f'/bin/busybox sh -c "exec 3> /media/ext0-0/OFFEN.TXT; echo spaet >&3; echo forbid 00:15.0 > {CONTROL}"') or ""
        check("no: refused while a file is open there", "resource busy" in said and says(vm, "port 00:15.0 on"), said.strip()[-80:])
        check("no: after it is closed", consent(vm, "forbid 00:15.0") and wait(vm, "/media/ext0-0: ausgehaengt", 15, start))
        vm.read(1)
        check("the file is on the drive", fat16_file("h5", b"OFFEN   TXT") == b"spaet\n", str(fat16_file("h5", b"OFFEN   TXT")))
        start = len(vm.all)
        vm.run("usb4 pcie an")
        check("the bench's level: comes up without a question", vm.read(20, added, start))
        clean(vm, "freigabe")
    finally:
        vm.end(f"{OUT}/freigabe.log")
    startweg()


def startweg():
    """The system started from a disk behind a port to the outside: that port is open, or it could not start."""
    vm = Vm(IMG, WORK, NATIVE + outside(0x15), boot=["pcie-root-port,id=rp1,chassis=1,slot=1,addr=0x15", "-device", "nvme,drive=b,serial=start,bus=rp1"])
    try:
        check("startweg: the kernel starts from a disk behind a port to the outside", vm.read(120, PROMPT, 0))
        check("startweg: the port is open, the disk is there", b"offen: das system kam von dort" in vm.all and bool(disks(vm)))
        check("startweg: no to the disk the system runs from is refused", not consent(vm, "forbid 00:15.0") and says(vm, "port 00:15.0 on"))
        clean(vm, "startweg")
    finally:
        vm.end(f"{OUT}/startweg.log")


def fehler():
    """Errors of the link, injected by QEMU at cards behind root ports (virtio: QEMU's e1000e cannot turn its reports on)."""
    more = "aer=on,disable-legacy=on,iommu_platform=on"
    vm = begin("fehler", port(1) + numbered("h3") + ["-netdev", "user,id=n1", "-device", f"virtio-net-pci,netdev=n1,bus=rp1,id=c1,{more}",
                                                    *port(2), "-device", f"virtio-blk-pci,drive=h3,bus=rp2,id=v1,{more}"])
    if vm is None:
        return
    try:
        vm.run("ipfest 10.0.2.15/24 10.0.2.2")
        check("the card works before", pings(vm))
        for name, args, text, act in (("corrected", "c1 BAD_TLP", "fehler berichtigt: paket beschaedigt (BadTLP)", None),
                                      ("uncorrected", "c1 COMP_TIME", "fehler nicht berichtigt: antwort blieb aus (CmpltTO)", "treiber neu gestartet"),
                                      ("fatal", "c1 MALF_TLP", "fehler schwer: paket missgebildet (MalfTLP)", "verbindung wird zurueckgesetzt")):
            start = len(vm.all)
            said = vm.monitor(f"pcie_aer_inject_error {args}", answer=0.5)
            check(f"{name}: named", wait(vm, text, 5, start), "" if text.encode() in vm.all[start:] else said.strip()[-120:])
            if act:
                check(f"{name}: helped ({act})", wait(vm, act, 5, start) and wait(vm, "works again", 10, start))
            else:
                check(f"{name}: nothing is started again", b"works again" not in vm.all[start:])
            vm.read(1)
            check(f"{name}: the card works", reaches(vm))
        disk = [n for k, n in disks(vm).items() if k.startswith("vd")][-1]
        check("the drive reads before", read(vm, disk, 77))
        start = len(vm.all)
        vm.monitor("pcie_aer_inject_error v1 DLP", answer=0.5)
        check("a drive behind a link that was reset", wait(vm, "verbindung wird zurueckgesetzt", 5, start))
        check("the drive reads after it (its driver starts it again)", read(vm, disk, 4711) or read(vm, disk, 4711))
        check("it was the driver's restart", b"neu gestartet" in vm.all[start:])
        # a card that keeps failing is let go of
        start = len(vm.all)
        for _ in range(4):
            vm.monitor("pcie_aer_inject_error c1 COMP_TIME", answer=0.2)
            vm.read(3)
        check("a card that keeps failing is let go of", wait(vm, "zu viele fehler, abgemeldet", 5, start) and wait(vm, " removed", 5, start))
        text = vm.run("zeige /proc/ultar/pcie") or ""
        check("the errors are counted", bool(re.search(r"fehler 01:00\.0: berichtigt 1 nicht berichtigt \d+ schwer 1", text)), text.strip()[-160:])
        # (a device names itself in its packets, and the IOMMU goes by that name)
        check("every port checks who sends", text.count("anschluss ") == text.count("absender geprueft") > 1, text.strip()[:240])
        clean(vm, "fehler")
    finally:
        vm.end(f"{OUT}/fehler.log")


def stumm():
    """A device forgets everything its kernel driver told it: the driver notices and sets it up again."""
    for card, ident in (("virtio-net-pci,disable-legacy=on,iommu_platform=on", "1af4:1041"), ("e1000", "8086:100e"), ("e1000e", "8086:10d3"),
                        ("rtl8139", "10ec:8139"), ("vmxnet3", "15ad:07b0")):
        kind = card.split(",")[0]
        vm = begin(f"stumm-{kind}", ["-netdev", "user,id=n1", "-device", f"{card},netdev=n1"])
        if vm is None:
            continue
        try:
            vm.run("ipfest 10.0.2.15/24 10.0.2.2")
            check(f"{kind}: works before", pings(vm))
            check(f"{kind}: forgets", "testfehler panik" not in (vm.run(f"testfehler stumm {ident}") or "testfehler panik"))
            start = len(vm.all)
            check(f"{kind}: is dead at first", not pings(vm))
            good = False
            for _ in range(12):
                if good := pings(vm):
                    break
                vm.read(1)
            check(f"{kind}: works again by itself, same name and address", good and b"works again" in vm.all[start:])
            clean(vm, f"stumm-{kind}")
        finally:
            vm.end(f"{OUT}/stumm-{kind}.log")
    platte()


def platte():
    vm = begin("stumm-virtio-blk", numbered("h4") + ["-device", "virtio-blk-pci,drive=h4,disable-legacy=on,iommu_platform=on,addr=0x10"])
    if vm is None:
        return
    try:
        disk = [n for k, n in disks(vm).items() if k.startswith("vd")][-1]
        check("virtio-blk: reads before", read(vm, disk, 9))
        vm.run("testfehler stumm 00:10.0")
        start = len(vm.all)
        check("virtio-blk: reads after it forgot everything", read(vm, disk, 1234))
        check("virtio-blk: started again", b"keine Antwort, neu gestartet" in vm.all[start:])
        check("virtio-blk: goes on", all(read(vm, disk, n) for n in (1, 30000, 65535)))
        clean(vm, "stumm-virtio-blk")
    finally:
        vm.end(f"{OUT}/stumm-virtio-blk.log")
    bild()


def title(path):
    """Pixels of the console's title bar (gold line, dark bar) in a screenshot."""
    try:
        data = open(path, "rb").read().split(b"\n", 3)[3]
    except (OSError, IndexError):
        return 0
    return sum(data[i:i + 3] in (b"\xc9\xa2\x27", b"\x14\x18\x21") for i in range(0, len(data) - 2, 3))


def bild():
    """A virtio-gpu forgets its queue and its pictures: they are back after a moment."""
    vm = begin("stumm-virtio-gpu", ["-vga", "none", "-device", "virtio-gpu-pci,id=gpu0,disable-legacy=on,iommu_platform=on"])
    if vm is None:
        return
    try:
        def shot(n):
            vm.monitor(f"screendump {WORK}/bild{n}.ppm gpu0", answer=1.0)
            return title(f"{WORK}/bild{n}.ppm")
        vm.read(1)
        before = shot(1)
        check("virtio-gpu: shows the console before", before > 5000, str(before))
        start = len(vm.all)
        vm.run("testfehler stumm 1af4:1050")
        check("virtio-gpu: started again by itself", wait(vm, "[virtio-gpu] no answer, started again", 15, start))
        vm.read(2)
        check("virtio-gpu: the same picture is there again", shot(2) >= before * 9 // 10, str(title(f"{WORK}/bild2.ppm")))
        check("virtio-gpu: goes on", bool(re.search(r"virtio-gpu=.* ok, .* restarts 1", vm.run("zeige /proc/ultar/anzeige") or "")))
        clean(vm, "stumm-virtio-gpu")
    finally:
        vm.end(f"{OUT}/stumm-virtio-gpu.log")


def ton():
    """The HDA controller is reset while a program plays: the tone is there again after a gap."""
    wav = f"{WORK}/ton.wav"
    vm = begin("ton", ["-audiodev", f"wav,id=snd,path={wav}", "-device", "intel-hda", "-device", "hda-duplex,audiodev=snd"])
    if vm is None:
        return
    try:
        vm.run("testfehler in 5000 stumm 8086:2668")
        out = vm.run("/bin/pcmtest --output-only --neustart --sekunden=20", 60) or ""
        check("hda: the program plays to its end", "PCM: ALLES OK" in out, (re.findall(r"PCM: written.*", out) or [""])[0].strip())
        check("hda: the card was started again", b"Controller neu gestartet" in vm.all)
        clean(vm, "ton")
        vm.monitor("quit")
        time.sleep(1)
    finally:
        vm.end(f"{OUT}/ton.log")
    heard(wav)


def heard(wav):
    raw = open(wav, "rb").read() if os.path.exists(wav) else b""
    if not check("hda: QEMU wrote what the card played", raw[:4] == b"RIFF" and len(raw) > 44):
        return
    ch, rate = struct.unpack("<HI", raw[22:28])
    n = (len(raw) - 44) // (2 * ch)
    mono = struct.unpack(f"<{n * ch}h", raw[44:44 + n * ch * 2])[0::ch]

    def tone(at):
        part = mono[at:at + rate // 4]
        k = 2 * math.cos(2 * math.pi * 440 / rate)
        a = b = 0.0
        for x in part:
            a, b = x + k * a - b, a
        return a * a + b * b - k * a * b > 1e12
    # (QEMU writes only while a stream runs: the gap is not in the file, but without the restart its end was)
    seconds = sum(tone(at) for at in range(0, len(mono) - rate // 4, rate // 4)) / 4
    check("hda: 440 Hz also after the card forgot everything (after 5 of 20 s)", seconds >= 15, f"{seconds} s")


PARTS = {"stecken": stecken, "prozess": prozess, "freigabe": freigabe, "fehler": fehler, "stumm": stumm, "ton": ton}
for part in sys.argv[4:] or PARTS:
    try:
        PARTS[part]()
    except Gone as e:
        check(f"{part}: QEMU runs to the end", False, str(e))
sys.exit(1 if check.failed else 0)
