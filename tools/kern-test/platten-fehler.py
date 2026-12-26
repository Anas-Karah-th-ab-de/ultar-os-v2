#!/usr/bin/env python3
"""Disks that fail under the kernel's own drivers (platten-fehler.sh, OFFEN-PLAN 7.18).
   platten-fehler.py <esp.img> <work dir> <log>
The start disk is on virtio-blk; beside it an NVMe and a SATA drive (every sector holds its own number). For each:
1. one unreadable sector (QEMU blkdebug): the read fails, and every read after it is right – not only the next one;
   (QEMU's AHCI goes on by itself after an error; real controllers stop the command list, AHCI 1.3.1 6.2.2.)
2. a drive that does not answer (QEMU holds its requests back for longer than the driver waits): the controller or the
   port is restarted, the command given again, and the data are those of the sector asked for. Not for SATA before
   QEMU 11: QEMU 8.2 itself crashes when a port is stopped with a transfer under way (versions between were not tried).
Then a machine whose /data (ext4 on NVMe) cannot write its journal: from the first change on nothing is written any more, and
every program is told so (`fdtest nurlesen`: EROFS, statfs, /proc/mounts), as on Linux; what is there is read. (Until
25.12.2026 files were taken into memory instead, "stored", and gone at the next start.)
And machines whose /data cannot be written from the start (`SHUT`): a feature nobody here knows, a damaged journal, a
superblock that is gone. The same holds from the first moment on, the disk stays as it was, what can be read can be copied to
a stick, and /boot/efi beside an ext4 as / takes nothing either. (Until 26.12.2026 such a /data was a folder in memory that
said it was written.)"""
import hashlib
import os
import re
import subprocess
import sys
import threading
import time
import ext4_schaden
from qemu_konsole import PROMPT, Checks, Vm

IMG, WORK, LOG = sys.argv[1:4]
BAD, SECTORS = 4096, 65536
check = Checks()


def image(name):
    """A disk whose sectors carry their number, and QEMU's order to fail one of them."""
    with open(f"{WORK}/{name}.img", "wb") as f:
        f.write(b"".join(n.to_bytes(4, "big") * 128 for n in range(SECTORS)))
    with open(f"{WORK}/{name}.conf", "w") as f:
        f.write(f'[inject-error]\nevent = "read_aio"\nerrno = "5"\nsector = "{BAD}"\nonce = "off"\n')
    return ["-drive", f"if=none,id={name},driver=raw,file.driver=blkdebug,file.config={WORK}/{name}.conf,file.image.filename={WORK}/{name}.img"]


def file_system(name, *folders):
    """An ext4 with one file on it, and these folders; its file."""
    part, tree = f"{WORK}/{name}.ext4", f"{WORK}/{name}.tree"
    for folder in ("", *folders):
        os.mkdir(f"{tree}/{folder}")
    with open(f"{tree}/vorher.txt", "w") as f:
        f.write("steht da\n")
    subprocess.run(["mke2fs", "-q", "-t", "ext4", "-b", "4096", "-d", tree, part, "64M"], check=True)
    return part


def data_disk(name):
    """A disk with the ext4 `ultar-data` (/data) and QEMU's order to fail every write to the second block of its journal,
    the one the first change goes to."""
    part, conf = file_system(name), f"{WORK}/{name}.conf"
    said = subprocess.run(["debugfs", "-R", "bmap <8> 1", part], capture_output=True, text=True, check=True).stdout
    subprocess.run([sys.executable, "tools/kern-test/gptimg.py", f"{WORK}/{name}.img", f"ultar-data:linux:{part}"],
                   check=True, stdout=subprocess.DEVNULL)
    with open(conf, "w") as f:  # (the partition begins at sector 2048, a block has 8)
        f.write(f'[inject-error]\nevent = "write_aio"\niotype = "write"\nerrno = "5"\nsector = "{2048 + int(said) * 8}"\nonce = "off"\n')
    return ["-drive", f"if=none,id={name},driver=raw,file.driver=blkdebug,file.config={conf},file.image.filename={WORK}/{name}.img",
            "-device", f"nvme,drive={name},serial={name}"]


