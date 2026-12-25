#!/usr/bin/env python3
"""IPv6 of the kernel (OFFEN-PLAN 3.18, docs/archiv/integration/ipv6.md): this script is the whole network of a QEMU
machine – its card's frames come as UDP datagrams (`-netdev dgram`): router, neighbours, a piece of internet, and
an attacker. No root, no address on the host.

   ipv6-netz.py <esp.img> [nic]

The guest runs /bin/ip6test (what it checks stands there); this side checks that the machine looks for a duplicate and
gives way, uses no address made from its Ethernet address, answers nobody behind a router, opens a port only to its
own network, and is silent once IPv6 is off. Last line `IPV6: ALLES OK` or `IPV6: FEHLER …`."""
import os
import re
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

CODE, VARS = "/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_VARS_4M.fd"
R_MAC, N_MAC, E_MAC = (bytes.fromhex(m) for m in ("0200000000fe", "020000000077", "0200000000ee"))


def ip(text):
    return socket.inet_pton(socket.AF_INET6, text)


def text(address):
    return socket.inet_ntop(socket.AF_INET6, address)


ROUTER, NEIGHBOUR, DNS, NET = ip("fe80::fe"), ip("2001:db8:1:2::77"), ip("2001:db8:1:2::53"), ip("2606:4700::1111")
ALL, ANY, PREFIX = ip("ff02::1"), bytes(16), ip("2001:db8:1:2::")
# what the DHCPv6 server gives, once the router speaks of one, and what a person sets
GIVEN, GIVEN_DNS, SERVER, FIXED = ip("2001:db8:1:2::d6"), ip("2001:db8:1:2::54"), b"\0\3\0\1" + R_MAC, ip("2001:db8:1:2::5")
SMALL_WAY = 1280
# the same small way over IPv4 ("fragmentation needed"); the guest is .2
NET4 = socket.inet_aton("10.79.0.1")


def checksum(source, target, proto, body):
    data = source + target + struct.pack(">II", len(body), proto) + body + b"\0" * (len(body) % 2)
    total = sum(struct.unpack(f">{len(data) // 2}H", data))
    while total >> 16:
        total = (total & 0xffff) + (total >> 16)
    return ~total & 0xffff or 0xffff


def sealed(source, target, proto, body, at):
    body = body[:at] + b"\0\0" + body[at + 2:]
    return body[:at] + struct.pack(">H", checksum(source, target, proto, body)) + body[at + 2:]


def plain_sum(data):
    return checksum(b"", data, 0, b"")


def packet(source, target, proto, body, hops=64):
    if len(source) == 4:
        head = struct.pack(">BBHHHBBH", 0x45, 0, 20 + len(body), 1, 0x4000, hops, proto, 0) + source + target
        return head[:10] + struct.pack(">H", plain_sum(head)) + head[12:] + body
    return struct.pack(">IHBB", 6 << 28, len(body), proto, hops) + source + target + body


def icmp(source, target, body, hops=255):
    return packet(source, target, 58, sealed(source, target, 58, body, 2), hops)


