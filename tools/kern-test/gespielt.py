"""Networks played by a script at the cards of a QEMU machine: each `Net` is a cable (`-netdev stream` over a Unix socket) with a
router, a DHCP and a name server at its end, and everything beyond the router answers too ("the internet"). No root, nothing
of the computer's own network is touched. Used by karten-e2e.py and hotspot-e2e.py.

What a net saw is kept: `net.seen` (sender, destination, protocol, ports), `net.asked` (names asked for). `net.tcp[port]` and
`net.udp[port]` say what answers there: a function of the bytes that came. The other way round, `Guests` is a cable whose
devices (`Device`) get their address and their way out from the machine."""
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


def sound(p):
    """Whether every checksum of an IPv4 packet is right (a UDP datagram may have none)."""
    head = (p[0] & 15) * 4
    body, proto = p[head:], p[9]
    pseudo = p[12:20] + struct.pack(">2H", proto, len(body)) if proto in (6, 17) else b""
    none = proto == 17 and body[6:8] == b"\0\0"
    return checksum(p[:head]) == 0 and (none or proto not in (1, 6, 17) or checksum(pseudo + body) == 0)


class Cable:
    """One end of a cable to a card of the machine; `frame` gets what comes, once per frame."""

    def __init__(self, name, work):
        self.name, self.sock, self.path = name, None, f"{work}/{name}.sock"
        self.leases, self.damaged = 0, []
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
                    self.play(had[4:4 + n])
                    had = had[4 + n:]
        except OSError:
            pass  # the machine is gone

    def play(self, frame):
        """A frame this cable cannot make sense of is kept in `damaged`, too: it must not end the cable."""
        try:
            self.frame(frame)
        except (IndexError, KeyError, ValueError, struct.error) as e:
            self.damaged.append((repr(e), frame))

    def send(self, frame):
        frame = frame.ljust(60, b"\0")
        self.sock.sendall(struct.pack(">I", len(frame)) + frame)

    def look(self, p):
        """A packet of the machine with a wrong checksum is kept in `damaged`."""
        if not sound(p):
            self.damaged.append(p)


class Net(Cable):
    """`base`: the first three numbers of its network; the router is .1, the machine gets .50. Without `way_out` nobody is told
    of the router: a network for its own devices."""

    def __init__(self, name, base, work, zone=None, dns=None, way_out=True):
        self.base, self.zone, self.way_out = base, zone or {}, way_out
        self.router, self.guest, self.dns = base + ".1", base + ".50", dns or base + ".1"
        self.mac = bytes([2, 0, 0, 0, 1, sum(name.encode()) & 255])
        self.seen, self.asked, self.tcp, self.udp = [], [], {}, {53: self.names}
        self.peers, self.machine_mac, self.echoes = {}, None, 0
        self.answers = {}  # (address, port) of a question from outside -> flags of the answer
        super().__init__(name, work)

    def packet(self, p):
        self.send((self.machine_mac or b"\xff" * 6) + self.mac + b"\x08\x00" + p)

    def frame(self, f):
        if f[12:14] == b"\x08\x06" and len(f) >= 42:
            return self.arp(f)
        if f[12:14] != b"\x08\x00":
            return
        self.machine_mac = f[6:12]
        p = f[14:14 + struct.unpack(">H", f[16:18])[0]]
        self.look(p)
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
        """The name server: `self.zone`, else "no such name"; None for what is no question."""
        at, labels = 12, []
        while at < len(q) and q[at]:
            labels.append(q[at + 1:at + 1 + q[at]].decode("latin-1"))
            at += 1 + q[at]
        if at + 5 > len(q):
            return None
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
        given = [(53, bytes([kind])), (54, ip(self.router)), (1, ip("255.255.255.0")), (6, ip(self.dns)), (51, struct.pack(">I", 3600))]
        for option, value in given + [(3, ip(self.router))] * self.way_out:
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


class Guests(Cable):
    """A cable (or the air of a hotspot) behind the machine, with devices on it that have nothing of their own."""

    def __init__(self, name, work):
        self.devices = []
        super().__init__(name, work)
        self.leases = 1  # (no DHCP server of its own to wait for)

    def frame(self, f):
        for d in self.devices:
            if f[:6] in (d.mac, b"\xff" * 6):
                d.take(f)


