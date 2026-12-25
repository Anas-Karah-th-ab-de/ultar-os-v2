#!/usr/bin/env python3
"""A USB camera for QEMU, behind `-device usb-redir` (QEMU has no camera; the frame as in bt-usb.py).

    kamera-usb.py <unix socket path> <log file> [iso|bulk|yuy2|nv12|mikro]

Listens on the socket; QEMU connects with `-chardev socket,id=cam,path=<socket> -device usb-redir,chardev=cam,...`.
A high-speed USB Video Class 1.0 camera with MJPEG pictures of 320x240 and 1280x720, 15 a second. `iso` (default): an
isochronous endpoint in alternate setting 1, one packet of at most 1024 octets a millisecond; it refuses every video request
until the first SET_INTERFACE, as the XBox Live Vision Cam and cameras built with TinyUSB do. `bulk`: one bulk
endpoint in alternate setting 0 (no other setting), payloads of at most 16 KiB; every payload starts with the
two-octet payload header. `yuy2`, `nv12`: the same bulk camera without MJPEG, uncompressed pictures of 320x240 (15 a second)
and 640x480 (5 a second), brightness 16-235 and colours 16-240 as the video class has them. The picture says "KAMERA 4711" on white, over it a square that moves from picture to
picture. Every start of a stream is written to the log as `KAMEMU start <width>x<height>`, its end as
`KAMEMU stop <pictures>`.

`mikro`: a microphone instead (QEMU's own sound card has none), Audio Class 1.0, 16 kHz, one channel, 440 Hz. It is shut
when it is plugged in, as the one built into the G1 seems to be: muted, at the least of its gain of 0 to 39 dB. Muted it
sends zeros.
"""
import io, math, os, socket, struct, sys, threading, time

SOCK, LOG = sys.argv[1], sys.argv[2]
WAY = sys.argv[3] if len(sys.argv) > 3 else "iso"
RAW = {"yuy2": 2.0, "nv12": 1.5}.get(WAY)       # octets for each pixel, None: MJPEG
MIKRO = WAY == "mikro"
BULK_WAY = WAY != "iso" and not MIKRO
SIZES = {1: (320, 240), 2: (640, 480) if RAW else (1280, 720)}
EP, MPS, PAYLOAD = 0x81, 32 if MIKRO else 512 if BULK_WAY else 1024, 16384 if BULK_WAY else 1024
CLASS = 1 if MIKRO else 0x0E


def fps(index):
    return 5 if RAW and index == 2 else 15

# message types and capabilities (usbredirproto.h)
HELLO, CONNECT, RESET, IFACE_INFO, EP_INFO = 0, 1, 3, 4, 5
SET_CONFIG, GET_CONFIG, CONFIG_STATUS, SET_ALT, GET_ALT, ALT_STATUS = 6, 7, 8, 9, 10, 11
START_ISO, STOP_ISO, ISO_STATUS, CANCEL = 12, 13, 14, 21
CONTROL, BULK, ISO = 100, 101, 102
CAPS = (1 << 1) | (1 << 4) | (1 << 5) | (1 << 6)  # connect version, packet sizes, 64-bit ids, 32-bit bulk lengths


def frame_desc(index, size):
    w, h = size
    every = 10**7 // fps(index)
    return struct.pack("<BBBBBHHIIIIBI", 30, 0x24, 5 if RAW else 7, index, 0, w, h, 1 << 20, 1 << 24, w * h * 2, every, 1, every)


DEVICE = bytes([18, 1, 0x00, 0x02, 0xEF, 2, 1, 64, 0x12, 0x0A, 0x02, 0x00, 0x00, 0x01, 0, 0, 0, 1])
IAD = bytes([8, 11, 0, 2, 0x0E, 3, 0, 0])
CAMERA = bytes([18, 0x24, 2, 1, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0])   # input terminal 1: a camera
OUTPUT = bytes([9, 0x24, 3, 2, 1, 1, 0, 1, 0])                                # output terminal 2: USB streaming
VC = bytes([9, 4, 0, 0, 0, 0x0E, 1, 0, 0]) \
    + struct.pack("<BBBHHIBB", 13, 0x24, 1, 0x0100, 13 + len(CAMERA) + len(OUTPUT), 48000000, 1, 1) + CAMERA + OUTPUT
GUID = WAY.upper().encode() + bytes.fromhex("000010008000 00aa00389b71")
FORMAT = bytes([27, 0x24, 4, 1, len(SIZES)]) + GUID + bytes([int(RAW * 8), 1, 0, 0, 0, 0]) if RAW else \
    bytes([11, 0x24, 6, 1, len(SIZES), 1, 1, 0, 0, 0, 0])