def tcp(source, target, sport, dport, seq, ack, flags, data=b"", options=b"", window=65535):
    head = struct.pack(">HHIIBBHHH", sport, dport, seq & 0xffffffff, ack & 0xffffffff, (5 + len(options) // 4) << 4, flags,
                       window, 0, 0)
    return packet(source, target, 6, sealed(source, target, 6, head + options + data, 16))


def udp(source, target, sport, dport, data, right=True):
    body = struct.pack(">4H", sport, dport, 8 + len(data), 0) + data
    return packet(source, target, 17, sealed(source, target, 17, body, 6) if right else body)


class Tcp:
    """The far end of one connection: gives, takes, or says its word."""

    def __init__(self, net, here, there, ports, seq):
        self.net, self.here, self.there, self.ports = net, here, there, ports
        self.rcv, self.snd, self.una, self.taken, self.out, self.end = seq + 1, 1001, 1001, 0, b"", False
        self.early = {}
        if ports[0] == 9001:
            self.out, self.end = bytes(i % 251 for i in range(300000)), True
        elif ports[0] == 8080:
            self.out, self.end = b"INTERNET-OK\n", True

    def say(self, flags, data=b"", options=b"", seq=None):
        self.net.route(tcp(self.here, self.there, *self.ports, self.snd if seq is None else seq, self.rcv, flags, data, options))

    def segment(self, seq, ack, flags, data):
        if flags & 16 and 0 <= ack - self.una <= len(self.out) + 1:
            self.una = max(self.una, ack)
        if data or flags & 1:
            self.early[seq] = (data, flags & 1)
        # what came ahead of a gap waits until it is closed, as at every receiver (pieces may overlap)
        ended = False
        for at in sorted(self.early):
            piece, last = self.early[at]
            if at > self.rcv:
                break
            del self.early[at]
            new = max(0, at + len(piece) - self.rcv)
            self.rcv += new
            self.taken += new
            if last and at + len(piece) == self.rcv:
                ended, self.rcv = True, self.rcv + 1
        if ended and self.ports[0] == 9000:
            self.out, self.end = b"BEKOMMEN %d\n" % self.taken, True
        if data or flags & 1:
            self.say(16)
        self.give()

    def give(self):
        # at most 20 segments on their way; what is lost is not repeated (the wire here loses nothing)
        while self.snd - 1001 < len(self.out) and self.snd - self.una < 20 * 1400:
            piece = self.out[self.snd - 1001:][:1400]
            self.say(24, piece)
            self.snd += len(piece)
        if self.end and self.snd - 1001 == len(self.out):
            self.say(17)
            self.snd += 1


class Net:
    def __init__(self):
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4 << 20)
        self.sock.bind(("127.0.0.1", 0))
        free = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        free.bind(("127.0.0.1", 0))
        self.guest = free.getsockname()
        free.close()
        self.mac, self.mac4, self.quiet = None, None, False
        self.taken, self.probes, self.sources, self.reports, self.told = None, [], set(), 0, 0
        self.connections, self.back, self.v6_frames, self.told4 = {}, [], 0, 0
        self.flags, self.asked = 0, []
        threading.Thread(target=self.run, daemon=True).start()

    def netdev(self):
        return (f"dgram,id=n,local.type=inet,local.host=127.0.0.1,local.port={self.guest[1]},"
                f"remote.type=inet,remote.host=127.0.0.1,remote.port={self.sock.getsockname()[1]}")

    def send(self, p, source=R_MAC, target=None):
        target = target or self.mac
        kind = b"\x86\xdd" if p[0] >> 4 == 6 else b"\x08\x00"
        self.sock.sendto((target + source + kind + p).ljust(60, b"\0"), self.guest)

    def route(self, p):
        """What a router does: to the machine, whatever the sender says."""
        self.send(p, N_MAC if p[8:24] == NEIGHBOUR else R_MAC, self.mac4 if p[0] >> 4 == 4 else None)

    def group(self, p, source=R_MAC):
        self.send(p, source, b"\x33\x33" + p[36:40])

    def run(self):
        while True:
            f = self.sock.recv(65536)
            if f[12:14] in (b"\x08\x06", b"\x08\x00"):
                self.four(f)
            if f[12:14] != b"\x86\xdd" or len(f) < 54:
                continue
            self.v6_frames += 1
            if self.quiet:
                continue
            self.mac = f[6:12]
            p = f[14:14 + 40 + struct.unpack(">H", f[18:20])[0]]
            source, target, proto, body = p[8:24], p[24:40], p[6], p[40:]
            if source != ANY:
                self.sources.add(source)
            if proto == 0 and body[0] == 58:
                self.reports += 1
            elif proto == 58:
                self.icmp(source, target, p[7], body)
            elif proto == 17 and checksum(source, target, 17, body) in (0, 0xffff):
                self.back.append((source, target, 17, body))
                if target == ip("ff02::1:2") and body[:4] == struct.pack(">HH", 546, 547):
                    self.server(source, body[8:])
                if body[2:4] == b"\0\7":
                    self.route(udp(target, source, 7, struct.unpack(">H", body[:2])[0], body[8:]))
            elif proto == 6:
                self.tcp(source, target, body, p)

    def server(self, source, m):
        """A DHCPv6 server: one address to be renewed after 4 s, one name server. An attacker is faster and guesses."""
        def option(kind, data):
            return struct.pack(">HH", kind, len(data)) + data

        options, at = {}, 4
        while at < len(m):
            kind, size = struct.unpack(">HH", m[at:at + 4])
            options[kind], at = m[at + 4:at + 4 + size], at + 4 + size
        self.asked.append((m[0], options))
        head = option(1, options[1]) + option(2, SERVER) + option(7, b"\xff")
        times = struct.pack(">II", 4, 7)

        def association(address):
            return option(3, options[3][:4] + times + option(5, address + struct.pack(">II", 60, 120)))

        wrong = head + association(ip("2001:db8:66::1"))
        self.send(udp(ip("fe80::ee"), source, 547, 546, bytes([7 - 5 * (m[0] == 1), m[1] ^ 1]) + m[2:4] + wrong), E_MAC)
        self.send(udp(ip("2606:4700::bad"), source, 547, 546, bytes([7 - 5 * (m[0] == 1)]) + m[1:4] + wrong), E_MAC)
        if m[0] in (1, 3, 5, 6):
            answer = bytes([2 if m[0] == 1 else 7]) + m[1:4] + head + association(GIVEN) + option(23, GIVEN_DNS)
            self.send(udp(ROUTER, source, 547, 546, answer))

    def four(self, f):
        """IPv4: only the ARP for the far end and TCP to it, behind a way that takes 1280 bytes."""
        self.mac4 = f[6:12]
        if f[12:14] == b"\x08\x06" and f[20:22] == b"\0\1" and f[38:42] == NET4:
            answer = f[14:20] + b"\0\2" + R_MAC + NET4 + f[22:32]
            self.sock.sendto((f[6:12] + R_MAC + b"\x08\x06" + answer).ljust(60, b"\0"), self.guest)
        elif f[12:14] == b"\x08\x00" and f[23] == 6 and f[30:34] == NET4:
            p = f[14:14 + struct.unpack(">H", f[16:18])[0]]
            self.tcp(p[12:16], p[16:20], p[20:], p)

    def icmp(self, source, target, hops, body):
        if checksum(source, target, 58, body) not in (0, 0xffff):
            return
        kind = body[0]
        if kind == 133:
            self.advertise()
        elif kind == 135 and hops == 255:
            wanted = body[8:24]
            if source == ANY:
                self.probes.append(wanted)
                # the first public address belongs to somebody already
                if wanted[:8] == PREFIX[:8] and self.taken is None:
                    self.taken = wanted
                    self.group(icmp(wanted, ALL, b"\x88\0\0\0\x20\0\0\0" + wanted + b"\2\1" + E_MAC), E_MAC)
                return
            mac = {ROUTER: R_MAC, NEIGHBOUR: N_MAC, DNS: R_MAC}.get(wanted)
            if mac:
                self.send(icmp(wanted, source, b"\x88\0\0\0\x60\0\0\0" + wanted + b"\2\1" + mac), mac)
        elif kind == 128:
            self.route(icmp(target, source, b"\x81" + body[1:], 64))
        else:
            self.back.append((source, target, 58, body))

    def advertise(self, prefix=PREFIX, hops=255, source=ROUTER, life=1800, dns=DNS):
        options = b"\1\1" + R_MAC + struct.pack(">BBBBIII", 3, 4, 64, 0xc0, 86400, 14400, 0) + prefix
        options += struct.pack(">BBHI", 25, 3, 0, 1800) + dns
        self.group(icmp(source, ALL, struct.pack(">BBHBBHII", 134, 0, 0, 64, self.flags, life, 0, 0) + options, hops))

    def tcp(self, source, target, body, whole):
        sport, dport, seq, ack, off, flags = struct.unpack(">HHIIBB", body[:14])
        self.back.append((source, target, 6, body))
        key = (source, target, sport, dport)
        if os.environ.get("IPV6_TRACE") and dport == 9000:
            print(f"[trace] {time.time():.3f} seq {seq} ack {ack} flags {flags} packet {len(whole)}", flush=True)
        if target not in (NET, NEIGHBOUR, ROUTER, NET4):
            return
        if dport == 9000 and len(whole) > SMALL_WAY:
            # a way that takes less: the router says so
            if len(target) == 4:
                self.told4 += 1
                body = struct.pack(">BBHHH", 3, 4, 0, 0, SMALL_WAY) + whole[:28]
                body = body[:2] + struct.pack(">H", plain_sum(body)) + body[4:]
                self.route(packet(target, source, 1, body))
                return
            self.told += 1
            self.route(icmp(ip("2606:4700:ffff::1"), source, struct.pack(">BBHI", 2, 0, 0, SMALL_WAY) + whole[:1232]))
            return
        if flags & 2:
            c = self.connections[key] = Tcp(self, target, source, (dport, sport), seq)
            c.say(18, options=b"\2\4\5\xa0", seq=1000)
        elif key in self.connections and not flags & 4:
            self.connections[key].segment(seq, ack, flags, body[(off >> 4) * 4:])


