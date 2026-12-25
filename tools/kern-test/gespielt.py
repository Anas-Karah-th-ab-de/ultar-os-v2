"""Networks played by a script at the cards of a QEMU machine: each `Net` is a cable (`-netdev stream` over a Unix socket) with a
router, a DHCP and a name server at its end, and everything beyond the router answers too ("the internet"). No root, nothing
of the computer's own network is touched. Used by karten-e2e.py and hotspot-e2e.py.

What a net saw is kept: `net.seen` (sender, destination, protocol, ports), `net.asked` (names asked for). `net.tcp[port]` and
`net.udp[port]` say what answers there: a function of the bytes that came."""
import os
import select
import socket
import struct
import subprocess
import threading
import time

CODE, VARS = "/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_VARS_4M.fd"
FIN, SYN, RST, PSH, ACK = 1, 2, 4, 8, 16


def ip(text):
    return socket.inet_aton(text)


def checksum(data):
    data += b"\0" * (len(data) % 2)
    total = sum(struct.unpack(f">{len(data) // 2}H", data))
    while total >> 16:
        total = (total & 0xffff) + (total >> 16)
    return ~total & 0xffff


def ipv4(src, dst, proto, body):
    head = struct.pack(">BBHHHBBH4s4s", 0x45, 0, 20 + len(body), 0, 0, 64, proto, 0, ip(src), ip(dst))
    return head[:10] + struct.pack(">H", checksum(head)) + head[12:] + body


def udp(src, dst, sport, dport, data):
    u = struct.pack(">4H", sport, dport, 8 + len(data), 0) + data
    c = checksum(ip(src) + ip(dst) + struct.pack(">2H", 17, len(u)) + u) or 0xffff
    return ipv4(src, dst, 17, u[:6] + struct.pack(">H", c) + u[8:])


def tcp(src, dst, sport, dport, seq, ack, flags, data=b""):
    t = struct.pack(">HHIIBBHHH", sport, dport, seq & 0xffffffff, ack & 0xffffffff, 5 << 4, flags, 60000, 0, 0) + data
    c = checksum(ip(src) + ip(dst) + struct.pack(">2H", 6, len(t)) + t)
    return ipv4(src, dst, 6, t[:16] + struct.pack(">H", c) + t[18:])


