"""Made-up Wi-Fi cards of Linux (mac80211_hwsim) for the checks `zugangspunkt-hwsim.py` and `wechsel-hwsim.py`.

As root on a computer for tests, never in the CI. The module is loaded without a card (radios=0) and only if it was not there; the
cards are made inside a network namespace of the run and go with it: the computer's own networks, and whoever manages them, never
see them. Whatever happens, at the end the module is taken out again and the list of modules and networks is shown."""
import os
import re
import socket
import struct
import subprocess
import tempfile
import threading
import time

MODULE, FAMILY = "mac80211_hwsim", "MAC80211_HWSIM"
REGISTER, FRAME, SENT, NEW_RADIO = 1, 2, 3, 4  # HWSIM_CMD_REGISTER, …_FRAME, …_TX_INFO_FRAME, …_NEW_RADIO
RECEIVER, SENDER, BYTES, FLAGS, RATE, SIGNAL, TRIES, COOKIE = range(1, 9)  # HWSIM_ATTR_…
REG_CUSTOM_REG, DESTROY_ON_CLOSE, FREQ = 12, 16, 19
RECEIPT = 1 << 2  # HWSIM_TX_STAT_ACK
GET_INTERFACE, GET_SCAN, SCAN, SET_WIPHY_NETNS = 5, 32, 33, 49  # NL80211_CMD_…
WIPHY, IFINDEX, IFNAME, MAC, BSS, PID = 1, 3, 4, 6, 47, 82  # NL80211_ATTR_…
wrong, started = [], []


def right(ok, what, more=""):
    print(("ok     " if ok else "FEHLER ") + what + ("" if ok else f" ({more})"), flush=True)
    if not ok:
        wrong.append(what)
    return ok


def attr(kind, data=b""):
    return struct.pack("HH", 4 + len(data), kind) + data + b"\0" * (-len(data) % 4)


def attrs(p):
    """Number and content of every attribute."""
    found = {}
    while len(p) >= 4:
        size, kind = struct.unpack_from("HH", p)
        found[kind & 0x3fff], p = p[4:size], p[size + 3 & ~3:]
    return found


class Genl:
    """One socket of generic netlink; what it made goes when it is closed."""

    def __init__(self):
        self.s = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 16)
        self.s.bind((0, 0))
        self.n = 0

    def send(self, family, command, more=b"", version=1, flags=1):
        self.n += 1
        body = struct.pack("BBH", command, version, 0) + more
        self.s.send(struct.pack("IHHII", 16 + len(body), family, flags, self.n, 0) + body)

    def call(self, family, command, more=b"", version=1, flags=5):
        """The attributes of every answer (`flags`: 5 a request with a receipt, 0x301 a list)."""
        self.send(family, command, more, version, flags)
        answers = []
        while True:
            d, at = self.s.recv(65536), 0
            while at < len(d):
                size, kind = struct.unpack_from("IH", d, at)
                p, at = d[at + 16:at + size], at + (size + 3 & ~3)
                error = struct.unpack_from("i", p)[0] if kind == 2 else 0
                if error < 0:
                    raise OSError(-error, f"{os.strerror(-error)} (command {command})")
                if kind in (2, 3):
                    return answers
                answers.append(attrs(p[4:]))

    def family(self, name):
        return struct.unpack("H", self.call(16, 3, attr(2, name.encode() + b"\0"), 2)[0][1])[0]

    def cards(self):
        """Name, number, index and address of every Wi-Fi card of this namespace."""
        found = self.call(self.family("nl80211"), GET_INTERFACE, flags=0x301)
        word = lambda a, kind: struct.unpack("I", a[kind])[0]  # noqa: E731
        return sorted((a[IFNAME].rstrip(b"\0").decode(), word(a, WIPHY), word(a, IFINDEX), a[MAC]) for a in found if IFNAME in a)

    def heard(self, scans=0):
        """The networks a card of this namespace found last, or in this many searches from now on: signal (dBm), MHz and
        elements by access point."""
        (_, _, index, _), = self.cards()
        me, nl80211 = attr(IFINDEX, struct.pack("I", index)), self.family("nl80211")
        for _ in range(scans):
            try:
                self.call(nl80211, SCAN, me)
            except OSError:  # (one is under way)
                pass
            time.sleep(4)
        found = self.call(nl80211, GET_SCAN, me, flags=0x301)
        all_ = [attrs(a[BSS]) for a in found if BSS in a]
        return {b[1].hex(":"): (struct.unpack("i", b[7])[0] / 100, struct.unpack("I", b[2])[0], b.get(6, b"")) for b in all_}


class Card:
    """A card in a namespace of its own: that of this process, or of a process that only sleeps."""

    def __init__(self, name, mac, holder=None):
        self.name, self.mac, self.holder = name, mac.hex(":"), holder
        self.inside = ["nsenter", "-t", str(holder.pid), "-n"] if holder else []

    def run(self, *command):
        return run(*self.inside, *command)

    def start(self, log, *command):
        """A program there; what it says goes to the file `log`."""
        with open(log, "w", encoding="utf-8") as out:
            started.append(subprocess.Popen([*self.inside, *command], stdout=out, stderr=out))
        return started[-1]

    def heard(self, scans=0):
        """[`Genl.heard`] of this card."""
        if not self.holder:
            return Genl().heard(scans)
        with open("/proc/self/ns/net", encoding="ascii") as mine, open(f"/proc/{self.holder.pid}/ns/net", encoding="ascii") as there:
            os.setns(there.fileno(), os.CLONE_NEWNET)
            try:
                return Genl().heard(scans)
            finally:
                os.setns(mine.fileno(), os.CLONE_NEWNET)