FORMAT += b"".join(frame_desc(*s) for s in SIZES.items())
INPUT = struct.pack("<BBBBHBBBBBBB", 14, 0x24, 1, 1, 14 + len(FORMAT), EP, 0, 2, 0, 0, 0, 1) + b"\0"
ENDPOINT = struct.pack("<BBBBHB", 7, 5, EP, 2 if BULK_WAY else 5, MPS, 0 if BULK_WAY else 4)
VS = bytes([9, 4, 1, 0, 1 if BULK_WAY else 0, 0x0E, 2, 0, 0]) + INPUT + FORMAT
VS += ENDPOINT if BULK_WAY else bytes([9, 4, 1, 1, 1, 0x0E, 2, 0, 0]) + ENDPOINT
BODY = IAD + VC + VS
if MIKRO:
    UNITS = bytes([12, 0x24, 2, 1, 1, 2, 0, 1, 0, 0, 0, 0]) \
        + bytes([8, 0x24, 6, 2, 1, 1, 0x43, 0]) + bytes([9, 0x24, 3, 3, 1, 1, 0, 2, 0])
    # (a microphone, a feature unit with mute, volume and automatic gain, the way to the host)
    BODY = bytes([9, 4, 0, 0, 0, 1, 1, 0, 0]) + bytes([9, 0x24, 1, 0, 1, 9 + len(UNITS), 0, 1, 1]) + UNITS \
        + bytes([9, 4, 1, 0, 0, 1, 2, 0, 0]) + bytes([9, 4, 1, 1, 1, 1, 2, 0, 0]) + bytes([7, 0x24, 1, 3, 1, 1, 0]) \
        + bytes([11, 0x24, 2, 1, 1, 2, 16, 1]) + (16000).to_bytes(3, "little") \
        + struct.pack("<BBBBHBBB", 9, 5, EP, 5, MPS, 4, 0, 0) + bytes([7, 0x25, 1, 1, 0, 0, 0])
CONFIG = bytes([9, 2]) + struct.pack("<H", 9 + len(BODY)) + bytes([2, 1, 0, 0x80, 50]) + BODY

log_file = open(LOG, "a", buffering=1)


def log(*a):
    log_file.write(" ".join(str(x) for x in a) + "\n")