class Guest:
    def __init__(self, image, net, nic, work):
        subprocess.run(["cp", VARS, f"{work}/vars.fd"], check=True)
        accel = ["-accel", "kvm"] if os.access("/dev/kvm", os.R_OK | os.W_OK) else []
        self.p = subprocess.Popen(
            ["qemu-system-x86_64", "-machine", "q35", *accel, "-m", "1024", "-smp", os.environ.get("SMP", "2"), "-cpu", "max",
             "-display", "none", "-no-reboot", "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}", "-drive",
             f"if=pflash,format=raw,file={work}/vars.fd", "-drive", f"file={image},if=none,id=b,format=raw,snapshot=on",
             "-device", "virtio-blk-pci,drive=b", "-netdev", net.netdev(), "-device", f"{nic},netdev=n", "-serial", "stdio"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.out = ""
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for b in iter(lambda: self.p.stdout.read1(4096), b""):
            self.out += b.decode("utf-8", "replace")
            sys.stdout.write(b.decode("utf-8", "replace"))
            sys.stdout.flush()

    def wait(self, pattern, seconds, since=0):
        end = time.time() + seconds
        while time.time() < end and self.p.poll() is None:
            m = re.search(pattern, self.out[since:])
            if m:
                return m
            time.sleep(0.1)
        return None

    def start(self, command):
        since = len(self.out)
        self.p.stdin.write(command.encode() + b"\r")
        self.p.stdin.flush()
        return since

    def do(self, command, seconds=30):
        """A command that ends: what it wrote until the prompt came back."""
        since = self.start(command)
        self.wait(r"\n[^\n]*ultar-kern[^\n>]*> ", seconds, since)
        return self.out[since:]

    def run(self, part, seconds=120):
        return self.verdict(part, self.start(f"/bin/ip6test {part}"), seconds)

    def verdict(self, part, since, seconds):
        """Its last line, and the prompt after it: what is typed before that goes to the program."""
        m = self.wait(rf"IP6TEST-{part}: (ALLES OK|FEHLER)", seconds, since)
        self.wait(rf"IP6TEST-{part}: (?:ALLES OK|FEHLER)[^\n]*\n[^>]*ultar-kern[^\n>]*> ", 20, since)
        return bool(m) and m.group(1) == "ALLES OK"


def attacks(net, own, local):
    """Everything here comes from outside; what arrives says the guest (…-ANGEKOMMEN), what is answered `net.back`."""
    found = {}

    def syn(name, source, target, port, wait=1.0, mac=None):
        sport = 40000 + len(found)
        p = tcp(source, target, sport, port, 5000, 0, 2)
        since = len(net.back)
        net.send(p, mac or R_MAC)
        time.sleep(wait)
        found[name] = any(b[2] == 6 and b[1] == source and struct.unpack(">H", b[3][2:4])[0] == sport for b in net.back[since:])

    far, near = ip("2606:4700::bad"), NEIGHBOUR
    syn("fremd offen", far, own, 8080)
    syn("fremd zu", far, own, 8081)
    syn("nachbar offen", near, own, 8080, mac=N_MAC)
    syn("nachbar zu", near, own, 8081, mac=N_MAC)
    syn("router offen", ROUTER, local, 8080)
    syn("loopback", ip("::1"), own, 8080)
    syn("eigene", own, own, 8080)
    syn("abgebildet", ip("::ffff:127.0.0.1"), own, 8080)
    syn("an ::1", near, ip("::1"), 8080, mac=N_MAC)
    syn("andere adresse", near, ip("2001:db8:1:2::1234"), 8080, mac=N_MAC)
    for name, p in {
        "fremd": udp(far, own, 5, 8082, b"fremd"),
        "ohne-summe": udp(near, own, 5, 8082, b"ohne-summe", right=False),
        "nachbar": udp(near, own, 5, 8082, b"nachbar"),
        "stueck": packet(near, own, 44, b"\x11\0\0\1\0\0\0\1" + udp(near, own, 5, 8082, b"stueck")[40:]),
        "routing": packet(near, own, 43, b"\x11\2\0\1\0\0\0\0" + far + udp(near, own, 5, 8082, b"routing")[40:]),
    }.items():
        net.send(p, N_MAC)
        time.sleep(0.2)
    since = len(net.back)
    net.send(icmp(near, own, b"\x80\0\0\0\0\1\0\1ping", 64), N_MAC)
    time.sleep(0.5)
    found["ping"] = any(b[2] == 58 and b[3][0] == 129 for b in net.back[since:])
    # discovery from behind a router, a redirect, an address claimed by somebody else
    bad = ip("2001:db8:66::")
    net.advertise(bad, hops=254)
    net.advertise(bad, source=ip("2606:4700::1"))
    net.group(icmp(own, ALL, b"\x88\0\0\0\x20\0\0\0" + own + b"\2\1" + E_MAC), E_MAC)
    net.send(icmp(ROUTER, own, b"\x89\0\0\0\0\0\0\0" + ip("fe80::ee") + NET + b"\2\1" + E_MAC))
    net.group(icmp(ROUTER, ALL, b"\x88\0\0\0\x20\0\0\0" + ROUTER + b"\2\1" + E_MAC), E_MAC)
    time.sleep(0.5)
    return found


def judge(net, guest, parts, found, own, state):
    wrong = [f"ip6test {name}" for name, good in parts.items() if not good]
    want = {"fremd offen": False, "fremd zu": False, "nachbar offen": True, "nachbar zu": False, "router offen": True,
            "loopback": False, "eigene": False, "abgebildet": False, "an ::1": False, "andere adresse": False, "ping": False}
    wrong += [f"von aussen, {k}: {'Antwort' if found.get(k) else 'keine Antwort'}" for k, v in want.items() if found.get(k) != v]
    arrived = re.findall(r"UDP-ANGEKOMMEN (\S+) (\S+)", guest.out)
    if arrived != [(text(NEIGHBOUR), "nachbar")]:
        wrong.append(f"UDP angekommen: {arrived}")
    if net.taken is None or net.taken in net.sources:
        wrong.append("eine vergebene Adresse wurde benutzt")
    if any(s not in net.probes for s in net.sources):
        wrong.append("eine Adresse wurde nicht vorher gesucht")
    eui = bytes([net.mac[0] ^ 2]) + net.mac[1:3] + b"\xff\xfe" + net.mac[3:]
    if any(s[8:] == eui for s in net.sources):
        wrong.append("eine Adresse verraet die Netzkarte")
    if not net.reports or not net.told:
        wrong.append(f"Gruppenmeldungen {net.reports}, zu grosse Pakete {net.told}")
    questions = [kind for kind, _ in net.asked]
    if questions[:2] != [1, 3] or 5 not in questions or any(o[1] != net.asked[0][1][1] or net.mac in o[1] for _, o in net.asked):
        wrong.append(f"DHCPv6: Fragen {questions}")
    if not {GIVEN, FIXED} <= net.sources:
        wrong.append("eine gegebene Adresse wurde nie benutzt")
    if "2001:db8:66:" in state or own not in state or "gateway=fe80::fe\n" not in state.replace("\r", ""):
        wrong.append("eine falsche Nachricht galt: " + " ".join(state.split()))
    if re.search(r"PANIK|kernel panic|AUSNAHME", guest.out):
        wrong.append("Kern abgestuerzt")
    return wrong


def main():
    net = Net()
    nic = sys.argv[2] if len(sys.argv) > 2 else "virtio-net-pci"
    parts, found, state, own = {}, {}, "", ""
    with tempfile.TemporaryDirectory() as work:
        guest = Guest(sys.argv[1], net, nic, work)
        try:
            if not guest.wait(r"ultar-kern[^\n>]*> ", 90):
                print("IPV6: FEHLER der Kern startet nicht")
                return 1
            before = net.v6_frames
            time.sleep(3)
            # (counted from the prompt on: the firmware may have spoken IPv6 before)
            silent = net.v6_frames == before
            parts["aus"] = guest.run("aus") and silent
            m = guest.wait(r"ADRESSE (\S+) (\S+)", 1)
            if m:
                own = m.group(1)
                parts["host"] = guest.run("host")
                parts["zelle"] = guest.run("zelle")
                guest.do("ipfest 10.79.0.2/24 10.79.0.1")
                parts["vier"] = guest.run("vier") and net.told4 > 0
                since = guest.start("/bin/ip6test dienst")
                if guest.wait("DIENST BEREIT", 30, since):
                    found = attacks(net, ip(own), ip(m.group(2)))
                parts["dienst"] = guest.verdict("dienst", since, 60)
                state = guest.do("cat /sys/class/net/eth0/ultar_ipv6")
                net.flags = 0x80
                # (a router says it again and again: one that is lost on a busy computer does not count)
                told = threading.Event()
                threading.Thread(target=lambda: [net.advertise() for _ in iter(lambda: told.wait(2), True)], daemon=True).start()
                net.advertise()
                parts["server"] = guest.run("server")
                told.set()
                parts["fest"] = guest.run("fest")
                parts["ende"] = guest.run("ende")
                time.sleep(1)
                before = net.v6_frames
                net.advertise()
                net.send(icmp(ROUTER, ip(own), b"\x87\0\0\0\0\0\0\0" + ip(own) + b"\1\1" + R_MAC))
                time.sleep(3)
                parts["still nach dem Ausschalten"] = net.v6_frames == before
        finally:
            guest.p.kill()
    wrong = judge(net, guest, parts, found, own, state) if own else ["keine Adresse"]
    print("\nIPV6: " + ("FEHLER " + "; ".join(wrong) if wrong else "ALLES OK"))
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