class Device:
    """A phone or a computer on a `Guests` cable: number `n` of them (its hardware address says so)."""

    def __init__(self, cable, n):
        self.cable, self.mac, self.ip, self.router = cable, bytes([2, 0, 0, 0, 2, n]), None, None
        self.macs, self.inbox, self.port, self.options = {}, [], 41000 + n * 100, {}
        cable.devices.append(self)

    def take(self, f):
        if f[12:14] == b"\x08\x06":
            asks, mac, sender, target = f[21] == 1, f[22:28], socket.inet_ntoa(f[28:32]), socket.inet_ntoa(f[38:42])
            self.macs[sender] = mac
            if asks and target == self.ip:
                self.cable.send(mac + self.mac + f[12:20] + b"\0\2" + self.mac + ip(target) + f[22:32])
        elif f[12:14] == b"\x08\x00":
            p = f[14:14 + struct.unpack(">H", f[16:18])[0]]
            self.cable.look(p)
            self.inbox.append((socket.inet_ntoa(p[12:16]), socket.inet_ntoa(p[16:20]), p[9], p[(p[0] & 15) * 4:]))

    def wait(self, wanted, seconds=2.0):
        """The first packet for which `wanted(src, dst, proto, body)` says something, and what it says."""
        end, at = time.time() + seconds, 0
        while time.time() < end:
            while at < len(self.inbox):
                at += 1
                if (found := wanted(*self.inbox[at - 1])) is not None:
                    return found
            time.sleep(0.01)
        return None

    def asks_who(self, address, claims=None):
        """An ARP question for `address` (`claims`: a sender address that is not its own)."""
        me = ip(claims or self.ip or "0.0.0.0")
        self.cable.send(b"\xff" * 6 + self.mac + b"\x08\x06\0\1\x08\0\6\4\0\1" + self.mac + me + b"\0" * 6 + ip(address))

    def send(self, p, via=None):
        """A packet to the machine; `via`: the address of the machine whose hardware address it goes to."""
        via = via or self.router
        for _ in range(100):
            if via in self.macs:
                break
            self.asks_who(via)
            time.sleep(0.05)
        self.cable.send(self.macs.get(via, b"\xff" * 6) + self.mac + b"\x08\x00" + p)

    def fresh(self):
        self.inbox.clear()
        self.port += 1
        return self.port

    def ask(self, dst, port, data=b"hallo", sport=None, seconds=2.0):
        """A datagram; the bytes that came back."""
        sport = [self.fresh(), sport][sport is not None]
        self.send(udp(self.ip, dst, sport, port, data))
        return self.wait(lambda s, d, pr, b: b[8:] if (s, pr, b[:4]) == (dst, 17, struct.pack(">2H", port, sport)) else None, seconds)

    def name(self, name, server=None, by_tcp=False):
        """The address behind `name`, as the name server the machine named says it; the error code without one."""
        q = os.urandom(2) + b"\1\0\0\1\0\0\0\0\0\0" + b"".join(bytes([len(p)]) + p.encode() for p in name.split(".")) + b"\0\0\1\0\1"
        server = server or socket.inet_ntoa(self.options[6][:4])
        if by_tcp:
            a = (self.fetch(server, 53, struct.pack(">H", len(q)) + q, seconds=4) or b"")[2:]
        else:
            a = self.ask(server, 53, q, seconds=4) or b""
        if len(a) < 12 or a[:2] != q[:2]:
            return None
        return socket.inet_ntoa(a[-4:]) if a[7] else a[3] & 15

    def fetch(self, dst, port, data=b"hallo", sport=None, seconds=2.0):
        """A TCP connection: the bytes that came back, "zu" for a refusal, None for silence."""
        sport = [self.fresh(), sport][sport is not None]

        def answer(want):
            def look(s, d, pr, b):
                if (s, pr, b[:4]) != (dst, 6, struct.pack(">2H", port, sport)):
                    return None
                return b if b[13] & (RST | want) else None
            return self.wait(look, seconds)

        self.send(tcp(self.ip, dst, sport, port, 7000, 0, SYN))
        if (a := answer(SYN)) is None:
            return None
        if a[13] & RST:
            return "zu"
        theirs = struct.unpack(">I", a[4:8])[0] + 1
        self.inbox.clear()
        self.send(tcp(self.ip, dst, sport, port, 7001, theirs, ACK | PSH, data))
        b = answer(PSH)
        got = None if b is None else "zu" if b[13] & RST else b[(b[12] >> 4) * 4:]
        self.send(tcp(self.ip, dst, sport, port, 7001 + len(data), theirs + len(got or b""), RST | ACK))
        return got

    def ping(self, dst, ttl=64, source=None, seconds=2.0):
        """An echo request; type and code of the ICMP message that came for it, and who sent it."""
        number = struct.pack(">H", self.fresh())
        echo = b"\x08\0\0\0" + number + b"\0\1"
        p = bytearray(ipv4(source or self.ip, dst, 1, echo[:2] + struct.pack(">H", checksum(echo)) + echo[4:]))
        p[8:12] = bytes([ttl, 1, 0, 0])
        p[10:12] = struct.pack(">H", checksum(bytes(p[:20])))
        self.send(bytes(p))
        return self.wait(lambda s, d, pr, b: (b[0], b[1], s) if pr == 1 and number in b[4:] else None, seconds)

    def lease(self, seconds=4.0, want=None, name=b""):
        """An address from the machine (DHCP); whether it got one. `options`: what came with it. `name`: what it calls itself."""
        def message(kind, extra=b""):
            extra += bytes([12, len(name)]) * bool(name) + name
            m = bytearray(240)
            m[0:4], m[4:8], m[10], m[28:34], m[236:240] = b"\1\1\6\0", number, 0x80, self.mac, b"\x63\x82\x53\x63"
            m += bytes([53, 1, kind]) + b"\x37\3\1\3\6" + extra + b"\xff"
            self.inbox.clear()
            self.cable.send(b"\xff" * 6 + self.mac + b"\x08\x00" + udp("0.0.0.0", "255.255.255.255", 68, 67, bytes(m)))

        def reply(kind):
            def look(s, d, pr, b):
                if pr != 17 or b[:4] != struct.pack(">2H", 67, 68) or b[12:16] != number:
                    return None
                options, p, m = {}, 240, b[8:]
                while p + 1 < len(m) and m[p] != 255:
                    options[m[p]] = m[p + 2:p + 2 + m[p + 1]]
                    p += 2 + m[p + 1]
                return (socket.inet_ntoa(m[16:20]), options) if options.get(53) == bytes([kind]) else None
            return self.wait(look, seconds)

        number = os.urandom(4)
        message(1, b"" if want is None else b"\x32\4" + ip(want))
        if (offer := reply(2)) is None:
            return False
        message(3, b"\x32\4" + ip(offer[0]) + b"\x36\4" + offer[1].get(54, b"\0" * 4))
        if (given := reply(5)) is None:
            return False
        self.ip, self.options = given
        self.router = socket.inet_ntoa(self.options[3]) if 3 in self.options else None
        return True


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
