#!/usr/bin/env python3
"""Two Ultar machines in one network find each other, pair and exchange files (OFFEN-PLAN 6.2): this script is the
network – the frames of both QEMU cards come as UDP datagrams (`-netdev dgram`), go to the other machine, and a small
DHCP server gives each an address. Neither machine is told the other's address; meshpaar (ultar-mesh example) runs on
both and is explained there. The common network is each machine's second card: the first one is its way to the internet,
as with a cable to one network and Wi-Fi to the other (two installed devices never found each other, 25.12.2026).

   verbund-zwei.py <esp.img with /bin/meshpaar and /bin/ultar-mesh> [<log prefix>]

Right is: both say `MESHPAAR: ALLES OK`, no frame between them carried the files' content in the clear, and when the
second machine then loses its power the first one notices it (nothing ends the connection; Ultar's kernel does not look
by itself). Last line `VERBUND-ZWEI: ALLES OK` or `VERBUND-ZWEI: FEHLER …`."""
import os
import re
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

SERVER, MY_MAC = "192.0.2.1", bytes.fromhex("020000000001")
MARK = b"NUR-FUER-DAS-ANDERE-GERAET-"
CODE, VARS = "/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_VARS_4M.fd"
WAIT = float(os.environ.get("WAIT", "600"))
PROMPT = rb"ultar-kern[^\n>]*> "


def ip(text):
    return socket.inet_aton(text)


def checksum(data):
    data += b"\0" * (len(data) % 2)
    total = sum(struct.unpack(f">{len(data) // 2}H", data))
    while total >> 16:
        total = (total & 0xffff) + (total >> 16)
    return ~total & 0xffff


class Port:
    """The network's end of one machine's cable."""

    def __init__(self, number):
        self.address = f"192.0.2.{50 + number}"
        self.mac = f"52:54:00:00:00:{number:02x}"
        # (an address only once the first card has its own: the card that is first stays the way out)
        self.open = False
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4 << 20)
        self.sock.bind(("127.0.0.1", 0))
        free = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        free.bind(("127.0.0.1", 0))
        self.guest = free.getsockname()
        free.close()

    def netdev(self):
        return (f"dgram,id=n,local.type=inet,local.host=127.0.0.1,local.port={self.guest[1]},"
                f"remote.type=inet,remote.host=127.0.0.1,remote.port={self.sock.getsockname()[1]}")

    def send(self, frame):
        try:
            self.sock.sendto(frame.ljust(60, b"\0"), self.guest)
        except OSError:
            pass  # that machine is not there (yet)


class Net:
    def __init__(self):
        self.ports = [Port(0), Port(1)]
        self.between, self.clear, self.broadcasts = 0, 0, 0
        for n in (0, 1):
            threading.Thread(target=self.run, args=(self.ports[n], self.ports[1 - n]), daemon=True).start()

    def run(self, port, other):
        while True:
            try:
                f = port.sock.recv(65536)
            except OSError:
                continue
            if self.mine(port, f):
                continue
            if f[12:14] == b"\x08\x00":
                self.between += 1
                self.clear += MARK in f
                self.broadcasts += f[:6] == b"\xff" * 6
            other.send(f)

    def mine(self, port, f):
        """DHCP, and ARP for the server: answered here."""
        if f[12:14] == b"\x08\x06" and f[38:42] == ip(SERVER):
            port.send(f[6:12] + MY_MAC + f[12:20] + b"\0\2" + MY_MAC + ip(SERVER) + f[22:32])
            return True
        if f[12:14] != b"\x08\x00" or f[23] != 17:
            return False
        begin = 14 + (f[14] & 15) * 4
        if struct.unpack(">H", f[begin + 2:begin + 4])[0] != 67:
            return False
        d, p, kind = f[begin + 8:], 240, 0
        while p + 1 < len(d) and d[p] != 255:
            if d[p] == 53:
                kind = d[p + 2]
            p += 2 + d[p + 1]
        if kind in (1, 3) and port.open:
            self.lease(port, d, 2 if kind == 1 else 5)
        return True

    def lease(self, port, d, kind):
        m = bytearray(240)
        m[0:3], m[4:8], m[16:20], m[20:24] = b"\2\1\6", d[4:8], ip(port.address), ip(SERVER)
        m[28:34], m[236:240] = d[28:34], b"\x63\x82\x53\x63"
        # (no router: a card with one would be the way out instead of the first one, whose network names none either)
        for option, value in ((53, bytes([kind])), (54, ip(SERVER)), (1, ip("255.255.255.0")), (6, ip(SERVER)),
                              (51, struct.pack(">I", 3600))):
            m += bytes([option, len(value)]) + value
        m += b"\xff"
        udp = struct.pack(">4H", 67, 68, 8 + len(m), 0) + m
        head = struct.pack(">BBHHHBBH4s4s", 0x45, 0, 20 + len(udp), 0, 0, 64, 17, 0, ip(SERVER), b"\xff" * 4)
        head = head[:10] + struct.pack(">H", checksum(head)) + head[12:]
        port.send(b"\xff" * 6 + MY_MAC + b"\x08\x00" + head + udp)


