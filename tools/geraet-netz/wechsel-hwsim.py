#!/usr/bin/env python3
"""The station of ultar-netd between two access points of one network, on Linux (OFFEN-PLAN 4.3d): three made-up Wi-Fi cards
(mac80211_hwsim), the program `zugangspunkt` on two of them, `wlan-wechsel` on the third. How strong each access point is heard
is set while they run. As root on a computer for tests, never in the CI.

   wechsel-hwsim.py <program zugangspunkt> <program wlan-wechsel> [directory for the logs]

The cards, their namespaces and how it cleans up: `hwsim.py`. Last line: `WECHSEL-LINUX: ALLES OK` or `WECHSEL-LINUX: FEHLER …`."""
import os
import re
import select
import socket
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hwsim import read, right, stage, until  # noqa: E402

NAME, PASSWORD = "Ultar-Probe", "probe-ohne-inhalt"
HERE, THERE = "10.99.0.1", "10.99.0.9"
CONNECTED = r"WECHSEL: [\d.]+ Connected %s \d+ \S+ " + re.escape(THERE)

# the station's side: how many of 20 datagrams come back as they went
ASK = """import socket, sys
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.settimeout(2); n = 0
for i in range(20):
    d = bytes([i]) * 1200; s.sendto(d, (sys.argv[1], 7007))
    try: n += s.recv(2000) == d
    except OSError: pass
print(n)"""


def serve(card):
    """Behind an access point: gives every device the same address (DHCP) and sends datagrams back."""
    def udp(port, *options):
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        for o in options:
            s.setsockopt(socket.SOL_SOCKET, *o)
        s.bind(("", port))
        return s

    back = udp(7007)
    dhcp = udp(67, (socket.SO_BROADCAST, 1), (socket.SO_BINDTODEVICE, card.encode()))
    ip, mask = socket.inet_aton, socket.inet_aton("255.255.255.0")
    count = 0
    while True:
        for s in select.select([back, dhcp], [], [])[0]:
            m, who = s.recvfrom(2048)
            if s is back:
                s.sendto(m, who)
                count += 1
                print(f"back {count}", flush=True)
                continue
            kind = re.search(b"\x35\x01(.)", m[240:], re.S)[1][0]
            print(f"dhcp {kind}", flush=True)
            if answer := {1: 2, 3: 5}.get(kind):  # offer, granted
                head = b"\2\1\6\0" + m[4:8] + b"\0\0\x80\0" + bytes(4) + ip(THERE) + bytes(8) + m[28:44] + bytes(192)
                options = [(53, bytes([answer])), (54, ip(HERE)), (51, b"\0\0\x0e\x10"), (1, mask), (3, ip(HERE)), (6, ip(HERE))]
                body = b"".join(bytes([n, len(v)]) + v for n, v in options)
                s.sendto(head + b"\x63\x82\x53\x63" + body + b"\xff", ("255.255.255.255", 68))


class Tower:
    """An access point with what is behind it."""

    def __init__(self, card, logs):
        self.card, self.log, self.behind = card, f"{logs}/turm-{card.name}.txt", f"{logs}/dahinter-{card.name}.txt"
        card.run("ip", "address", "replace", HERE + "/24", "dev", card.name)
        self.mac = card.run("cat", f"/sys/class/net/{card.name}/address").stdout.strip()
        if not self.mac:  # (sysfs shows the namespace of this process only)
            self.mac = re.search(r"ether (\S+)", card.run("ip", "link", "show", card.name).stdout)[1]
        self.programs = [card.start(self.log, os.path.abspath(sys.argv[1]), card.name, "900", NAME, PASSWORD),
                         card.start(self.behind, sys.executable, os.path.abspath(__file__), "--dahinter", card.name)]
        self.channel = until(self.log, r"on: .* channel (\d+)", 60)

    def end(self):
        for p in self.programs:
            p.kill()


class Station:
    def __init__(self, card, logs, tag, *more):
        self.card, self.log = card, f"{logs}/station-{tag}.txt"
        self.p = card.start(self.log, os.path.abspath(sys.argv[2]), "600", NAME, PASSWORD, *more)

    def at(self, tower, seconds, start=0):
        return until(self.log, CONNECTED % re.escape(tower.mac), seconds, start)

    def back(self):
        p = subprocess.run([*self.card.inside, sys.executable, "-c", ASK, HERE], capture_output=True, text=True)
        return int(p.stdout or 0)

    def end(self):
        self.p.kill()
        self.p.wait(10)
        self.card.run("ip", "address", "flush", "dev", self.card.name)
        self.card.run("ip", "link", "set", self.card.name, "down")
        self.card.run("ip", "link", "set", self.card.name, "up")


def strength(near, far):
    """The first is heard well, the second badly."""
    near.card.loud(-50)
    far.card.loud(-82)


def stays(card, logs, one, two):
    """The switch is off: whatever is better around, the connection stays."""
    strength(one, two)
    s = Station(card, logs, "aus", "stays")
    right(s.at(one, 60), "switch off: joins the access point that is heard better", read(s.log)[-400:])
    heard = card.heard()
    dbm = [heard.get(t.mac, (0, 0))[0] for t in (one, two)]
    right(dbm == [-50, -82], "the station hears both as they are set", str(dbm))
    strength(two, one)
    moved = s.at(two, 45)
    right(not moved, "switch off: stays where it is", read(s.log)[-400:])
    s.end()


def moves(card, logs, one, two):
    strength(one, two)
    s = Station(card, logs, "an")
    if not right(s.at(one, 60), "switch on: joins the access point that is heard better", read(s.log)[-400:]):
        return
    right((n := s.back()) >= 19, "data both ways", f"{n} of 20 datagrams")
    asked, served = read(two.behind).count("dhcp"), read(two.behind).count("back")
    strength(two, one)
    began = time.time()
    if not right(s.at(two, 60), "it gets weak there: the connection moves to the other one", read(s.log)[-600:]):
        return
    print(f"       after {time.time() - began:.0f} s", flush=True)
    right((n := s.back()) >= 19, "data both ways", f"{n} of 20 datagrams")
    right(read(two.behind).count("back") - served >= 19, "… over the new one")
    right(read(two.behind).count("dhcp") == asked, "with the address it had: nobody was asked for one", read(two.behind)[-200:])
    # both alike: no reason to move
    one.card.loud(-60)
    two.card.loud(-62)
    size = os.path.getsize(s.log)
    right(not s.at(one, 40, size), "a little better is no reason to go back", read(s.log, size))
    # the one in use falls silent
    size = os.path.getsize(s.log)
    two.card.run("ip", "link", "set", two.card.name, "down")
    right(s.at(one, 90, size), "it is gone: the connection comes back over the first one", read(s.log, size))
    right((n := s.back()) >= 19, "data both ways", f"{n} of 20 datagrams")
    s.end()


def check(cards, logs):
    towers = []
    try:
        for card in cards[:2]:
            towers.append(Tower(card, logs))
            if not right(towers[-1].channel, f"{card.name} is an access point", read(towers[-1].log)[-300:]):
                return
        print("       channels " + " and ".join(t.channel[1] for t in towers), flush=True)
        stays(cards[2], logs, *towers)
        moves(cards[2], logs, *towers)
    finally:
        for t in towers:
            t.end()


if __name__ == "__main__":
    if sys.argv[1] == "--dahinter":
        serve(sys.argv[2])
    sys.exit(stage("WECHSEL-LINUX", 3, check, *sys.argv[3:4], rules=0))
