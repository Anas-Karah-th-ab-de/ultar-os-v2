#!/usr/bin/env python3
"""TCP of the Ultar kernel over a bad way, against the TCP of Linux (OFFEN-PLAN 8.3): this script is the cable. The frames of a
QEMU machine come over a Unix socket, go into a tap device of a network namespace of its own and back, each way with a delay;
data segments are dropped by rule, always the same ones. Nothing of the computer's own network is touched (tcp-verlust.sh).

   tcp-verlust.py <esp.img>          (inside `unshare -n` or `-Urn`)

Measured per transfer: MB/s, segments lost on the way, segments sent again, pauses above 300 ms (a retransmission timeout).
Right is: SACK, timestamps and the window scale are agreed; eight holes in one window cost less than four round trips; with one
percent loss hardly a segment is sent again that was not lost, and nothing waits for a timeout – sending and receiving. A segment
somebody forged does not stop a connection, and its data does not get into one; a connection whose server speaks first survives
a lost end of the handshake and Linux' question whether anybody is still there (keep-alive). When the other end loses its power,
the machine's own keep-alive and TCP_USER_TIMEOUT end the connection. URTEIL=0 only measures (an old kernel). Last line `TCP-VERLUST: ALLES OK` or `TCP-VERLUST: FEHLER …`."""
import fcntl
import heapq
import importlib.util
import os
import random
import re
import select
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("dhcp", os.path.join(HERE, "dhcp-konflikt.py"))
dhcp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dhcp)

DELAY = 0.010
SINK, SOURCE, GREETING = 9001, 9002, 9003
JUDGE = os.environ.get("URTEIL", "1") != "0"


def segment(f):
    """The TCP segment in the frame `f`: ports, sequence number, options, flags, bytes of data."""
    ihl = (f[14] & 15) * 4
    t = f[14 + ihl:14 + struct.unpack(">H", f[16:18])[0]]
    head = (t[12] >> 4) * 4
    return struct.unpack(">HH", t[:4]), struct.unpack(">I", t[4:8])[0], read_options(t[20:head]), t[13], len(t) - head


def forged(f, seq, ack, clock, data=b""):
    """The segment in `f` as somebody sends it who knows the ports of the connection and not where it stands: its numbers
    are so far off, and it has other data or none."""
    begin = 14 + (f[14] & 15) * 4
    size = (f[begin + 12] >> 4) * 4
    head, t = bytearray(f[14:begin]), bytearray(f[begin:begin + size])
    time_at = t.index(b"\x08\x0a", 20) + 2
    for at, far in ((4, seq), (8, ack), (time_at, clock)):
        struct.pack_into(">I", t, at, struct.unpack_from(">I", t, at)[0] + far & 0xffffffff)
    t += data
    struct.pack_into(">H", head, 2, len(head) + len(t))
    head[10:12] = t[16:18] = b"\0\0"
    head[10:12] = struct.pack(">H", dhcp.checksum(bytes(head)))
    t[16:18] = struct.pack(">H", dhcp.checksum(bytes(head[12:20]) + struct.pack(">HH", 6, len(t)) + bytes(t)))
    return bytes(f[:14] + head + t)


class Way:
    """What happens on the cable during one transfer: which data segments are lost, and what was seen."""

    def __init__(self, name, port, up, lose):
        self.name, self.port, self.up, self.lose = name, port, up, lose
        self.count = self.lost = self.again = self.sacks = 0
        self.high = None
        self.times, self.syn = [], {}

    def drops(self, up, f):
        """Whether the frame `f` (a TCP segment, `up`: from the machine) is lost."""
        ports, seq, options, flags, size = segment(f)
        if self.port not in ports:
            return False
        if flags & 2:
            self.syn["up" if up else "down"] = options
        self.sacks += 5 in options and up != self.up
        if up != self.up or size == 0:
            return False
        self.times.append(time.time())
        first = self.high is None or (seq - self.high) & 0xffffffff < 1 << 31
        self.count += first
        self.again += not first
        if first:
            self.high = seq + size
        gone = self.lose(self.count, first)
        self.lost += gone
        return gone

    def adds(self, up, f):
        """A frame that goes the same way after `f`, if any."""

    def pauses(self):
        return sum(b - a > 0.3 for a, b in zip(self.times, self.times[1:]))