class Machine:
    def __init__(self, image, port, work, name):
        self.out, self.name = bytearray(), name
        subprocess.run(["cp", VARS, f"{work}/{name}.fd"], check=True)
        accel = ["-accel", "kvm"] if os.access("/dev/kvm", os.R_OK | os.W_OK) else []
        self.p = subprocess.Popen(
            ["qemu-system-x86_64", "-machine", "q35", *accel, "-m", "1024", "-smp", "2", "-cpu", "max", "-display", "none",
             "-no-reboot", "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}", "-drive",
             f"if=pflash,format=raw,file={work}/{name}.fd", "-drive", f"file={image},if=none,id=b,format=raw,snapshot=on",
             "-device", "virtio-blk-pci,drive=b", "-netdev", "user,id=weg,restrict=on", "-device", "virtio-net-pci,netdev=weg",
             "-netdev", port.netdev(), "-device", f"virtio-net-pci,netdev=n,mac={port.mac}", "-serial", "stdio"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for piece in iter(lambda: self.p.stdout.read1(4096), b""):
            self.out.extend(piece)

    def wait(self, pattern, limit):
        end = time.time() + limit
        while time.time() < end:
            found = re.search(pattern, bytes(self.out))
            if found:
                return found
            if self.p.poll() is not None:
                break
            time.sleep(0.5)
        return None

    def order(self, line):
        self.p.stdin.write(line.encode() + b"\r")
        self.p.stdin.flush()

    def card(self, name, right, limit=240):
        """Whether the state of its network card `name` becomes `right`; asked again only at its next prompt (what is
        typed while it still answers loses its beginning)."""
        end = time.time() + limit
        while time.time() < end and self.p.poll() is None:
            start = len(self.out)
            self.order(f"cat /sys/class/net/{name}/ultar_ipv4")
            while time.time() < end and not re.search(PROMPT, bytes(self.out[start:])):
                time.sleep(0.1)
            if re.search(right, bytes(self.out[start:])):
                return True
            time.sleep(1)
        return False


def play(table, bag, net):
    """What went wrong, or nothing."""
    for machine, port in ((table, net.ports[0]), (bag, net.ports[1])):
        if not machine.wait(PROMPT, 180):
            return f"{machine.name} did not start"
        way_out = rb"active=1\s[\s\S]*address=10\.0\.2\."
        if not machine.card("eth0", way_out):
            return f"{machine.name}: its first card is not the way out"
        port.open = True
        if not machine.card("eth1", b"address=" + port.address.encode()):
            return f"{machine.name} has no address in the common network"
        if not machine.card("eth0", way_out, 10):
            return f"{machine.name}: its first card is not the way out any more"
    table.order("/bin/meshpaar zeigt")
    code = table.wait(rb"MESHPAAR CODE (\d{6})", 120)
    if not code:
        return "no pairing code"
    bag.order(f"/bin/meshpaar nimmt {code.group(1).decode()}")
    for machine in (bag, table):
        verdict = machine.wait(rb"MESHPAAR: (ALLES OK|FEHLER[^\r\n]*)", WAIT)
        if not verdict or verdict.group(1) != b"ALLES OK":
            return f"{machine.name}: {verdict.group(1).decode('utf-8', 'replace') if verdict else 'no verdict'}"
        if re.search(rb"(?i)kernel panic|PANIK", bytes(machine.out)):
            return f"{machine.name}: kernel stop"
    if net.clear:
        return f"{net.clear} frames carried the files in the clear"
    if net.broadcasts == 0 or net.between < 1000:
        return f"the network saw {net.between} frames, {net.broadcasts} broadcasts"
    bag.p.kill()
    gone = table.wait(rb"MESHPAAR WEG: (nach|FEHLER)", 180)
    if not gone or gone.group(1) != b"nach":
        return f"{table.name} still takes {bag.name} for connected, whose power went"
    return ""


def main():
    net = Net()
    with tempfile.TemporaryDirectory() as work:
        table = Machine(sys.argv[1], net.ports[0], work, "tisch")
        bag = Machine(sys.argv[1], net.ports[1], work, "tasche")
        try:
            wrong = play(table, bag, net)
        finally:
            for machine in (table, bag):
                machine.p.kill()
                machine.p.wait()
    for machine in (table, bag):
        text = bytes(machine.out).decode("utf-8", "replace")
        if len(sys.argv) > 2:
            with open(f"{sys.argv[2]}-{machine.name}.log", "w", encoding="utf-8") as log:
                log.write(text)
        for line in text.splitlines():
            if "MESHPAAR" in line and "/bin/" not in line:
                print(f"[{machine.name}] {line.strip()}")
    print(f"[netz] {net.between} IP-Rahmen zwischen den Geräten, {net.broadcasts} an alle, {net.clear} mit Klartext")
    print("VERBUND-ZWEI: " + (f"FEHLER {wrong}" if wrong else "ALLES OK"))
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