class Net:
    """`base`: the first three numbers of its network; the router is .1, the machine gets .50."""

    def __init__(self, name, base, work, zone=None, dns=None):
        self.name, self.base, self.zone = name, base, zone or {}
        self.router, self.guest, self.dns = base + ".1", base + ".50", dns or base + ".1"
        self.mac = bytes([2, 0, 0, 0, 1, sum(name.encode()) & 255])
        self.path = f"{work}/{name}.sock"
        self.seen, self.asked, self.tcp, self.udp, self.leases = [], [], {}, {53: self.names}, 0
        self.peers, self.machine_mac, self.sock, self.echoes = {}, None, None, 0
        self.answers = {}  # (address, port) of a question from outside -> flags of the answer
        self.listen = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.listen.bind(self.path)
        self.listen.listen(1)
        threading.Thread(target=self.run, daemon=True).start()

    def netdev(self, number):
        return f"stream,id=n{number},server=off,addr.type=unix,addr.path={self.path}"

    def run(self):
        try:
            self.sock, _ = self.listen.accept()
            had = b""
            while more := self.sock.recv(1 << 18):
                had += more
                while len(had) >= 4 and len(had) >= 4 + (n := struct.unpack(">I", had[:4])[0]):
                    self.frame(had[4:4 + n])
                    had = had[4 + n:]
        except OSError:
            pass  # the machine is gone

    def send(self, frame):
        frame = frame.ljust(60, b"\0")
        self.sock.sendall(struct.pack(">I", len(frame)) + frame)

    def packet(self, p):
        self.send((self.machine_mac or b"\xff" * 6) + self.mac + b"\x08\x00" + p)

    def frame(self, f):
        if f[12:14] == b"\x08\x06" and len(f) >= 42:
            return self.arp(f)
        if f[12:14] != b"\x08\x00":
            return
        self.machine_mac = f[6:12]
        p = f[14:14 + struct.unpack(">H", f[16:18])[0]]
        head = (p[0] & 15) * 4
        src, dst, body = socket.inet_ntoa(p[12:16]), socket.inet_ntoa(p[16:20]), p[head:]
        ports = struct.unpack(">2H", body[:4]) if p[9] in (6, 17) else (0, 0)
        self.seen.append((src, dst, p[9], *ports))
        if p[9] == 17 and ports[1] == 67:
            self.dhcp(body[8:])
        elif p[9] == 17 and (answer := self.udp.get(ports[1])):
            if (a := answer(body[8:])) is not None:
                self.packet(udp(dst, src, ports[1], ports[0], a))
        elif p[9] == 6:
            self.segment(src, dst, *ports, body)
        elif p[9] == 1 and body[0] == 0:
            self.echoes += 1
        elif p[9] == 1 and body[0] == 8:
            echo = b"\0\0\0\0" + body[4:]
            self.packet(ipv4(dst, src, 1, echo[:2] + struct.pack(">H", checksum(echo)) + echo[4:]))

    def arp(self, f):
        asks, target = f[21] == 1, socket.inet_ntoa(f[38:42])
        if asks and target != self.guest and target.startswith(self.base + ".") and f[28:32] != f[38:42]:
            self.send(f[6:12] + self.mac + f[12:20] + b"\0\2" + self.mac + ip(target) + f[22:32])

    def segment(self, src, dst, sport, dport, t):
        """A small TCP: takes connections on `self.tcp`, answers what comes, closes when the other side does."""
        seq, ack = struct.unpack(">2I", t[4:12])
        flags, data, key = t[13], t[(t[12] >> 4) * 4:], (src, sport, dst, dport)
        if (dst, dport) in self.answers:  # an answer to `knocks`
            self.answers[(dst, dport)] = flags
            return
        say = lambda f, data=b"": self.packet(tcp(dst, src, dport, sport, self.peers[key][0], self.peers[key][1], f, data))
        if flags & SYN:
            if dport in self.tcp:
                self.peers[key] = [1000, seq + 1]
                say(SYN | ACK)
                self.peers[key][0] += 1
            return
        if key not in self.peers or flags & RST:
            return
        if seq & 0xffffffff != self.peers[key][1] & 0xffffffff or not data and not flags & FIN:
            return
        self.peers[key][1] += len(data) + (flags & FIN)
        answer = self.tcp[dport](data) if data else b""
        say(ACK | PSH if answer else ACK, answer)
        self.peers[key][0] += len(answer)
        if flags & FIN:
            say(FIN | ACK)
            self.peers[key][0] += 1

    def names(self, q):
        """The name server: `self.zone`, else "no such name"."""
        at, labels = 12, []
        while q[at]:
            labels.append(q[at + 1:at + 1 + q[at]].decode())
            at += 1 + q[at]
        name, kind = ".".join(labels).lower(), struct.unpack(">H", q[at + 1:at + 3])[0]
        self.asked.append(name)
        found = self.zone.get(name)
        head = q[:2] + (b"\x81\x80" if found else b"\x81\x83") + b"\0\1" + (b"\0\1" if found and kind == 1 else b"\0\0") + b"\0\0\0\0"
        record = b"\xc0\x0c\0\1\0\1\0\0\0\x3c\0\4" + ip(found) if found and kind == 1 else b""
        return head + q[12:at + 5] + record

    def dhcp(self, d):
        options, p = {}, 240
        while p + 1 < len(d) and d[p] != 255:
            options[d[p]] = d[p + 2:p + 2 + d[p + 1]]
            p += 2 + d[p + 1]
        kind = {1: 2, 3: 5}.get(options.get(53, b"\0")[0])
        if not kind:
            return
        self.leases += kind == 5
        m = bytearray(240)
        m[0:3], m[4:8], m[16:20], m[20:24] = b"\2\1\6", d[4:8], ip(self.guest), ip(self.router)
        m[28:34], m[236:240] = d[28:34], b"\x63\x82\x53\x63"
        for option, value in ((53, bytes([kind])), (54, ip(self.router)), (1, ip("255.255.255.0")), (3, ip(self.router)),
                              (6, ip(self.dns)), (51, struct.pack(">I", 3600))):
            m += bytes([option, len(value)]) + value
        self.send(b"\xff" * 6 + self.mac + b"\x08\x00" + udp(self.router, "255.255.255.255", 67, 68, bytes(m) + b"\xff"))

    def knocks(self, port, source=None, wait=1.5):
        """Somebody of this network opens a connection to the machine; the flags of the answer, or None."""
        source, sport = source or self.base + ".77", 30000 + int(time.time() * 1000) % 20000
        self.answers[(source, sport)] = None
        self.packet(tcp(source, self.guest, sport, port, 5000, 0, SYN))
        end = time.time() + wait
        while time.time() < end and self.answers[(source, sport)] is None:
            time.sleep(0.02)
        return self.answers.pop((source, sport))


    def pings(self, wait=1.5):
        """Whether the machine answers an echo request from this network."""
        had, echo = self.echoes, b"\x08\0\0\0\0\1\0\1"
        echo = echo[:2] + struct.pack(">H", checksum(echo)) + echo[4:]
        self.packet(ipv4(self.base + ".77", self.guest, 1, echo))
        end = time.time() + wait
        while time.time() < end and self.echoes == had:
            time.sleep(0.02)
        return self.echoes > had

    def saw(self, dst):
        """Whether anything went out here to `dst`."""
        return any(s[1] == dst for s in self.seen)