def qemu():
    """The major version of QEMU."""
    text = subprocess.run(["qemu-system-x86_64", "--version"], capture_output=True, text=True, check=True).stdout
    return int(re.search(r"version (\d+)", text).group(1))


def read(vm, disk, sector, seconds=40):
    """Whether sector `sector` was read with its own content."""
    out = vm.run(f"lesen {disk} {sector}", seconds) or ""
    want = sector.to_bytes(4, "big").hex()
    return want in re.sub(r"[^0-9a-f]", "", out.split("\n", 1)[-1].lower())


def disk(vm, name, number, word, wait):
    check(f"{name}: reads", all(read(vm, number, n) for n in (0, 7, 5000)))
    check(f"{name}: the bad sector is an error", not read(vm, number, BAD))
    good = [n for n in range(BAD + 100, BAD + 110) if read(vm, number, n, 15)]
    check(f"{name}: every read after it is right", len(good) == 10, f"{len(good)} of 10")
    if name == "ta" and qemu() < 11:
        print(f"skip  {name}: a drive that does not answer (QEMU {qemu()} crashes when the port is stopped)", flush=True)
        return
    start = len(vm.all)
    vm.monitor(f"block_set_io_throttle {name} 1 0 0 0 0 0")
    time.sleep(0.5)
    read(vm, number, 100, 60)  # fills the allowance: the next request is held back
    release = threading.Timer(wait, lambda: vm.monitor(f"block_set_io_throttle {name} 0 0 0 0 0 0"))
    release.start()
    ok = read(vm, number, 20000, 90)
    release.join()
    check(f"{name}: a drive that did not answer is restarted", word.encode() in vm.all[start:])
    check(f"{name}: and the command given again brings the right data", ok or read(vm, number, 20000))
    check(f"{name}: reads go on", all(read(vm, number, n) for n in (1, 30000, 65535)))


def broken_journal():
    """/data stops at its first change (the second machine)."""
    vm = Vm(IMG, WORK, data_disk("td"), boot=["virtio-blk-pci,drive=b,disable-legacy=on,iommu_platform=on"])
    shell = lambda cmd, seconds=60: vm.run(f"/bin/busybox sh -c '{cmd}'", seconds) or ""
    try:
        if check("the kernel starts beside the data disk", vm.read(90, PROMPT, 0)):
            check("/data is written at first", " /data ext4 rw " in shell("cat /proc/mounts"))
            shell("echo neu > /data/neu.txt; sync")
            check("a journal that cannot be written: the kernel stops writing", "Journal nicht schreibbar".encode() in vm.all)
            said = shell("/bin/fdtest nurlesen /data")
            bad = [z.strip() for z in said.split("\n") if z.startswith("FEHLER")]
            check("/data says that nothing is written any more", "FDTEST: ALLES OK" in said, "; ".join(bad))
            check("what is there is read", "steht da" in shell("cat /data/vorher.txt"))
        check("no kernel stop beside the data disk", not re.search(rb"kernel panic|PANIK|AUSNAHME", vm.all))
    finally:
        vm.end(f"{LOG}.journal")


# what is wrong with /data, how it comes about, what the kernel says, and whether its files can be read
SHUT = [("a feature nobody here knows", ext4_schaden.unknown_feature, "Merkmal ? \u2013 nur lesen", True),
        ("a damaged journal", ext4_schaden.damaged_journal, "Journal nicht verwendbar", True),
        ("no superblock", ext4_schaden.no_superblock, "Datenpartition ohne lesbares Dateisystem", False)]


