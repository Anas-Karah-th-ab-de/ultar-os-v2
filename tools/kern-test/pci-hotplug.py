#!/usr/bin/env python3
"""Devices that come, go and fail while the system runs (pci-hotplug.sh, OFFEN-PLAN 3.20, 7.18).
   pci-hotplug.py <esp.img> <work dir> <log dir> [stecken] [prozess] [fehler] [stumm] [ton]"""
import math
import os
import re
import struct
import sys
import time
from qemu_konsole import PROMPT, Checks, Vm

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


def clean(vm, name):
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
            check(f"{kind}: reaches the network", "Antwort von" in (vm.run("ping 10.0.2.2") or ""))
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
        check("the card behind the bridge reaches the network", "Antwort von" in (vm.run("ping 10.0.2.2") or ""))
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
            check(f"process, {how}: reaches the network", "Antwort von" in (vm.run("ping 10.0.2.2") or ""))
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


def fehler():
    """Errors of the link, injected by QEMU at cards behind root ports (virtio: QEMU's e1000e cannot turn its reports on)."""
    more = "aer=on,disable-legacy=on,iommu_platform=on"
    vm = begin("fehler", port(1) + numbered("h3") + ["-netdev", "user,id=n1", "-device", f"virtio-net-pci,netdev=n1,bus=rp1,id=c1,{more}",
                                                    *port(2), "-device", f"virtio-blk-pci,drive=h3,bus=rp2,id=v1,{more}"])
    if vm is None:
        return
    works = lambda: "Antwort von" in (vm.run("ping 10.0.2.2") or "")
    try:
        vm.run("ipfest 10.0.2.15/24 10.0.2.2")
        check("the card works before", works())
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
            check(f"{name}: the card works", works() or works())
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
            check(f"{kind}: works before", "Antwort von" in (vm.run("ping 10.0.2.2") or ""))
            check(f"{kind}: forgets", "testfehler panik" not in (vm.run(f"testfehler stumm {ident}") or "testfehler panik"))
            start = len(vm.all)
            check(f"{kind}: is dead at first", "Antwort von" not in (vm.run("ping 10.0.2.2") or ""))
            good = False
            for _ in range(12):
                if good := "Antwort von" in (vm.run("ping 10.0.2.2") or ""):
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


def ton():
    """The HDA controller is reset while a program plays: the tone is there again after a gap."""
    wav = f"{WORK}/ton.wav"
    vm = begin("ton", ["-audiodev", f"wav,id=snd,path={wav}", "-device", "intel-hda", "-device", "hda-duplex,audiodev=snd"])
    if vm is None:
        return
    try:
        vm.run("testfehler in 5000 stumm 8086:2668")
        out = vm.run("/bin/pcmtest --output-only --sekunden=20", 60) or ""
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
    seconds = [tone(at) for at in range(0, len(mono) - rate // 4, rate // 4)]
    text = "".join("#" if t else "." for t in seconds)
    check("hda: 440 Hz before the gap and after it", bool(re.search(r"#{8,}\.+#{24,}", text)), text)


PARTS = {"stecken": stecken, "prozess": prozess, "fehler": fehler, "stumm": stumm, "ton": ton}
for part in sys.argv[4:] or PARTS:
    PARTS[part]()
sys.exit(1 if check.failed else 0)