class Air(threading.Thread):
    """Carries the frames from card to card, as `wmediumd` does: how strong the others hear a card (dBm) is set while it runs;
    `None`: not at all. In the namespace the cards were made in."""

    def __init__(self, cards):
        super().__init__(daemon=True)
        # (the module names a card by its second address: the first with one bit more)
        self.key = {c: bytes([int(c.mac[:2], 16) | 0x40]) + bytes.fromhex(c.mac.replace(":", ""))[1:] for c in cards}
        self.heard_at = {k: -50 for k in self.key.values()}
        self.link = Genl()
        self.link.s.setsockopt(socket.SOL_SOCKET, 33, 1 << 23)  # SO_RCVBUFFORCE
        self.family = self.link.family(FAMILY)
        self.link.call(self.family, REGISTER)
        self.start()

    def loud(self, card, dbm):
        self.heard_at[self.key[card]] = dbm

    def carry(self, a):
        sender, frame, dbm = a[SENDER], a[BYTES], self.heard_at.get(a[SENDER])
        flags = struct.unpack("I", a[FLAGS])[0]
        for card, its in self.heard_at.items():
            if card != sender and dbm is not None and its is not None:
                what = attr(RECEIVER, card) + attr(BYTES, frame) + attr(RATE, bytes(4)) + attr(SIGNAL, struct.pack("i", dbm))
                self.link.send(self.family, FRAME, what + attr(FREQ, a[FREQ]))
                if frame[5:10] == card[1:] and frame[4] | 0x40 == card[0]:
                    flags |= RECEIPT
        done = attr(SENDER, sender) + attr(FLAGS, struct.pack("I", flags)) + attr(COOKIE, a[COOKIE]) + attr(TRIES, a[TRIES])
        self.link.send(self.family, SENT, done + attr(SIGNAL, struct.pack("i", dbm or -100)))

    def run(self):
        while True:
            try:
                d, at = self.link.s.recv(1 << 17), 0
            except OSError:  # (more at once than the socket takes)
                continue
            while at < len(d):
                size, kind = struct.unpack_from("IH", d, at)
                if kind == self.family and d[at + 16] == FRAME:
                    self.carry(attrs(d[at + 20:at + size]))
                at += size + 3 & ~3


def run(*command, **more):
    return subprocess.run(command, capture_output=True, text=True, **more)


def loaded():
    with open("/proc/modules", encoding="ascii") as f:
        return any(line.split()[0] == MODULE for line in f)


def read(path, start=0):
    with open(path, "rb") as f:
        f.seek(start)
        return f.read().decode("utf-8", "replace")


def until(path, pattern, seconds, start=0):
    end = time.time() + seconds
    while time.time() < end:
        if m := re.search(pattern, read(path, start)):
            return m
        time.sleep(0.2)
    return None


def make(count, rules):
    """`count` cards, each in a namespace; `rules`: the number of one of the module's own sets of channels."""
    air = Genl()
    more = attr(DESTROY_ON_CLOSE) + (b"" if rules is None else attr(REG_CUSTOM_REG, struct.pack("I", rules)))
    for _ in range(count):
        air.call(air.family(FAMILY), NEW_RADIO, more)
    time.sleep(1)
    cards = []
    for name, number, _, mac in air.cards():
        holder = subprocess.Popen(["unshare", "-n", "sleep", "900"]) if cards else None
        if holder:
            time.sleep(1)
            to = attr(WIPHY, struct.pack("I", number)) + attr(PID, struct.pack("I", holder.pid))
            air.call(air.family("nl80211"), SET_WIPHY_NETNS, to)
        cards.append(Card(name, mac, holder))
    for c in cards:
        for name in ("lo", c.name):
            c.run("ip", "link", "set", name, "up").check_returncode()
        # a card without an address hears the answer of a DHCP server only if Linux does not ask for a way back to it
        # (Ubuntu's rp_filter; in these namespaces only)
        for name in ("all", c.name):
            c.run("sh", "-c", f"echo 0 > /proc/sys/net/ipv4/conf/{name}/rp_filter").check_returncode()
    return air, cards


def stage(title, count, check, logs=None, rules=None):
    """Runs `check(cards, logs)`; the exit status. Last line: `<title>: ALLES OK` or `<title>: FEHLER …`."""
    logs = logs or tempfile.mkdtemp(prefix="hwsim-")
    os.makedirs(logs, exist_ok=True)
    before, was = run("ip", "-br", "link").stdout, loaded()
    if not was:
        subprocess.run(["modprobe", MODULE, "radios=0"], check=True)
    child = os.fork()
    if child == 0:
        cards = []
        try:
            os.unshare(os.CLONE_NEWNET)
            _air, cards = make(count, rules)
            print(f"       cards {', '.join(c.name for c in cards)}, each in a namespace of its own; logs in {logs}", flush=True)
            check(cards, logs)
        except Exception as e:  # noqa: BLE001
            right(False, "the run", repr(e))
        finally:
            for p in started + [c.holder for c in cards if c.holder]:
                if p.poll() is None:
                    p.kill()
                    p.wait()
            print(f"{title}: " + ("ALLES OK" if not wrong else "FEHLER " + "; ".join(wrong)), flush=True)
            os._exit(bool(wrong))
    _, status = os.waitpid(child, 0)
    if not was:
        time.sleep(1)
        run("rmmod", MODULE)
    same = run("ip", "-br", "link").stdout == before
    print(f"       module there afterwards: {loaded()} (before: {was}); the computer's networks as before: {same}")
    return os.waitstatus_to_exitcode(status)