def shut_from_the_start(number):
    """/data that cannot be written, on a disk whose / is an ext4 too (then the start partition is /boot/efi)."""
    what, harm, word, readable = SHUT[number]
    name, disk = f"tz{number}", f"{WORK}/tz{number}.img"
    part, root = file_system(name), file_system(f"{name}r", "tmp", "data")
    harm(part)
    subprocess.run([sys.executable, "tools/kern-test/gptimg.py", disk, f"ultar-data:linux:{part}", f"ultar-compat:linux:{root}"],
                   check=True, stdout=subprocess.DEVNULL)
    with open(part, "rb") as f:
        before = hashlib.sha256(f.read()).hexdigest()
    devices = ["-drive", f"if=none,id={name},format=raw,file={disk}", "-device", f"nvme,drive={name},serial={name}"]
    stick = file_system(f"{name}s")
    devices += ["-device", "qemu-xhci,id=usb", "-drive", f"if=none,id=stick,format=raw,file={stick}",
                "-device", "usb-storage,bus=usb.0,drive=stick"]
    vm = Vm(IMG, WORK, devices, boot=["virtio-blk-pci,drive=b,disable-legacy=on,iommu_platform=on"])
    shell = lambda cmd, seconds=60: vm.run(f"/boot/efi/bin/busybox sh -c '{cmd}'", seconds) or ""
    try:
        if check(f"{what}: the kernel starts", vm.read(90, PROMPT, 0)):
            check(f"{what}: the kernel says it", word.encode() in vm.all)
            if readable:
                check(f"{what}: the files are read", "steht da" in shell("cat /data/vorher.txt"))
                shell("for d in /media/usb*-0; do cp /data/vorher.txt $d/gerettet.txt; done; sync")
                for place in ("/data", "/boot/efi"):
                    said = shell(f"/boot/efi/bin/fdtest nurlesen {place}")
                    bad = [z.strip() for z in said.split("\n") if z.startswith("FEHLER")]
                    check(f"{what}: {place} says that nothing is written", "FDTEST: ALLES OK" in said, "; ".join(bad))
            else:  # what ultar-init does on a device: the first process makes the services' folders, and nobody puts a file there
                vm.run("/boot/efi/bin/busybox mkdir -p /data/dienst/tief")
                said = shell("echo x > /data/dienst/a; mkdir /data/dienst/b; echo =$(ls /data/dienst)=")
                check(f"{what}: only the first process makes folders, and they stay empty",
                      "=tief=" in said and said.count("Read-only file system") == 2, said[-300:])
            said = shell("cd /tmp; for d in /data /boot/efi; do echo x > $d/neu.txt; mkdir $d/neu; done; ls /data /boot/efi")
            check(f"{what}: nothing is taken for stored", said.count("Read-only file system") == 4 and "neu" not in
                  re.sub(r".*Read-only file system.*", "", said.split("\n", 1)[-1]), said[-300:])
            check(f"{what}: / beside it is written", "=0=" in shell("echo x > /oben.txt && cat /oben.txt; echo =$?="))
        check(f"{what}: no kernel stop", not re.search(rb"kernel panic|PANIK|AUSNAHME", vm.all))
    finally:
        vm.end(f"{LOG}.zu{number}")
    with open(disk, "rb") as f:
        f.seek(2048 * 512)
        after = hashlib.sha256(f.read(os.path.getsize(part))).hexdigest()
    check(f"{what}: the disk is as it was", before == after)
    if readable:  # what the person is told to do (volumed.only_read.body)
        subprocess.run(["e2fsck", "-y", "-E", "journal_only", stick], capture_output=True)  # its journal first, as at every mount
        said = subprocess.run(["debugfs", "-R", "cat gerettet.txt", stick], capture_output=True, text=True).stdout
        check(f"{what}: a file of it was copied to another drive", said == "steht da\n", said[:200])


devices = image("tn") + ["-device", "nvme,drive=tn,serial=fehler"] + image("ta") + ["-device", "ide-hd,bus=ide.1,drive=ta"]
vm = Vm(IMG, WORK, devices, boot=["virtio-blk-pci,drive=b,disable-legacy=on,iommu_platform=on"])
try:
    if check("the kernel starts", vm.read(90, PROMPT, 0)):
        disks = {name[:4]: number for number, name in re.findall(r"(?m)^(\d+): (\S+)", vm.run("platten") or "")}
        if check("both drives are there", {"nvme", "sata"} <= set(disks), str(disks)):
            disk(vm, "tn", disks["nvme"], "controller restarted", 10)
            disk(vm, "ta", disks["sata"], "Port neu gestartet", 12)
    check("no kernel stop", not re.search(rb"kernel panic|PANIK|AUSNAHME", vm.all))
finally:
    vm.end(LOG)
broken_journal()
for number in range(len(SHUT)):
    shut_from_the_start(number)
sys.exit(1 if check.failed else 0)