def uncompressed(im):
    """`im` in YUY2 or NV12, brightness 16-235, colours 16-240."""
    w, h = im.size
    y, u, v = im.convert("YCbCr").split()
    y = y.point([16 + (n * 219 + 127) // 255 for n in range(256)]).tobytes()
    u, v = (c.point([16 + (n * 224 + 127) // 255 for n in range(256)]).tobytes() for c in (u, v))
    if WAY == "yuy2":
        out = bytearray(w * h * 2)
        out[0::2], out[1::4], out[3::4] = y, u[0::2], v[0::2]
        return bytes(out)
    pairs = bytearray(w * h // 2)
    for row in range(0, h, 2):
        at = pairs[row // 2 * w:row // 2 * w + w]
        at[0::2], at[1::2] = u[row * w:row * w + w:2], v[row * w:row * w + w:2]
        pairs[row // 2 * w:row // 2 * w + w] = at
    return y + bytes(pairs)


def pictures(size):
    """Eight pictures of `size`, as JPEG files or uncompressed."""
    from PIL import Image, ImageDraw, ImageFont
    w, h = size
    out = []
    for i in range(8):
        im = Image.new("RGB", size, "white")
        d = ImageDraw.Draw(im)
        d.text((w // 12, h * 2 // 5), "KAMERA 4711", fill="black", font=ImageFont.load_default(w // 8))
        x = i * w // 8
        d.rectangle((x, h // 12, x + w // 12, h // 12 + w // 12), fill="#2060d0")
        if RAW:
            out.append(uncompressed(im))
            continue
        b = io.BytesIO()
        im.save(b, "JPEG", quality=60)
        out.append(b.getvalue())
    return out


class Dev:
    def __init__(self, conn):
        self.c, self.lock = conn, threading.Lock()
        self.probe = bytearray(26)
        self.streaming = None       # the running stream's stop event
        self.plugged()
        self.waiting = []           # bulk IN requests: (id, length)
        self.more = threading.Condition()

    def plugged(self):
        self.chosen = BULK_WAY or MIKRO     # the streaming interface got its SET_INTERFACE
        self.level = {1: 1, 2: 0}           # the microphone's mute and volume (1/256 dB)

    def send(self, typ, ident, hdr=b"", data=b""):
        body = hdr + data
        with self.lock:
            head = struct.pack("<III" if typ == HELLO else "<IIQ", typ, len(body), ident)
            self.c.sendall(head + body)

    def describe(self, alt=0):
        self.send(IFACE_INFO, 0, struct.pack("<I", 2) + bytes([0, 1] + [0] * 30) + bytes([CLASS] * 2 + [0] * 30)
                  + bytes([1, 2] + [0] * 30) + bytes(32))
        typ, interval, iface, mps = [255] * 32, [0] * 32, [0] * 32, [0] * 32
        typ[0] = typ[16] = 0
        mps[0] = mps[16] = 64
        if BULK_WAY or alt:
            typ[17], interval[17], iface[17], mps[17] = (2, 0, 1, MPS) if BULK_WAY else (1, 4, 1, MPS)
        self.send(EP_INFO, 0, bytes(typ) + bytes(interval) + bytes(iface) + struct.pack("<32H", *mps))

    # ---------------------------------------------------------------- the camera
    def payloads(self, stop):
        """The payloads of the stream, each with its header; `None` until the next picture is due."""
        size = SIZES.get(self.probe[3], SIZES[1])
        log("KAMEMU start %dx%d" % size)
        pics, n, due = pictures(size), 0, time.time()
        while not stop.is_set():
            pic, fid = pics[n % len(pics)], n & 1
            room = PAYLOAD - 2
            for at in range(0, len(pic), room):
                last = at + room >= len(pic)
                yield bytes([2, 0x80 | (2 if last else 0) | fid]) + pic[at:at + room]
            n, due = n + 1, due + 1 / fps(self.probe[3])
            while time.time() < due and not stop.is_set():
                yield None
        log("KAMEMU stop", n)

    def sound(self, stop):
        """The microphone: 16 frames a millisecond."""
        log("KAMEMU start mikro")
        n = 0
        while not stop.is_set():
            top = 0 if self.level[1] else 500 * 10 ** (self.level[2] / 256 / 20)
            yield struct.pack("<16h", *(int(top * math.sin(math.tau * 440 * (n + i) / 16000)) for i in range(16)))
            n += 16
        log("KAMEMU stop", n)

    def knob(self, rtype, req, what, index, data, reply):
        """The feature unit of the microphone (mute 1, volume 2) and the rate of its endpoint."""
        if (rtype, req, index) == (0x21, 1, 0x0200) and what in self.level:
            self.level[what] = int.from_bytes(data, "little", signed=True)
            log("KAMEMU mikro", "mute" if what == 1 else "volume", self.level[what])
            return reply(0)
        volume = {0x81: self.level[2], 0x82: 0, 0x83: 39 * 256, 0x84: 256}
        if (rtype, index, what) == (0xA1, 0x0200, 2) and req in volume:
            return reply(0, struct.pack("<h", volume[req]))
        return reply(0 if rtype == 0x22 else 4)

    def iso(self, stop):
        begin, sent = time.time(), 0
        for p in (self.sound if MIKRO else self.payloads)(stop):
            # one packet a millisecond, an empty one between the pictures
            self.send(ISO, sent, struct.pack("<BBH", EP, 0, len(p or b"")), p or b"")
            sent += 1
            ahead = begin + sent / 1000 - time.time()
            if ahead > 0.005:
                time.sleep(ahead)

    def bulk(self, stop):
        for p in self.payloads(stop):
            if p is None:
                time.sleep(0.002)
                continue
            # a payload goes over as many requests as it needs (the host's transfers may be smaller)
            while p is not None and not stop.is_set():
                with self.more:
                    if not self.waiting:
                        self.more.wait(0.1)
                        continue
                    ident, want = self.waiting.pop(0)
                part, p = p[:want], p[want:] or None
                self.send(BULK, ident, struct.pack("<BBHIH", EP, 0, len(part) & 0xffff, 0, len(part) >> 16), part)

    def start(self):
        self.stop()
        self.streaming = threading.Event()
        threading.Thread(target=self.quiet, args=(self.bulk if BULK_WAY else self.iso, self.streaming), daemon=True).start()

    def quiet(self, run, stop):
        try:
            run(stop)
        except OSError as e:
            log("KAMEMU stream ended", e)

    def stop(self):
        if self.streaming:
            self.streaming.set()
        self.streaming = None

    # ---------------------------------------------------------------- usbredir messages
    def control(self, ident, hdr, data):
        ep, req, rtype, _, value, index, length = struct.unpack("<BBBBHHH", hdr)

        def reply(status, d=b""):
            n = len(d) if rtype & 0x80 else length
            self.send(CONTROL, ident, struct.pack("<BBBBHHH", ep, req, rtype, status, value, index, n), d)

        if rtype == 0x80 and req == 6:
            d = {1: DEVICE, 2: CONFIG}.get(value >> 8)
            return reply(0, d[:length]) if d else reply(4)
        if rtype == 0x80 and req == 0:
            return reply(0, b"\0\0"[:length])
        if MIKRO and rtype & 0x60:
            return self.knob(rtype, req, value >> 8, index, data, reply)
        if rtype & 0x7f == 0x21 and not self.chosen:
            log("KAMEMU refused before SET_INTERFACE", hex(rtype), req, value)
            return reply(4)
        if rtype == 0x21 and req == 1 and index & 0xff == 1 and value >> 8 in (1, 2):
            self.probe[:len(data)] = data[:26]
            self.probe[2] = 1
            self.probe[3] = self.probe[3] if self.probe[3] in SIZES else 1
            w, h = SIZES[self.probe[3]]
            self.probe[4:8] = struct.pack("<I", 10**7 // fps(self.probe[3]))
            self.probe[18:26] = struct.pack("<II", int(w * h * RAW) if RAW else 1 << 18, PAYLOAD)
            reply(0)
            if value >> 8 == 2 and BULK_WAY:  # (a bulk camera has no setting to select: the commit starts it)
                self.start()
            return None
        if rtype == 0xA1 and req == 0x81 and value >> 8 in (1, 2):
            return reply(0, bytes(self.probe)[:length])
        if rtype == 0x02 and req == 1:  # CLEAR_FEATURE of the endpoint: how a bulk stream ends
            self.stop()
            return reply(0)
        log("KAMEMU control stalled", hex(rtype), req, value, index, length)
        return reply(4)

    def handle(self, typ, ident, body):
        if typ == HELLO:
            self.describe()
            self.send(CONNECT, 0, struct.pack("<BBBBHHH", 2, 0xEF, 2, 1, 0x0A12, 0x0002, 0x0100))
        elif typ == CONTROL:
            self.control(ident, body[:10], body[10:])
        elif typ == SET_CONFIG:
            self.describe()
            self.send(CONFIG_STATUS, ident, bytes([0, body[0]]))
        elif typ == GET_CONFIG:
            self.send(CONFIG_STATUS, ident, bytes([0, 1]))
        elif typ == SET_ALT:
            self.stop()
            self.chosen |= body[0] == 1
            self.describe(body[1] if body[0] == 1 else 0)
            self.send(ALT_STATUS, ident, bytes([0, body[0], body[1]]))
        elif typ == GET_ALT:
            self.send(ALT_STATUS, ident, bytes([0, body[0], 0]))
        elif typ == START_ISO:
            self.send(ISO_STATUS, ident, bytes([0, body[0]]))
            self.start()
        elif typ == STOP_ISO:
            self.stop()
            self.send(ISO_STATUS, ident, bytes([0, body[0]]))
        elif typ == BULK:
            ep, _, low, _, high = struct.unpack("<BBHIH", body[:10])
            with self.more:
                self.waiting.append((ident, low | high << 16))
                self.more.notify()
        elif typ == CANCEL:
            with self.more:
                gone = [w for w in self.waiting if w[0] == ident]
                self.waiting = [w for w in self.waiting if w[0] != ident]
            for _ in gone:
                self.send(BULK, ident, struct.pack("<BBHIH", EP, 1, 0, 0, 0))
        elif typ == RESET:
            self.stop()
            self.plugged()
        else:
            log("KAMEMU unknown message", typ)

    def run(self):
        self.send(HELLO, 0, b"ultar kamera-usb 1".ljust(64, b"\0") + struct.pack("<I", CAPS))
        buf = b""
        while True:
            d = self.c.recv(65536)
            if not d:
                return
            buf += d
            while len(buf) >= 16:
                typ, length = struct.unpack("<II", buf[:8])
                # QEMU's hello comes before the capabilities are known: 32-bit id there
                hdr = 12 if typ == HELLO else 16
                if len(buf) < hdr + length:
                    break
                ident = struct.unpack("<I" if hdr == 12 else "<Q", buf[8:hdr])[0]
                body, buf = buf[hdr:hdr + length], buf[hdr + length:]
                self.handle(typ, ident, body)


if os.path.exists(SOCK):
    os.unlink(SOCK)
srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
srv.bind(SOCK)
srv.listen(1)
log("KAMEMU listening", WAY)
while True:
    conn, _ = srv.accept()
    log("KAMEMU QEMU connected")
    dev = Dev(conn)
    try:
        dev.run()
    except OSError as e:
        log("KAMEMU connection ended", e)
    dev.stop()
