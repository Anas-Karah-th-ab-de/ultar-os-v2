#!/usr/bin/env python3
"""Parks or unparks the copy of the start partition (GPT name ULTAR-EFI) on an installation medium.

An installation medium has two FAT partitions with \\EFI\\BOOT\\BOOTX64.EFI: ULTAR-INSTALL (the kernel that starts
the installer) and ULTAR-EFI (the start partition the installer copies to the target disk). The firmware's boot
menu listed both ("Partition 1", "Partition 2"), and the second one started the A/B loader, which finds no
installed system on the medium. Parked, the second one is no FAT for the firmware: the first byte of its boot
sector (the x86 jump, 0xEB or 0xE9) is inverted (0x14 or 0x16), so the firmware's FAT driver (it accepts only a
jump there) does not mount it and the menu shows only the installer. The installer copies the partition and
unparks the copy on the target (ultar-slots `park`); a tool that edits files on it (mtools: signing) unparks it
first and parks it again afterwards.

  esp-park.py IMAGE hide|show|state [--part NAME]

Exit 0; `state` prints parked|open. A partition that is neither parked nor a FAT boot sector is refused (exit 1).
"""
import struct
import sys

JUMPS = (0xEB, 0xE9)


def part_offset(img, name):
    with open(img, "rb") as f:
        f.seek(512)
        h = f.read(92)
        if h[:8] != b"EFI PART":
            raise SystemExit(f"{img}: no GPT")
        lba, n, size = struct.unpack_from("<QII", h, 72)
        f.seek(lba * 512)
        for _ in range(n):
            e = f.read(size)
            if e[:16] == b"\0" * 16:
                continue
            first = struct.unpack_from("<Q", e, 32)[0]
            if e[56:128].decode("utf-16le").rstrip("\0") == name:
                return first * 512
    raise SystemExit(f"{img}: no partition {name}")


def main():
    args = sys.argv[1:]
    name = "ULTAR-EFI"
    if "--part" in args:
        i = args.index("--part")
        name = args[i + 1]
        del args[i : i + 2]
    if len(args) != 2 or args[1] not in ("hide", "show", "state"):
        raise SystemExit(__doc__)
    img, what = args
    off = part_offset(img, name)
    with open(img, "r+b") as f:
        f.seek(off)
        b = f.read(1)[0]
        parked = (b ^ 0xFF) in JUMPS
        if not parked and b not in JUMPS:
            print(f"{img} {name}: first byte 0x{b:02x} is neither a FAT jump nor parked", file=sys.stderr)
            sys.exit(1)
        if what == "state":
            print("parked" if parked else "open")
            return
        if (what == "hide") != parked:
            f.seek(off)
            f.write(bytes([b ^ 0xFF]))
    print(f"ESP-PARK: {name} {'parked' if what == 'hide' else 'open'} ({img})")


if __name__ == "__main__":
    main()
