#!/usr/bin/env python3
"""Asks a QEMU VNC server for another desktop size (RFB SetDesktopSize, as a viewer does when its
window is resized): QEMU passes the wish to the display device – virtio-gpu raises its "display
changed" event.
   vnc-resize.py <vnc unix socket> <log to wait on> <text to wait for> <width> <height> [<seconds to stay>
                 [<text to wait for then> <width> <height>]]   (0 0: the viewer's window is closed)"""
import socket, struct, sys, time

sock_path, log, marker, width, height = sys.argv[1], sys.argv[2], sys.argv[3].encode(), int(sys.argv[4]), int(sys.argv[5])


def need(s, n):
    data = b""
    while len(data) < n:
        part = s.recv(n - len(data))
        if not part:
            raise SystemExit("vnc-resize: server closed the connection")
        data += part
    return data


def wait(text):
    end = time.time() + 300
    while time.time() < end:
        try:
            if text in open(log, "rb").read():
                return
        except OSError:
            pass
        time.sleep(0.2)
    raise SystemExit("vnc-resize: marker not seen")


def ask(s, width, height):
    s.sendall(struct.pack(">BxHHBx", 251, width, height, 1) + struct.pack(">IHHHHI", 0, 0, 0, width, height, 0))
    print(f"vnc-resize: asked for {width}x{height}", flush=True)


wait(marker)  # the guest's driver must be up, or the wish is only its first display info
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(sock_path)
s.sendall(need(s, 12))  # protocol version: agree with the server's
kinds = need(s, need(s, 1)[0])
if 1 not in kinds:
    raise SystemExit("vnc-resize: server wants authentication")
s.sendall(b"\x01")
if struct.unpack(">I", need(s, 4))[0] != 0:
    raise SystemExit("vnc-resize: security handshake failed")
s.sendall(b"\x01")  # shared session
init = need(s, 24)
need(s, struct.unpack(">I", init[20:24])[0])
s.sendall(struct.pack(">BxHii", 2, 2, 0, -308))  # encodings: raw, ExtendedDesktopSize
time.sleep(0.5)
ask(s, width, height)
if len(sys.argv) > 9:
    wait(sys.argv[7].encode())
    time.sleep(3)
    ask(s, int(sys.argv[8]), int(sys.argv[9]))
time.sleep(float(sys.argv[6]) if len(sys.argv) > 6 else 20)  # stay: a viewer that leaves takes its wish along