class Machine:
    """A QEMU machine with one card per net, in their order; `do` runs a command at its console."""

    def __init__(self, image, nets, work, memory=1024):
        variables = work + "/vars.fd"
        subprocess.run(["cp", VARS, variables], check=True)
        kvm = ["-enable-kvm", "-cpu", "host"] if os.access("/dev/kvm", os.W_OK) else ["-cpu", "max,+smep,+smap"]
        cards = [a for i, n in enumerate(nets) for a in ("-netdev", n.netdev(i), "-device", f"virtio-net-pci,netdev=n{i}")]
        self.p = subprocess.Popen(
            ["qemu-system-x86_64", "-machine", "q35", "-m", str(memory), "-smp", "2", *kvm, "-display", "none", "-no-reboot",
             "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}", "-drive", f"if=pflash,format=raw,file={variables}",
             "-drive", f"file={image},if=virtio,format=raw,snapshot=on", *cards, "-serial", "stdio"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.text, self.all = "", ""
        os.set_blocking(self.p.stdout.fileno(), False)

    def until(self, what, seconds):
        end = time.time() + seconds
        while time.time() < end and what not in self.text:
            if select.select([self.p.stdout], [], [], 0.2)[0]:
                b = os.read(self.p.stdout.fileno(), 65536)
                if not b:
                    break
                self.text += b.decode("utf-8", "replace")
                self.all += b.decode("utf-8", "replace")
        return what in self.text

    def say(self, line):
        self.p.stdin.write(line.encode() + b"\n")
        self.p.stdin.flush()

    def do(self, command, until, seconds=60):
        """Types `command`, waits for `until`; what was printed."""
        self.text = ""
        self.say(command)
        self.until(until, seconds)
        return self.text


def boot(image, nets, work, seconds=90, memory=1024):
    """The machine with an address from every net that has a DHCP server."""
    m = Machine(image, nets, work, memory)
    m.until("ultar-kern", seconds) and m.until("> ", 20)
    end = time.time() + 30
    while time.time() < end and not all(n.leases for n in nets):
        m.until("\0", 0.3)
    m.until("\0", 3)  # the kernel asks whether somebody has the address before it uses it
    return m
