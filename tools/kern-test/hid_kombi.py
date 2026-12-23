"""Keyboard and mouse behind one HID interface for QEMU (`-device usb-redir`), as the ESP32-S3 of the device test
(tools/bios-fern/hidbridge.ino: USBHIDKeyboard + USBHIDMouse of the Arduino core, TinyUSB): interface 3/1/1 ("boot
keyboard") with one interrupt endpoint, keyboard = report 1, mouse = report 2. In boot protocol (SET_PROTOCOL 0) the
reports go out without their id, as that firmware does it - a driver that only reads the boot keyboard then takes the
mouse's reports for keys.

    k = Kombi(path)                          listens on the unix socket `path`; QEMU gets k.args(bus)
    k.key(codes, modifiers=0)                presses and releases (HID usages)
    k.mouse(dx, dy, buttons=0)               one report

The usbredir messages are those of bt-usb.py (protocol 0.13 with 64-bit ids)."""
import os, socket, struct, threading, time

HELLO, CONNECT, RESET, IFACE_INFO, EP_INFO = 0, 1, 3, 4, 5
SET_CONFIG, GET_CONFIG, CONFIG_STATUS, SET_ALT, GET_ALT, ALT_STATUS = 6, 7, 8, 9, 10, 11
START_INT, STOP_INT, INT_STATUS, CONTROL, INTERRUPT = 15, 16, 17, 100, 103

KEYBOARD = bytes.fromhex("05010906a101850105071 9e029e715002501950875018102950175088101".replace(" ", "")
                         + "0508190129059505750191029501750391010507190 02aff00150026ff00950675088100c0".replace(" ", ""))
MOUSE = bytes.fromhex("05010902a10185020901a100050919012905150025019505750181029501750381010501093009311581257f950275088106"
                      "09381581257f950175088106050c0a38021581257f950175088106c0c0")
REPORT = KEYBOARD + MOUSE
DEVICE = bytes([18, 1, 0x00, 0x02, 0, 0, 0, 64]) + struct.pack("<HHH", 0x303A, 0x1001, 0x0100) + bytes([0, 0, 0, 1])
HID = bytes([9, 0x21, 0x11, 0x01, 0, 1, 0x22]) + struct.pack("<H", len(REPORT))
BODY = bytes([9, 4, 0, 0, 1, 3, 1, 1, 0]) + HID + bytes([7, 5, 0x81, 3, 64, 0, 1])
CONFIG = bytes([9, 2]) + struct.pack("<H", 9 + len(BODY)) + bytes([1, 1, 0, 0xA0, 50]) + BODY


class Kombi:
    def __init__(self, path):
        self.path, self.conn, self.on, self.boot = path, None, False, False
        self.lock = threading.Lock()
        self.srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.srv.bind(path)
        self.srv.listen(1)
        threading.Thread(target=self.run, daemon=True).start()

    def args(self, bus):
        return ["-chardev", f"socket,id=kombi,path={self.path}", "-device", f"usb-redir,chardev=kombi,bus={bus}"]

    def close(self):
        self.srv.close()
        if self.conn:
            self.conn.close()

    # --- what the person does
    def report(self, ident, data):
        if self.conn and self.on:
            data = data if self.boot else bytes([ident]) + data
            self.send(INTERRUPT, 0, struct.pack("<BBH", 0x81, 0, len(data)), data)
        time.sleep(0.03)

    def key(self, codes, modifiers=0, hold=0.1):
        self.report(1, bytes([modifiers, 0]) + bytes(codes).ljust(6, b"\0"))
        time.sleep(hold)
        self.report(1, bytes(8))

    def mouse(self, dx, dy, buttons=0):
        self.report(2, struct.pack("<Bbbbb", buttons, dx, dy, 0, 0))

    # --- the device
    def send(self, typ, ident, hdr=b"", data=b""):
        n = len(hdr) + len(data)
        head = struct.pack("<III", typ, n, ident) if typ == HELLO else struct.pack("<IIQ", typ, n, ident)
        with self.lock:
            self.conn.sendall(head + hdr + data)

    def describe(self):
        pad = lambda *v: bytes(v).ljust(32, b"\0")
        self.send(IFACE_INFO, 0, struct.pack("<I", 1) + pad(0) + pad(3) + pad(1) + pad(1))
        typ, interval, mps = [255] * 32, [0] * 32, [0] * 32
        for k, t, iv in ((0, 0, 0), (16, 0, 0), (17, 3, 1)):
            typ[k], interval[k], mps[k] = t, iv, 64
        self.send(EP_INFO, 0, bytes(typ) + bytes(interval) + bytes(32) + struct.pack("<32H", *mps))

    def control(self, ident, hdr):
        ep, req, rtype, _, value, index, length = struct.unpack("<BBBBHHH", hdr)
        data, status = b"", 0
        if req == 6 and rtype in (0x80, 0x81):
            data = {1: DEVICE, 2: CONFIG, 0x21: HID, 0x22: REPORT}.get(value >> 8, b"")[:length]
            status = 0 if data else 4
        elif req == 0 and rtype & 0x80:
            data = bytes(2)
        elif rtype == 0x21 and req == 0x0B:
            self.boot = value == 0
        elif not (rtype == 0x21 and req in (0x09, 0x0A)):
            status = 4
        n = len(data) if rtype & 0x80 else length
        self.send(CONTROL, ident, struct.pack("<BBBBHHH", ep, req, rtype, status, value, index, n), data)

    def handle(self, typ, ident, body):
        if typ == HELLO:
            self.describe()
            self.send(CONNECT, 0, struct.pack("<BBBBHHH", 1, 0, 0, 0, 0x303A, 0x1001, 0x0100))
        elif typ == CONTROL:
            self.control(ident, body[:10])
        elif typ == SET_CONFIG:
            self.send(CONFIG_STATUS, ident, bytes([0, body[0]]))
            self.describe()
        elif typ == GET_CONFIG:
            self.send(CONFIG_STATUS, ident, bytes([0, 1]))
        elif typ == SET_ALT:
            self.send(ALT_STATUS, ident, bytes([0, body[0], body[1]]))
        elif typ == GET_ALT:
            self.send(ALT_STATUS, ident, bytes([0, body[0], 0]))
        elif typ in (START_INT, STOP_INT):
            self.send(INT_STATUS, ident, bytes([0, body[0]]))
            self.on = typ == START_INT
        elif typ == RESET:
            self.on = self.boot = False

    def run(self):
        try:
            self.conn, _ = self.srv.accept()
            caps = 1 << 1 | 1 << 4 | 1 << 5 | 1 << 6
            self.send(HELLO, 0, b"ultar hid-kombi 1".ljust(64, b"\0") + struct.pack("<I", caps))
            buf = b""
            while True:
                d = self.conn.recv(65536)
                if not d:
                    return
                buf += d
                while len(buf) >= 16:
                    typ, n = struct.unpack("<II", buf[:8])
                    h = 12 if typ == HELLO else 16
                    if len(buf) < h + n:
                        break
                    ident = int.from_bytes(buf[8:h], "little")
                    body, buf = buf[h:h + n], buf[h + n:]
                    self.handle(typ, ident, body)
        except OSError:
            pass