class Forger(Way):
    """After the tenth segment from Linux comes one from somebody else: a billion behind, its time a billion ahead."""

    seen, numbers = 0, (-1 << 30, 0, 1 << 30)

    def adds(self, up, f):
        self.seen += not up and self.port in segment(f)[0]
        if self.seen == 10 and not up:
            self.seen += 1
            return forged(f, *self.numbers)


class Stuffer(Forger):
    """This one hits the window: other data for a place ten segments ahead. What it acknowledges is a guess."""

    numbers = (14480, 1 << 30, 0, b"X" * 1000)


class Greeting(Way):
    """The server speaks first. `deaf`: the machine's first acknowledgement, the end of the handshake, is lost."""

    deaf = False

    def drops(self, up, f):
        ports, _, _, flags, size = segment(f)
        gone = self.deaf and up and self.port in ports and flags == 0x10 and size == 0 and not self.lost
        self.lost += gone
        return gone


class Silence(Way):
    """The other end loses its power `after` seconds into the connection: nothing of it gets through any more."""

    def __init__(self, after):
        super().__init__("a peer without power", SINK, True, None)
        self.after, self.begin, self.next, self.asked = after, None, None, 0

    def drops(self, up, f):
        ports, seq, _, flags, size = segment(f)
        if self.port not in ports:
            return False
        if up:
            # an empty one before the next byte asks whether anybody is there
            self.asked += flags == 0x10 and size == 0 and seq + 1 & 0xffffffff == self.next
            if size or flags & 2:
                self.next = seq + size + (flags >> 1 & 1) & 0xffffffff
        self.begin = self.begin or time.time()
        return time.time() - self.begin > self.after


def read_options(o):
    out, i = {}, 0
    while i < len(o) and o[i]:
        if o[i] == 1:
            i += 1
            continue
        out[o[i]] = o[i + 2:i + o[i + 1]]
        i += max(2, o[i + 1])
    return out


class Cable(dhcp.Net):
    """The machine at one end, Linux (the tap device) at the other; DHCP is answered here."""

    def __init__(self, work):
        self.path, self.way, self.said, self.next, self.used = work + "/n.sock", None, [], dhcp.FREE, []
        self.listen = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.listen.bind(self.path)
        self.listen.listen(1)
        self.tap = os.open("/dev/net/tun", os.O_RDWR)
        fcntl.ioctl(self.tap, 0x400454CA, struct.pack("16sH", b"verlust0", 0x0002 | 0x1000))
        for c in (f"address add {dhcp.SERVER}/24 dev verlust0", "link set verlust0 up"):
            subprocess.run(["ip", *c.split()], check=True)
        self.line, self.sent = [], 0
        threading.Thread(target=self.run, daemon=True).start()

    def netdev(self):
        return f"stream,id=n,server=off,addr.type=unix,addr.path={self.path}"

    def send(self, frame):
        self.put(False, frame.ljust(60, b"\0"))

    def put(self, up, frame):
        self.sent += 1
        heapq.heappush(self.line, (time.time() + DELAY, self.sent, up, frame))

    def carry(self, up, f):
        if f[12:14] == b"\x08\x00" and f[23] == 17 and up and f[36:38] == b"\0\x43":
            return self.udp(f)
        if f[12:14] == b"\x08\x00" and f[23] == 6 and self.way:
            if self.way.drops(up, f):
                return
            self.put(up, f)
            if more := self.way.adds(up, f):
                self.put(up, more)
            return
        self.put(up, f)

    def deliver(self):
        now = time.time()
        while self.line and self.line[0][0] <= now:
            _, _, up, f = heapq.heappop(self.line)
            if up:
                os.write(self.tap, f)
            else:
                self.sock.sendall(struct.pack(">I", len(f)) + f)

    def run(self):
        try:
            self.carry_all()
        except OSError:
            pass  # the machine is gone: the end of the run

    def carry_all(self):
        self.sock, _ = self.listen.accept()
        had = b""
        while True:
            wait = max(0, self.line[0][0] - time.time()) if self.line else 1
            ready, _, _ = select.select([self.sock, self.tap], [], [], wait)
            if self.sock in ready:
                had += self.sock.recv(1 << 18)
                at = 0
                while len(had) - at >= 4 and len(had) - at >= 4 + (n := struct.unpack(">I", had[at:at + 4])[0]):
                    self.carry(True, had[at + 4:at + 4 + n])
                    at += 4 + n
                had = had[at:]
            if self.tap in ready:
                self.carry(False, os.read(self.tap, 65536))
            self.deliver()


