#!/usr/bin/env python3
"""Rules per network card and per app on the Ultar kernel (OFFEN-PLAN 8.2b, N5 and N6), with two played networks (gespielt.py):
`a` at eth0 carries the internet, `b` at eth1 could too. What a program is told is one half, what each cable saw the other.

   karten-e2e.py <esp.img>        last line `KARTEN: ALLES OK` or `KARTEN: FEHLER …`"""
import re
import sys
import tempfile

import gespielt
from gespielt import ACK, SYN

FAR, APP, OTHER = "203.0.113.9", 20003, 20004
wrong = []


def right(ok, what, more=""):
    print(("ok     " if ok else "FEHLER ") + what + ("" if ok else f" ({more})"), flush=True)
    if not ok:
        wrong.append(what)


class Desk:
    """The test program in the machine, one line after the other."""

    def __init__(self, machine):
        self.m = machine
        machine.do("/bin/kartentest fragen", "KARTEN: bereit", 30)

    def __call__(self, line, answers=1):
        text = self.m.do(line, "\0", 0.1)
        for _ in range(60):
            found = re.findall(r"KARTEN: ([^\r\n]*)\r?\n", text)
            if len(found) >= answers:
                break
            self.m.until("\0", 0.2)
            text = self.m.text
        return (found or ["nichts"])[-1].strip()

    def rule(self, line):
        said = self("regel " + line)
        right(said == "regel 0", f"rule taken: {line}", said)


def users(at, a, b):
    """`nutzer <uid> …`"""
    from_a, from_b = f"von {a.guest} a", f"von {b.guest} b"
    right(at(f"tcp {APP} {FAR} 80") == from_a and at(f"udp {APP} {FAR} 7") == from_a, "without a rule over the first card")
    at.rule(f"nutzer {APP} nur eth1")
    a.seen.clear()
    for kind, port in (("tcp", 80), ("udp", 7), ("innen", 80)):
        said = at(f"{kind} {APP} {FAR} {port}")
        right(said == from_b, f"{kind}: the app only over its card", said)
    said = at(f"tcp {APP} {a.base}.9 80")
    right(said == from_b and not a.saw(a.base + ".9") and not a.saw(FAR), "nothing of it at the other cable, not even for that network", said)
    said = at(f"tcp {OTHER} {FAR} 80")
    right(said == from_a, "another app is not meant", said)
    at.rule(f"nutzer {APP} aus")
    a.seen.clear(), b.seen.clear()
    for kind, port in (("tcp", 80), ("udp", 7), ("innen", 80)):
        said = at(f"{kind} {APP} {FAR} {port}")
        right(said == "errno 101", f"{kind}: without any card it is told so", said)
    right(not a.saw(FAR) and not b.saw(FAR), "nothing went out")
    at("lauschen 7400")
    said = at(f"tcp {APP} 127.0.0.1 7400")
    right(said == "still", "the loopback stays", said)
    at.rule(f"nutzer {APP} frei")
    said = at(f"tcp {APP} {FAR} 80")
    right(said == from_a, "free again", said)
    said = at(f"halten {OTHER} {FAR} 9 nutzer {OTHER} nur eth1", 2)
    right(said == "beendet 101", "a connection from before the rule ends with it", said)
    at.rule(f"nutzer {OTHER} frei")


def cards(at, a, b):
    """`karte <name> zu`"""
    at.rule("offen 7401"), at.rule("ping an")
    at("lauschen 7401")
    right(a.knocks(7401) == b.knocks(7401) == SYN | ACK and a.pings() and b.pings(), "an open port and ping, from both networks")
    at.rule("karte eth1 zu")
    right(b.knocks(7401) is None and not b.pings(), "closed card: neither the open port nor ping")
    right(a.knocks(7401) == SYN | ACK and a.pings(), "the other card is not meant")
    at.rule(f"nutzer {APP} nur eth1")
    said = at(f"tcp {APP} {FAR} 80")
    right(said == f"von {b.guest} b", "answers to what goes out come in over a closed card", said)
    at.rule(f"nutzer {APP} frei"), at.rule("karte eth1 offen")
    right(b.knocks(7401) == SYN | ACK, "open again")


def ways(at, a, b):
    """`internet aus`"""
    at.rule("eth0: internet aus")
    said = at(f"tcp {APP} {FAR} 80")
    right(said == f"von {b.guest} b", "a network that is no way out: the internet over the other", said)
    said = at(f"tcp {APP} {a.base}.9 80")
    right(said == f"von {a.guest} a", "its own devices are reached", said)
    at.rule("eth0: internet an")
    said = at(f"tcp {APP} {FAR} 80")
    right(said == f"von {a.guest} a", "a way out again", said)


def main():
    with tempfile.TemporaryDirectory() as work:
        a, b = gespielt.Net("a", "192.0.2", work), gespielt.Net("b", "198.51.100", work)
        for n in (a, b):
            n.tcp = {80: lambda d, n=n: n.name.encode(), 9: lambda d: b""}
            n.udp[7] = lambda d, n=n: n.name.encode()
        m = gespielt.boot(sys.argv[1], [a, b], work)
        try:
            at = Desk(m)
            right(a.leases > 0 and b.leases > 0, "an address from both networks")
            at.rule("eth1: metric 200")
            users(at, a, b)
            cards(at, a, b)
            ways(at, a, b)
            m.do("namen", "KARTENTEST-namen: ", 90)
            m.until("\0", 1)
            print("\n".join(x for x in m.text.splitlines() if x.startswith(("ok ", "FEHLER"))))
            right("KARTENTEST-namen: ALLES OK" in m.text, "the name service of the device")
            m.do("ende", "KARTEN: ende", 10)
            right("KARTEN: ende" in m.text and "PANIK" not in m.all and "kernel panic" not in m.all, "no panic")
        finally:
            m.p.kill()
            with open(work + "/log", "w") as f:
                f.write(m.all)
            if wrong:
                print(m.all[-3000:])
    print("KARTEN: " + ("FEHLER " + "; ".join(wrong) if wrong else "ALLES OK"))
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
