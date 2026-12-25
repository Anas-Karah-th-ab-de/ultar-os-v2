#!/usr/bin/env python3
"""A switch that wants a sign-in (802.1X, OFFEN-PLAN 8.5) at the cable of a QEMU machine with the system's own services. This
script is the switch; the server behind it is the tests' own (`system/core/ultar-eap/examples/eap-partner.rs`, checked against
wpa_supplicant by eap-partner.sh). Until the server lets the device in nothing passes but the frames of the sign-in, then a DHCP
server answers. In the machine `dienstetest --cable` goes the ways that must fail and the one that must not.

   eap-kabel.py <esp.img> <server program> <tls|peap|ttls> <1.2|1.3> [--wrong]        (--wrong: the server knows another password)

Right is: `DIENSTE: ALLES OK` inside; at the cable no address was used before the sign-in, one was after it, and neither the
person's name nor the password was ever to be read there. Last line `EAP-KABEL: ALLES OK` or `EAP-KABEL: FEHLER …`."""
import importlib.util
import os
import re
import select
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time


def load(name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), os.path.join(HERE, name + ".py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


HERE = os.path.dirname(os.path.abspath(__file__))
dhcp, tcp, eap = load("dhcp-konflikt"), load("tcp-verlust"), load("eap-partner")


class Switch(dhcp.Net):
    """The other end of the cable; `server`: the program that knows who may come in."""

    def __init__(self, work, server):
        self.path, self.server, self.open = work + "/n.sock", server, False
        self.said, self.next, self.used = [], dhcp.FREE, []
        self.held, self.before, self.after, self.seen, self.times = 0, set(), set(), b"", 0
        self.listen = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.listen.bind(self.path)
        self.listen.listen(1)
        threading.Thread(target=self.run, daemon=True).start()

    def netdev(self):
        return f"stream,id=n,server=off,addr.type=unix,addr.path={self.path}"

    def send(self, frame):
        frame = frame.ljust(60, b"\0")
        self.sock.sendall(struct.pack(">I", len(frame)) + frame)

    def run(self):
        try:
            self.carry_all()
        except OSError:
            pass  # the machine or the server is gone: the end of the run

    def carry_all(self):
        self.sock, _ = self.listen.accept()
        had = b""
        while True:
            ready, _, _ = select.select([self.sock, self.server], [], [])
            if self.server in ready:
                for f in self.server.says():
                    self.send(eap.GROUP + dhcp.MY_MAC + b"\x88\x8e" + f)
                if self.server.key and not self.open:
                    self.open = True
                    self.say("the device is let in")
            if self.sock in ready:
                more = self.sock.recv(1 << 18)
                if not more:
                    return
                had += more
                while len(had) >= 4 and len(had) >= 4 + (n := struct.unpack(">I", had[:4])[0]):
                    self.carry(had[4:4 + n])
                    had = had[4 + n:]

    def carry(self, f):
        self.seen += f
        if f[12:14] == b"\x88\x8e":
            if f[15] == 1:  # EAPOL-Start: from the beginning
                self.open, self.server.key, self.times = False, None, self.times + 1
            return self.server.told(f[14:])
        address = socket.inet_ntoa(f[26:30]) if f[12:14] == b"\x08\x00" else socket.inet_ntoa(f[28:32])
        if f[12:14] in (b"\x08\x00", b"\x08\x06"):
            (self.after if self.open else self.before).add(address)
        if not self.open:
            self.held += 1
        elif f[12:14] == b"\x08\x06" and len(f) >= 42:
            self.arp(f)
        elif f[12:14] == b"\x08\x00" and f[23] == 17:
            self.udp(f)


def main():
    image, program, method, version, *more = sys.argv[1:]
    with tempfile.TemporaryDirectory() as work:
        server = eap.Partner(program, method, version, work, *more)
        copy = work + "/esp.img"
        subprocess.run(["cp", image, copy], check=True)
        subprocess.run(["mmd", "-i", copy, "::/kabel"], check=True)
        for name in ("ca.pem", "other.pem", "device.pem", "device.key"):
            subprocess.run(["mcopy", "-i", copy, f"{work}/{name}", "::/kabel/"], check=True)
        switch = Switch(work, server)
        m = tcp.Machine(copy, switch, work)
        try:
            m.until("> ", 90)
            m.text = ""
            m.p.stdin.write(b"/bin/dienstetest --bin /bin --work /tmp/dienste --group-root /sys/fs/cgroup "
                            b"--cable /kabel --method " + method.encode() + b"\n")
            m.p.stdin.flush()
            m.until("DIENSTE: ALLES OK", 400) or m.until("DIENSTE: FEHLER", 1)
            m.until("\n>", 2)
        finally:
            m.p.kill()
            server.end()
    if log := os.environ.get("LOG"):
        with open(log, "w") as f:
            f.write(m.text)
    for line in m.text.splitlines():
        if re.search(r"KABEL:|DIENSTE: (ALLES|FEHLER)|rechte|\[filter\].*verweigert|PANIK", line):
            print("  " + line.strip()[:220])
    wrong = []
    if "DIENSTE: ALLES OK" not in m.text:
        wrong.append("the services' own check")
    if re.search(r"\[filter\].*verweigert|PANIK", m.text):
        wrong.append("a refused system call or a panic")
    if switch.before - {"0.0.0.0"}:
        wrong.append(f"an address was used before the sign-in: {switch.before}")
    if dhcp.FREE not in switch.after:
        wrong.append("no address after the sign-in")
    if not switch.held or not switch.times:
        wrong.append("nothing was held back: the check proves nothing")
    for what in (["Sesam", eap.USER.split("@")[0]] if method != "tls" else []):
        if what.encode() in switch.seen:
            wrong.append(f"to be read at the cable: {what}")
    print(f"  switch: {switch.times} sign-ins begun, {switch.held} frames held back, addresses before {sorted(switch.before)}, "
          f"after {sorted(switch.after)}")
    print("EAP-KABEL: " + ("FEHLER " + "; ".join(wrong) if wrong else "ALLES OK"))
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
