#!/usr/bin/env python3
"""Faults during the installation and the repair in QEMU (called by lebenszyklus.sh with TEIL=fehler):

   installer-fehler.py <work dir> <uverity-mk>

1. Power cut while installing onto a disk that holds a running Ultar installation: before the first write the old system
   still starts; after it no system starts (the firmware finds nothing to start) and the installation runs again.
2. Faults of the hardware: a disk that is too small, a disk that reports write errors (at the partition table, in the
   system, in the data; QEMU's blkdebug), a medium pulled out while it is read. Each ends with a message that names
   the fault, the installer goes on running, and the disk starts nothing.
3. Repair (`repair` in the spec): cut off at several points no system slot starts - the rescue image or nothing - and
   the next run of the medium repairs; the person's files are unchanged.
The order of the writes on a disk with a volatile cache is not visible here (QEMU keeps every write it has taken); the
unit test platform/ultar-installer-ui/tests/stromausfall.rs goes through that."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lebenszyklus as lz  # noqa: E402
from lebenszyklus import INSTALLED, REPAIR, Device, check, install_spec, medium_with, slot, sums, tail  # noqa: E402

W = sys.argv[1]
# what the firmware prints when it has nothing to start (OVMF: the shell is not in this build)
NOTHING = r"BdsDxe: No bootable option|failed to (load|start) Boot|No bootable option or device was found|Shell>"
STARTED = r"\[boot\] slot [ab]|LABORATORY LOADER|" + NOTHING


def failed(log):
    m = lz.re.search(r"\[install-headless\] failed: ([^\n]*)", log)
    return m.group(1) if m else ""


def installs(dev, what, spec, source="medium-1.img", **kw):
    log, ended = dev.start(what, until=kw.pop("until", INSTALLED), medium=medium_with(source, spec, "fm.img"), pin=False,
                           **kw)
    return log, ended


def starts_nothing(dev, name):
    log, _ = dev.start(f"{name}: the disk alone", until=STARTED, cut=1, pin=False, timeout=90)
    check(f"{name}: the disk starts no system", "LABORATORY LOADER" not in log and slot(log) == "-", tail(log, 300))


def power_cuts():
    dev = Device("strom")
    log, _ = installs(dev, "first installation", install_spec())
    check("power cut: a first installation to write over", "] installed" in log, tail(log))
    log, _ = dev.start("old system", orders=["schreiben", "neustart"], pin=False)
    want = sums(log)
    check("power cut: the old system runs with the person's files", len(want) == 1, tail(log))
    # before the first write: the wizard is through, nothing is written yet
    installs(dev, "cut before writing", install_spec(), until=r"disks offered: 1", cut=0)
    if dev.table() and lz.sb.part(dev.disk, "ultar-data"):
        log, _ = dev.start("old system after the early cut", orders=["pruefen", "neustart"])
        check("power cut before the first write: the old system starts, files unchanged", sums(log) == want, tail(log))
    for point in ("written 10 %", "written 40 %", "written 70 %", "written 90 %"):
        log, _ = installs(dev, f"cut at '{point}'", install_spec(), until=lz.re.escape(point), cut=0)
        check(f"power cut at '{point}': the installation was under way", point in log and "] installed" not in log, tail(log))
        with open(dev.disk, "rb") as f:
            f.seek(512)
            head = f.read(8)
        check(f"power cut at '{point}': no partition table on the disk", head != b"EFI PART", head.hex())
        starts_nothing(dev, f"power cut at '{point}'")
    log, _ = installs(dev, "installation after the cuts", install_spec())
    check("power cut: the installation runs again afterwards", "] installed" in log, tail(log))
    dev.tpm = os.path.join(dev.dir, "tpm")
    log, _ = dev.start("start after the cuts", orders=["schreiben", "neustart"], pin=False)
    check("power cut: the system installed at last starts, account and sealed data", slot(log) == "a"
          and len(sums(log)) == 1 and "data key sealed in the TPM" in log, tail(log))


def blkdebug(dev, sector):
    """The target disk with a write error for ever at `sector` (512 B)."""
    conf = os.path.join(dev.dir, "blkdebug.conf")
    with open(conf, "w") as f:
        f.write(f'[inject-error]\nevent = "write_aio"\niotype = "write"\nerrno = "5"\nsector = "{sector}"\n'
                'once = "off"\nimmediately = "off"\n')
    return (f"driver=raw,node-name=ziel,file.driver=blkdebug,file.config={conf},file.image.driver=file,"
            f"file.image.filename={dev.disk}")


def hardware():
    small = Device("klein", mib=256)
    log, _ = installs(small, "too small", install_spec())
    check("too small a disk is refused before anything is written, with the reason", "installer.reason.space" in failed(log),
          failed(log) or tail(log))
    check("too small a disk: untouched", open(small.disk, "rb").read(1 << 20) == bytes(1 << 20))

    # where things lie: from an installation of the same size
    probe = Device("lage")
    installs(probe, "places", install_spec())
    places = {n: lz.part(probe.disk, n)[0] // 512 for n in ("ULTAR-EFI", "ultar-system-a", "ultar-data")}
    for name, sector in (("the partition table", 1), ("the start partition", places["ULTAR-EFI"] + 64),
                         ("the system", places["ultar-system-a"] + 4096), ("the data", places["ultar-data"] + 33000)):
        dev = Device("schreib-" + str(sector))
        t0 = time.time()
        log, _ = installs(dev, f"write error in {name}", install_spec(), target=blkdebug(dev, sector), timeout=300)
        why = failed(log)
        check(f"write error in {name}: ends with the message of a disk error ({time.time() - t0:.0f} s)",
              "installer.error.io" in why or "installer.error.verify" in why, why or tail(log))
        starts_nothing(dev, f"write error in {name}")

    dev = Device("gezogen")
    log, _ = installs(dev, "medium pulled", install_spec(), act=(r"written 30 %", "device_del stick"), timeout=300)
    check("medium pulled out while it is read: the message names the medium", "installer.error.medium" in failed(log),
          failed(log) or tail(log))
    starts_nothing(dev, "medium pulled")


def repair_cut():
    dev = Device("reparatur")
    installs(dev, "installation", install_spec())
    log, _ = dev.start("first start", orders=["schreiben", "neustart"], pin=False)
    want = sums(log)
    check("repair: a system with the person's files", len(want) == 1, tail(log))
    dev.break_kernels()
    data = dev.read("ultar-data", 0, 1 << 20)
    for point in ("disks offered: 1", "written 10 %", "written 50 %", "written 90 %"):
        installs(dev, f"repair cut at '{point}'", REPAIR, until=lz.re.escape(point), cut=0)
        # the loader asks for the PIN before it looks at the slots; without a slot table the rescue image follows, or
        # with the start partition half written nothing at all
        log, _ = dev.start(f"after the cut at '{point}'", until=r"\[boot\] rescue mode|\[boot\] slot [ab]|" + NOTHING, cut=1,
                           timeout=90)
        check(f"repair cut at '{point}': no half written system starts, the rescue image or nothing does", slot(log) == "-"
              and lz.re.search(r"\[boot\] rescue mode|" + NOTHING, log), tail(log, 300))
        # this start was cut off after the PIN, which the TPM counts as a failed try: cleared as the owner would
        lz.seal.da_reset(dev.tpm)
        check(f"repair cut at '{point}': the data partition's head is untouched", dev.read("ultar-data", 0, 1 << 20) == data)
    log, _ = installs(dev, "repair to the end", REPAIR)
    check("repair: the next run goes through", "] repaired: " in log, tail(log))
    log, _ = dev.start("repaired", orders=["pruefen", "neustart"])
    check("repair: the system starts, the PIN opens the data, the files are unchanged", slot(log) == "a"
          and sums(log) == want, tail(log))


if __name__ == "__main__":
    power_cuts()
    hardware()
    repair_cut()
    lz.verdict("INSTALLER-FEHLER")
