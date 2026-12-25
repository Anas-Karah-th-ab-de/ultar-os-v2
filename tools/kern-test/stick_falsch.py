#!/usr/bin/env python3
"""A USB stick for QEMU (`-device usb-redir`) that says of itself what no stick should (stick-wechsel.sh):
    stick_falsch.py <unix socket path> <bytes of a block> [<bytes of its configuration>]
    stick_falsch.py <unix socket path> hub <ports>
    stick_falsch.py <unix socket path> tastatur <interfaces>
Bulk-Only transport, interface 8/6/0x50; every command succeeds, and what is read is zero. QEMU's own `usb-storage`
refuses blocks below 512 bytes. The hub describes itself and answers no request to one of its ports, as one that hangs, the
keyboard none to one of its interfaces; they say which of them the host took back. The connection and its messages are those
of hid_kombi.py."""
import struct, sys, threading
from hid_kombi import CONTROL, EP_INFO, IFACE_INFO, RESET, Kombi

CANCEL, BULK, IN, OUT = 21, 101, 0x81, 0x02
DEVICE = bytes([18, 1, 0x00, 0x02, 0, 0, 0, 64]) + struct.pack("<HHH", 0x0627, 0x0001, 0x0100) + bytes([0, 0, 0, 1])
BODY = bytes([9, 4, 0, 0, 2, 8, 6, 0x50, 0, 7, 5, IN, 2, 64, 0, 0, 7, 5, OUT, 2, 64, 0, 0])
CONFIG = bytes([9, 2]) + struct.pack("<H", 9 + len(BODY)) + bytes([1, 1, 0, 0x80, 50]) + BODY
READ_CAPACITY = 0x25


class Stick(Kombi):
    def __init__(self, path, block, total=len(CONFIG)):
        # asked: requests of the host for data; ready: what it gets; coming: bytes of a command that writes
        self.block, self.asked, self.ready, self.coming = block, [], [], 0
        self.config = CONFIG[:2] + struct.pack("<H", total) + CONFIG[4:]
        super().__init__(path)

    def describe(self):
        pad = lambda *v: bytes(v).ljust(32, b"\0")
        self.send(IFACE_INFO, 0, struct.pack("<I", 1) + pad(0) + pad(8) + pad(6) + pad(0x50))
        typ, mps = [255] * 32, [0] * 32
        for k, t in ((0, 0), (16, 0), (17, 2), (2, 2)):
            typ[k], mps[k] = t, 64
        self.send(EP_INFO, 0, bytes(typ) + bytes(64) + struct.pack("<32H", *mps))

    def control(self, ident, hdr):
        ep, req, rtype, _, value, index, length = struct.unpack("<BBBBHHH", hdr)
        known = {(0x80, 6): {1: DEVICE, 2: self.config}.get(value >> 8, b""), (0xA1, 0xFE): b"\0"}
        data = known.get((rtype, req), b"")[:length]
        status = 4 if rtype & 0x80 and not data else 0
        n = len(data) if rtype & 0x80 else length
        self.send(CONTROL, ident, struct.pack("<BBBBHHH", ep, req, rtype, status, value, index, n), data)

    def command(self, cbw):
        _, tag, length, flags = struct.unpack("<IIIB", cbw[:13])
        reads = flags & 0x80
        self.coming = 0 if reads else length
        if reads and length:
            data = struct.pack(">II", 0x3FFFF, self.block) if cbw[15] == READ_CAPACITY else b""
            self.ready.append(data.ljust(length, b"\0")[:length])
        self.ready.append(struct.pack("<IIIB", 0x53425355, tag, 0, 0))

    def bulk(self, ident, body):
        ep, _, low, _, high = struct.unpack("<BBHIH", body[:10])
        if ep == IN:
            self.asked.append((ident, low | high << 16))
        else:
            data = body[10:]
            self.send(BULK, ident, struct.pack("<BBHIH", ep, 0, low, 0, high))
            if self.coming:
                self.coming = max(0, self.coming - len(data))
            else:
                self.command(data)
        while self.asked and self.ready:
            (ident, n), part = self.asked.pop(0), self.ready.pop(0)
            if len(part) > n:
                self.ready.insert(0, part[n:])
            part = part[:n]
            self.send(BULK, ident, struct.pack("<BBHIH", IN, 0, len(part), 0, 0), part)

    def handle(self, typ, ident, body):
        if typ == BULK:
            return self.bulk(ident, body)
        if typ == RESET:
            self.asked, self.ready, self.coming = [], [], 0
        super().handle(typ, ident, body)


class Silent(Kombi):
    # described: its descriptors by type; parts: its interfaces, each with one interrupt endpoint; to: requests to whom
    # (USB 2.0 table 9-2: 1 an interface, 3 a port of a hub) stay without an answer
    def __init__(self, path, described, body, parts, to):
        config = CONFIG[:2] + struct.pack("<H", 9 + len(body)) + bytes([parts]) + CONFIG[5:9] + body
        self.described, self.parts, self.to = {1: DEVICE, 2: config} | described, parts, to
        super().__init__(path)

    def describe(self):
        pad = lambda v: bytes([v] * self.parts).ljust(32, b"\0")
        numbers = bytes(range(self.parts)).ljust(32, b"\0")
        self.send(IFACE_INFO, 0, struct.pack("<I", self.parts) + numbers + pad(3) + pad(1) + pad(1))
        typ, interval, mps = [0] + [255] * 31, [0] * 32, [64] * 32
        typ[16] = 0
        for k in range(17, 17 + self.parts):
            typ[k], interval[k], mps[k] = 3, 10, 8
        self.send(EP_INFO, 0, bytes(typ) + bytes(interval) + bytes(32) + struct.pack("<32H", *mps))

    def control(self, ident, hdr):
        ep, req, rtype, _, value, index, length = struct.unpack("<BBBBHHH", hdr)
        if rtype & 0x1F == self.to:
            return print("OHNE ANTWORT", ident, flush=True)
        data = self.described.get(value >> 8, b"")[:length] if req == 6 else b""
        status = 4 if rtype & 0x80 and not data else 0
        n = len(data) if rtype & 0x80 else length
        self.send(CONTROL, ident, struct.pack("<BBBBHHH", ep, req, rtype, status, value, index, n), data)

    def handle(self, typ, ident, body):
        if typ == CANCEL:
            return print("ZURUECKGENOMMEN", ident, flush=True)
        super().handle(typ, ident, body)


def hub(path, ports):
    described = {1: DEVICE[:4] + bytes([9]) + DEVICE[5:], 0x29: bytes([9, 0x29, ports]) + bytes(6)}
    return Silent(path, described, bytes([9, 4, 0, 0, 1, 9, 0, 0, 0, 7, 5, IN, 3, 1, 0, 12]), 1, 3)


def keyboard(path, parts):
    body = b"".join(bytes([9, 4, i, 0, 1, 3, 1, 1, 0, 7, 5, IN + i, 3, 8, 0, 10]) for i in range(parts))
    return Silent(path, {}, body, parts, 1)


if __name__ == "__main__":
    made = {"hub": hub, "tastatur": keyboard}.get(sys.argv[2], Stick)
    made(sys.argv[1], *map(int, sys.argv[2 if made is Stick else 3:]))
    threading.Event().wait()