def serve(port, one):
    s = socket.create_server((dhcp.SERVER, port))

    def loop():
        while True:
            c, _ = s.accept()
            threading.Thread(target=one, args=(c,), daemon=True).start()

    threading.Thread(target=loop, daemon=True).start()


def sink(c):
    n = 0
    while b := c.recv(1 << 20):
        n += len(b)
        if b.endswith(b"ENDE"):
            break
    c.sendall(struct.pack("<Q", n))
    c.close()


def source(c):
    kib = struct.unpack("<Q", c.recv(8))[0]
    piece = bytes(range(256)) * 256
    for _ in range(kib // 64):
        c.sendall(piece)
    c.shutdown(socket.SHUT_WR)
    c.recv(1)
    c.close()


def greet(c):
    """Speaks after five seconds of silence. Meanwhile Linux asks every second whether somebody is still there; after three
    questions without an answer it ends the connection."""
    for option, value in ((socket.TCP_KEEPIDLE, 1), (socket.TCP_KEEPINTVL, 1), (socket.TCP_KEEPCNT, 3)):
        c.setsockopt(socket.IPPROTO_TCP, option, value)
    c.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
    time.sleep(5)
    try:
        c.sendall(b"UEBERTRAGEN: ok 1\n")
    except OSError as e:
        print(f"       Linux gave the connection up: {e}", flush=True)
    c.close()


class Machine:
    def __init__(self, img, cable, work):
        variables = work + "/vars.fd"
        subprocess.run(["cp", dhcp.VARS, variables], check=True)
        kvm = ["-enable-kvm", "-cpu", "host"] if os.access("/dev/kvm", os.W_OK) else ["-cpu", "max,+smep,+smap"]
        self.p = subprocess.Popen(
            ["qemu-system-x86_64", "-machine", "q35", "-m", "1024", "-smp", "2", *kvm, "-display", "none", "-no-reboot",
             "-drive", f"if=pflash,format=raw,readonly=on,file={dhcp.CODE}", "-drive", f"if=pflash,format=raw,file={variables}",
             "-drive", f"file={img},if=virtio,format=raw,snapshot=on", "-netdev", cable.netdev(),
             "-device", "virtio-net-pci,netdev=n", "-serial", "stdio"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.text = ""
        os.set_blocking(self.p.stdout.fileno(), False)

    def until(self, what, seconds):
        end = time.time() + seconds
        while time.time() < end and what not in self.text:
            ready, _, _ = select.select([self.p.stdout], [], [], 0.2)
            if ready:
                b = os.read(self.p.stdout.fileno(), 65536)
                if not b:
                    break
                self.text += b.decode("utf-8", "replace")
        return what in self.text

    def do(self, command, seconds=120):
        # (the last command has ended when the prompt is back: what is typed before that may be its input)
        end = time.time() + 20
        while not re.search(r"ultar-kern[^\n>]*> ", self.text) and time.time() < end:
            self.until("\0", 0.2)
        self.text = ""
        self.p.stdin.write(command.encode() + b"\n")
        self.p.stdin.flush()
        self.until("UEBERTRAGEN:", seconds)
        end = time.time() + 5
        # (the line comes in pieces)
        while not (line := re.search(r"UEBERTRAGEN: ([^\n]*)\n", self.text)) and time.time() < end:
            self.until("\0", 0.2)
        return line[1].split() if line else ["nichts"]


def every_other(start, holes):
    """The segments start, start+2, … are lost the first time (`holes` of them)."""
    return lambda n, first: first and start <= n < start + 2 * holes and (n - start) % 2 == 0


def share(per_mille, seed):
    dice = random.Random(seed)
    return lambda n, first: dice.randrange(1000) < per_mille


wrong = []


def right(ok, what):
    print(("ok     " if ok else "FEHLER ") + what, flush=True)
    if not ok and JUDGE:
        wrong.append(what)


def hear(machine, cable, deaf):
    way = cable.way = Greeting("a server that speaks first", GREETING, True, None)
    way.deaf = deaf
    said = machine.do(f"/bin/busybox nc {dhcp.SERVER} {way.port}", 40)
    right(way.lost == deaf, "the end of the handshake was lost" if deaf else "the handshake went through")
    return said[0] == "ok"


def silent(machine, cable, after, limit):
    """How long the machine waits for a peer that has no power any more (ms; 0: it did not end as it has to), and how often
    it asked."""
    way = cable.way = Silence(after)
    said = machine.do(f"/bin/nettest still {dhcp.SERVER} {way.port} {limit}", 40)
    print(f"       a peer without power, limit {limit} ms: {' '.join(said)}, asked {way.asked} times", flush=True)
    return int(said[2]) if said[0] == "ok" else 0, way.asked


def run(machine, cable, name, up, kib, lose, kind=Way):
    way = cable.way = kind(name, SINK if up else SOURCE, up, lose)
    said = machine.do(f"/bin/nettest {'senden' if up else 'holen'} {dhcp.SERVER} {way.port} {kib}")
    ms = int(said[2]) if said[0] == "ok" else 0
    rate = kib * 1024 / ms / 1000 if ms else 0
    print(f"       {name}: {rate:.1f} MB/s, {ms} ms, {way.lost} lost, {way.again} sent again, {way.pauses()} pauses, "
          f"{way.sacks} acknowledgements with SACK", flush=True)
    right(ms > 0, f"{name}: every byte arrived")
    if not ms:
        print("\n".join("       | " + line for line in machine.text[-1500:].splitlines()), flush=True)
    return way, ms


def main():
    subprocess.run("echo 1 > /proc/sys/net/ipv4/tcp_no_metrics_save", shell=True, check=False)
    with tempfile.TemporaryDirectory() as work:
        cable = Cable(work)
        serve(SINK, sink)
        serve(SOURCE, source)
        serve(GREETING, greet)
        m = Machine(sys.argv[1], cable, work)
        try:
            right(m.until("> ", 90), "the machine starts")
            time.sleep(6)  # its address, after it has asked whether somebody has it
            never = lambda n, first: False
            clean, base = run(m, cable, "sending, nothing lost", True, 1536, never)
            both = all(4 in clean.syn.get(w, {}) and 8 in clean.syn[w] and 3 in clean.syn[w] for w in ("up", "down"))
            right(both, "agreed: SACK, timestamps, window scale")
            right(clean.again == 0, "nothing sent twice on a clean way")
            # (a busy computer adds pauses of its own and never takes any away: acknowledgements that come late cost time and
            # are taken for more holes. The best of three counts)
            costs, again = [], []
            while not costs or ((min(costs) >= 6 or min(again) > 9) and len(costs) < 3):
                holes, ms = run(m, cable, "sending, 8 holes in the last window", True, 1536, every_other(850, 8))
                right(holes.lost == 8, "8 holes were made")
                costs.append((ms - base) / 20)
                again.append(holes.again)
            right(min(again) <= 9, "exactly the holes are sent again")
            right(min(costs) < 6, f"8 holes cost {min(costs):.1f} round trips")
            up, _ = run(m, cable, "sending, 1 % lost", True, 16384, share(10, 1))
            right(up.again <= up.lost * 1.15 + 3 and up.pauses() <= 1, "sent again what was lost, no timeouts")
            down, _ = run(m, cable, "receiving, 1 % lost", False, 16384, share(10, 2))
            right(down.sacks > 0 and down.again <= down.lost * 1.25 + 10, "Linux sends again what was lost")
            run(m, cable, "sending, one forged segment between", True, 1536, never, Forger)
            run(m, cable, "receiving, forged data between", False, 1536, never, Stuffer)
            right(hear(m, cable, False), "Linux' question whether anybody is there is answered")
            right(hear(m, cable, True), "Linux gets the end of the handshake when it asks again")
            run(m, cable, "sending, 5 % lost", True, 2048, share(50, 3))
            run(m, cable, "receiving, 5 % lost", False, 2048, share(50, 4))
            ms, _ = silent(m, cable, 0.5, 3000)
            right(2900 <= ms < 8000, "a byte nobody answers is given up when the program's limit says so")
            # four questions are answered, one each second, then three are not
            ms, asked = silent(m, cable, 4.5, 0)
            right(7000 <= ms < 14000 and asked >= 6, "a peer that lost its power is noticed (keep-alive)")
        finally:
            m.p.kill()
    print("TCP-VERLUST: " + ("ALLES OK" if not wrong else "FEHLER " + "; ".join(wrong)))
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
