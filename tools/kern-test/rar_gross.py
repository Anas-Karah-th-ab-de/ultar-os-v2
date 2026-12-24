#!/usr/bin/env python3
"""A RAR 5 archive with a large dictionary, written without a RAR program: what the unpacker of Files has to hold in
memory at once (OFFEN-PLAN 9.8a). The packed file is small (matches of 4 KiB), its content fills the whole dictionary.

   rar_gross.py <archive> <dictionary MiB> [<content MiB>]   gross.bin in <archive>; prints the content's SHA-256

The content: 4096 letters, repeated; every MiB eight other letters (its number) go in, and the last 4 KiB come from the far
end of the dictionary – a window that is too small or read at the wrong place gives another checksum.
The format: https://www.rarlab.com/technote.htm for the headers, libarchive's reader (BSD) for the packed blocks."""
import hashlib
import sys
import zlib
from pathlib import Path

from rar_satz import header, vint

NAME = b"gross.bin"
STEP = 4096
MIB = 1 << 20
LONGEST = 43  # length slot: 3586 bytes and nine more bits


class Bits:
    """Bits, the first one the highest of its byte."""

    def __init__(self):
        self.out, self.word, self.n = bytearray(), 0, 0

    def put(self, value, count):
        self.word, self.n = self.word << count | value, self.n + count
        while self.n >= 8:
            self.n -= 8
            self.out.append(self.word >> self.n & 255)
            self.word &= (1 << self.n) - 1

    def end(self):
        """The bytes, and how many bits of the last one count."""
        used = self.n or 8
        if self.n:
            self.put(0, 8 - self.n)
        return bytes(self.out), used


def codes(lengths):
    """Canonical Huffman codes: symbol -> (code, length)."""
    out, code = {}, 0
    for length in range(1, 16):
        for symbol in (s for s, l in enumerate(lengths) if l == length):
            out[symbol] = (code, length)
            code += 1
        code <<= 1
    return out


def slot(distance):
    """Distance slot, how many bits follow it and their value."""
    d = distance - 1
    top = d.bit_length() - 1
    return 2 * top + (d >> top - 1 & 1), top - 1, d & (1 << top - 1) - 1


class Packer:
    def __init__(self, far):
        main = [0] * 306
        main[ord("A") : ord("A") + 26] = [9] * 26
        main[128:230] = [9] * 102  # never used: they only complete the code
        main[257], main[262], main[262 + LONGEST] = 1, 3, 3
        distance = [0] * 64
        distance[slot(STEP)[0]] = distance[slot(far)[0]] = 1
        low, again = [4] * 16, [1, 1] + [0] * 42
        self.main, self.distance, self.low = codes(main), codes(distance), codes(low)
        self.bits = Bits()
        lengths = [4] * 12 + [5] * 8
        for l in lengths:
            self.bits.put(l, 4)
        table = codes(lengths)
        for l in main + distance + low + again:
            self.bits.put(*table[l])

    def letters(self, text):
        for c in text:
            self.bits.put(*self.main[c])

    def match(self, length, distance):
        """A copy of `length` bytes (3586 to 4097 and what a far distance adds) from `distance` back."""
        added = sum(distance > limit for limit in (0x100, 0x2000, 0x40000))
        self.bits.put(*self.main[262 + LONGEST])
        self.bits.put(length - added - 3586, 9)
        number, count, rest = slot(distance)
        self.bits.put(*self.distance[number])
        if count > 4:
            self.bits.put(rest >> 4, count - 4)
        self.bits.put(*self.low[rest & 15])

    def again(self, times):
        for _ in range(times):
            self.bits.put(*self.main[257])

    def block(self):
        data, used = self.bits.end()
        size = len(data).to_bytes(3, "little")
        flags = 0x80 | 0x40 | 2 << 3 | used - 1
        check = 0x5A ^ flags ^ size[0] ^ size[1] ^ size[2]
        return bytes([flags, check]) + size + data


def letters_of(number, count):
    """`count` letters that tell `number`."""
    seed = hashlib.sha256(number.to_bytes(8, "little")).digest() * (count // 32 + 1)
    return bytes(65 + b % 26 for b in seed[:count])


def main():
    archive, dictionary = Path(sys.argv[1]), int(sys.argv[2])
    content = int(sys.argv[3]) if len(sys.argv) > 3 else dictionary + 2
    far = dictionary * MIB - 3 * STEP
    packer, data = Packer(far), bytearray()
    first = b"".join(letters_of(i, 256) for i in range(16))
    packer.letters(first)
    data += first
    for mib in range(content):
        mark = letters_of(1000 + mib, 8)
        packer.letters(mark)
        data += mark
        copies = MIB // STEP - 1
        packer.match(STEP, STEP)
        packer.again(copies - 1)
        data += bytes(data[-STEP:]) * copies
    if len(data) > far:
        packer.match(STEP, far)
        at = len(data) - far
        data += data[at : at + STEP]
    block = packer.block()
    size_code = (dictionary * 8).bit_length() - 1  # 128 KiB << n
    assert dictionary * 8 == 1 << size_code
    method = 3 << 7 | size_code << 10
    check = zlib.crc32(data).to_bytes(4, "little")
    fields = vint(4) + vint(len(data)) + vint(0o100644) + check + vint(method) + vint(1) + vint(len(NAME)) + NAME
    archive.write_bytes(b"Rar!\x1a\x07\x01\x00" + header(1, 0, vint(0)) + header(2, 0, fields, block) + header(5, 0, vint(0)))
    print(hashlib.sha256(data).hexdigest())


if __name__ == "__main__":
    main()
