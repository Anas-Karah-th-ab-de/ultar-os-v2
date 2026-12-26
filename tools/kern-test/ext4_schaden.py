"""An ext4 that nobody can write any more, made from a good one (platten-fehler.py, daten-nur-lesen.py). Each takes a file and
the byte at which the file system (blocks of 4096 bytes) begins in it. Needs debugfs."""
import struct
import subprocess


def crc32c(data):
    """The checksum of ext4 (Castagnoli), begun with all ones and not turned round at the end."""
    crc = 0xFFFFFFFF
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = crc >> 1 ^ (0x82F63B78 if crc & 1 else 0)
    return crc


def superblock(file, at, change):
    """Changes the superblock; its checksum is right again."""
    with open(file, "r+b") as f:
        f.seek(at + 1024)
        sb = bytearray(f.read(1024))
        change(sb)
        sb[1020:] = struct.pack("<I", crc32c(sb[:1020]))
        f.seek(at + 1024)
        f.write(sb)


def incompat(bit):
    """Sets a bit of `s_feature_incompat`."""
    def change(sb):
        sb[96:100] = struct.pack("<I", struct.unpack("<I", sb[96:100])[0] | bit)
    return change


def unknown_feature(file, at=0):
    superblock(file, at, incompat(1 << 27))


def damaged_journal(file, at=0):
    """There are changes to replay (`needs_recovery`), and the journal's own superblock is not one any more."""
    said = subprocess.run(["debugfs", "-R", "bmap <8> 0", f"{file}?offset={at}"], capture_output=True, text=True, check=True).stdout
    with open(file, "r+b") as f:
        f.seek(at + int(said) * 4096)
        f.write(b"\xA5" * 1024)
    superblock(file, at, incompat(4))


def no_superblock(file, at=0):
    with open(file, "r+b") as f:
        f.seek(at + 1024)
        f.write(bytes(1024))
