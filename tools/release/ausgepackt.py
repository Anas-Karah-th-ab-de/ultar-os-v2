#!/usr/bin/env python3
"""How much room a package takes once it is unpacked, in bytes, as the device's ext4 keeps it (blocks of 4 KiB): a file in
whole blocks, a folder with the blocks its names need, a link only when it is too long for its inode; a second name of a
file takes nothing of its own. Read from the archive itself, so the build machine's file system does not matter.

The Store's catalogue names this number (`size_installed`), and with it the Store says before it loads anything whether
there is room, and how much is needed. build-apps.sh asks for every app, tools/foreign/write-component.sh for the runtime
components. Checked by test-ausgepackt.sh.

  ausgepackt.py <archive.tar.gz>
"""
import os
import sys
import tarfile

BLOCK = 4096
SHORT_LINK = 60  # a target shorter than this stands in the inode
TAIL = 12  # the checksum at the end of a folder's block


def blocks(size):
    return -(-size // BLOCK)


def folder(names):
    """The blocks of a folder with entries for `names` (bytes each), "." and ".." included."""
    count, used = 1, 24
    for name in names:
        need = 8 + (name + 3) // 4 * 4
        if used + need > BLOCK - TAIL:
            count, used = count + 1, 0
        used += need
    return count


def taken(archive):
    total, inside = 0, {"": []}
    with tarfile.open(archive, "r|gz") as tar:
        for member in tar:
            path = os.path.normpath(member.name)
            if member.isreg():
                total += blocks(member.size)
            elif member.issym() and len(os.fsencode(member.linkname)) >= SHORT_LINK:
                total += 1
            if path == ".":
                continue
            above, name = os.path.split(path)
            inside.setdefault(above, []).append(len(os.fsencode(name)))
            if member.isdir():
                inside.setdefault(path, [])
    return (total + sum(folder(names) for names in inside.values())) * BLOCK


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    print(taken(sys.argv[1]))
