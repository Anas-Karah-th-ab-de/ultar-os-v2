#!/usr/bin/env python3
"""A small RAR 5 set of three parts, written without a RAR program (stored, not packed): what Files' unpacker has to put
together from the folder it is handed (OFFEN-PLAN 9.8a).

   rar_satz.py <folder>      satz.part1.rar … satz.part3.rar with big.bin (6144 bytes, of 2011-03-04 05:06:08 UTC) in
                             it; prints its SHA-256

The format: https://www.rarlab.com/technote.htm. The parts are read by apps/ultar-files/tests/rar_parts.rs as well."""
import hashlib
import sys
import zlib
from pathlib import Path

PARTS = 3
DATA = bytes((i * 7 + i // 256) & 255 for i in range(6144))
NAME = b"big.bin"
DATE = 1299215168


def vint(n):
    out = bytearray()
    while n > 127:
        out.append(n & 127 | 128)
        n >>= 7
    return bytes(out + bytes([n]))


def header(kind, flags, fields, data=None):
    """One block: checksum, length, kind, flags (2: data follows), the kind's own fields, the data."""
    size = b"" if data is None else vint(len(data))
    body = vint(kind) + vint(flags | (0 if data is None else 2)) + size + fields
    body = vint(len(body)) + body
    return zlib.crc32(body).to_bytes(4, "little") + body + (data or b"")


def part(i, piece):
    last = i == PARTS - 1
    # 1: one part of a set, 2: its number follows (not in the first)
    main = header(1, 0, vint(1) if i == 0 else vint(3) + vint(i))
    # 8: goes on from the part before, 16: goes on in the next one
    flags = (8 if i else 0) | (0 if last else 16)
    # the last piece carries the checksum of the whole file, the others their own
    check = zlib.crc32(DATA if last else piece).to_bytes(4, "little")
    # (2: the date, 4: the checksum)
    date = DATE.to_bytes(4, "little")
    fields = vint(6) + vint(len(DATA)) + vint(0o100644) + date + check + vint(0) + vint(1) + vint(len(NAME)) + NAME
    return b"Rar!\x1a\x07\x01\x00" + main + header(2, flags, fields, piece) + header(5, 0, vint(0 if last else 1))


def main():
    folder = Path(sys.argv[1])
    step = len(DATA) // PARTS
    for i in range(PARTS):
        (folder / f"satz.part{i + 1}.rar").write_bytes(part(i, DATA[i * step:(i + 1) * step]))
    print(hashlib.sha256(DATA).hexdigest())


if __name__ == "__main__":
    main()
