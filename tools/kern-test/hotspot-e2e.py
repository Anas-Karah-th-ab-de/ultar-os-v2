#!/usr/bin/env python3
"""This device's way out for the devices behind its second card (OFFEN-PLAN 8.1): a hotspot, or a cable the person shares the
internet over, on the Ultar kernel. Two played cables (gespielt.py): `a` at eth0 is a home network with the internet behind it,
`g` at eth1 has guests, who are played, too. What a guest is told is one half, what the home network saw the other.

   hotspot-e2e.py <esp.img>            the kernel, set by hand (kartentest)
   hotspot-e2e.py --dienst <esp.img>   the same through the network service (dienstetest --hotspot), with addresses and names
                                       from it, and a third cable that has a router already
                                       last line `HOTSPOT: ALLES OK` or `HOTSPOT: FEHLER …`"""
import importlib.util
import os
import re
import struct
import sys
import tempfile
import time

import gespielt
from gespielt import ACK, SYN

spec = importlib.util.spec_from_file_location("karten", os.path.join(os.path.dirname(os.path.abspath(__file__)), "karten-e2e.py"))
karten = importlib.util.module_from_spec(spec)
spec.loader.exec_module(karten)
right, wrong, Desk = karten.right, karten.wrong, karten.Desk

FAR, FAR2, APP, SERVICE = "203.0.113.9", "203.0.113.10", 20003, 826
MINE = "10.42.0.1"  # this device's address among its guests


def left(a, dst):
    """The sender's address and port of what went out to `dst`."""
    return [(s[0], s[3]) for s in a.seen if s[1] == dst]


def service(at, a, phone):
    """Who has no address yet, and who asks for a name: the one thing a guest may ask of this device."""
    at.rule(f"karte eth1 nimmt udp 67 nutzer {SERVICE}"), at.rule(f"karte eth1 nimmt udp 53 nutzer {SERVICE}")
    for port in (67, 53):
        said = at(f"bedienen {SERVICE} {MINE} {port}")
        right(said == "bedient 0", f"a service of the device among the guests, port {port}", said)
    said = at(f"bedienen {SERVICE} 127.0.0.1 53")
    right(said == "bedient 0", "the same port on another address of the device", said)
    question = b"\xff" * 6 + phone.mac + b"\x08\x00" + gespielt.udp("0.0.0.0", "255.255.255.255", 68, 67, b"wer bin ich")
    a.seen.clear()
    phone.cable.send(question)
    got = phone.wait(lambda s, d, p, b: (s, d, b[8:]) if p == 17 and b[:4] == struct.pack(">2H", 67, 68) else None)
    right(got == (MINE, "255.255.255.255", b"0.0.0.0:68 fragt"), "a guest without an address is heard and answered", got)
    right(not a.saw("255.255.255.255"), "the answer does not go into the home network")
    a.send(question[:6] + a.mac + question[12:])
    time.sleep(0.5)
    right(not a.saw("255.255.255.255"), "nobody in the home network is answered")
    phone.ip, phone.router = "10.42.0.7", MINE
    got = phone.ask(MINE, 53)
    right(got and got.startswith(b"10.42.0.7:"), "a guest with an address too", got)


def outwards(at, a, phone, tablet):
    """The internet for the guests, as this device."""
    a.seen.clear()
    for guest in (phone, tablet):
        got = guest.ask(FAR, 7, sport=5000)
        right(got == b"a", "a datagram and its answer", got)
        got = guest.fetch(FAR, 80, sport=5000)
        right(got == b"a", "a connection and its answer", got)
        got = guest.ping(FAR)
        right(got == (0, 0, FAR), "an echo", got)
    out = left(a, FAR)
    right(out and all(s == a.guest for s, _ in out), "all of it left with this device's address", out)
    ports = {p for _, p in out if p}
    right(len(ports) == 4 and all(20000 <= p < 40000 for p in ports), "two guests with one port have two outside", ports)
    port = max(ports)
    a.packet(gespielt.udp(FAR, a.guest, 9, port, b"x")), a.packet(gespielt.udp(FAR2, a.guest, 7, port, b"x"))
    a.packet(gespielt.udp(FAR, "10.42.0.7", 7, 5000, b"x"))
    phone.inbox.clear(), tablet.inbox.clear()
    time.sleep(0.5)
    right(not phone.inbox and not tablet.inbox, "nobody but the other side of a conversation gets in", phone.inbox + tablet.inbox)
    said = at("zeige eth1 gaeste_verbindungen")
    right(int(said.rpartition("=")[2] or 0) == 6, "the conversations are counted", said)
    said = at(f"tcp {APP} {FAR} 80")
    right(said == f"von {a.guest} a", "the device's own connections as before", said)


def narrow(at, a, phone):
    """Where a guest does not get."""
    at.rule("offen 7401"), at.rule("ping an")
    at("lauschen 7401")
    right(a.knocks(7401) == SYN | ACK and a.pings(), "an open port and ping from the home network")
    for to in (MINE, a.guest):
        got = phone.fetch(to, 7401, seconds=1), phone.ping(to, seconds=1)
        right(got == (None, None), f"a guest reaches no service of the device ({to})", got)
    a.seen.clear()
    got = phone.fetch(a.base + ".9", 80, seconds=1), phone.ask(a.router, 53, seconds=1), phone.ask("192.168.7.7", 7, seconds=1)
    right(got == (None,) * 3 and not a.saw(a.base + ".9") and not a.saw(a.router) and not a.saw("192.168.7.7"), "nor the home network", got)
    at.rule("eth1: teilen lan")
    got = phone.fetch(a.base + ".9", 80)
    right(got == b"a", "unless the person says so", got)
    at.rule("eth1: teilen an")
    at.rule("sperre tcp 25"), at.rule(f"sperre ziel {FAR2}")
    a.seen.clear()
    got = phone.fetch(FAR, 25, seconds=1), phone.ask(FAR2, 7, seconds=1)
    right(got == (None, None) and not a.saw(FAR) and not a.saw(FAR2), "what is blocked is blocked for guests, too", got)
    at.rule("entsperre tcp 25"), at.rule(f"entsperre ziel {FAR2}")
    at.rule("vpn: nur 203.0.113.200 51820")
    got = phone.ask(FAR, 7, sport=5000, seconds=1), phone.ask(FAR, 7, seconds=1)
    right(got == (None, None) and not a.saw(FAR), "nothing of a guest passes the VPN", got)
    at.rule("vpn: aus")
    got = phone.ask(FAR, 7)
    right(got == b"a", "without the lock it goes again", got)


def forged(at, a, phone, tablet):
    """A guest that says it is somebody else."""
    a.seen.clear()
    for source in ("192.0.2.9", "10.42.1.7", MINE, a.guest, "10.42.0.255"):
        got = phone.ping(FAR, source=source, seconds=0.6)
        right(got is None and not a.saw(FAR), f"a packet that claims to be from {source} goes nowhere", got)
    # …and the one all of this device's own packets go to
    phone.asks_who(MINE, claims=a.router)
    time.sleep(0.3)
    said = at(f"tcp {APP} {FAR} 80")
    right(said == f"von {a.guest} a", "a guest is not taken for the router", said)
    said = at(f"udp {APP} {tablet.ip} 7")
    right(said == "still", "the device's question for a guest reaches it, nobody answers", said)
    heard = tablet.wait(lambda s, d, p, b: (s, b[8:]) if p == 17 and b[2:4] == b"\0\7" else None)
    right(heard == (MINE, b"hallo"), "with the address the guests know", heard)


def told(at, a, phone):
    """What a guest is told when a packet does not go on; and the end."""
    got = phone.ping(FAR, ttl=1)
    right(got == (11, 0, MINE), "one router too many", got)
    at.rule("eth0: internet aus")
    got = phone.ping(FAR)
    right(got == (3, 0, MINE), "no way out", got)
    at.rule("eth0: internet an")
    right(phone.ping(FAR) == (0, 0, FAR), "a way again")
    at.rule("eth1: teilen aus")
    a.seen.clear()
    got = phone.ask(FAR, 7, sport=5000, seconds=1), phone.ping(FAR, seconds=1)
    right(got == (None, None) and not a.saw(FAR), "not shared any more: nothing goes on", got)
    said = at("zeige eth1 teilen"), at("zeige eth1 gaeste_")
    right(said == ("teilen=aus", "") or said == ("teilen=aus", "nichts"), "and the device says so", said)


def dienst():
    """Everything a guest does, from its first question on, with the system's own service."""
    with tempfile.TemporaryDirectory() as work:
        a = gespielt.Net("a", "192.0.2", work, {"wo.example": "192.0.2.77", "ultar.code-craft.tech": FAR})
        g, c = gespielt.Guests("g", work), gespielt.Net("c", "198.51.100", work, way_out=False)
        a.tcp = {80: lambda d: b"a", 443: lambda d: b"", 53: lambda d: struct.pack(">H", len(n := a.names(d[2:]))) + n}
        a.udp[7] = lambda d: b"a"
        phone, tablet = gespielt.Device(g, 1), gespielt.Device(g, 2)
        m = gespielt.boot(sys.argv[2], [a, g, c], work, memory=2048)

        def stage(word, seconds=120):
            m.until(f"HOTSPOT: {word}", seconds)
            end, whole = time.time() + 5, re.compile(rf"^(HOTSPOT: {word}[^\r\n]*)[\r\n]", re.M)
            # (the line comes in pieces)
            while not (said := whole.findall(m.text)) and time.time() < end:
                m.until("\0", 0.2)
            right(said, f"the service: {word}", "; ".join(x for x in m.text.splitlines() if "DIENSTE:" in x)[-400:])
            return (said or [""])[0]

        try:
            m.text = ""
            m.say("/bin/dienstetest --bin /bin --work /tmp/dienste --group-root /sys/fs/cgroup --hotspot")
            stage("fremd", 300)
            c.packet(gespielt.udp("0.0.0.0", "255.255.255.255", 68, 67, b"\1" * 300))
            right(not any(s[3] == 67 for s in c.seen), "no second router where there is one")
            m.say("weiter")
            said = stage("an")
            right(said.split()[2:] == ["eth1", MINE + "/24"], "on, with an address nobody around has", said)
            right(phone.lease(name=b"Telefon") and phone.ip.startswith("10.42.0."), "a guest gets an address", phone.ip)
            right(tablet.lease(name=b"Tablet") and tablet.ip != phone.ip, "the next one another", tablet.ip)
            named = [phone.router, phone.options.get(6), phone.options.get(1)]
            right(named == [MINE, gespielt.ip(MINE), gespielt.ip("255.255.255.0")], "with router and name server", named)
            said = stage("gaeste")
            right(said.endswith("Telefon,Tablet"), "the service knows them by name", said)
            got = phone.name("wo.example"), phone.name("wo.example", by_tcp=True), phone.name("gibt.es.nicht")
            right(got == ("192.0.2.77", "192.0.2.77", 3), "names", got)
            right("wo.example" in a.asked and phone.name("wo.example", a.router) is None, "asked by the device, not by the guest")
            got = phone.fetch(FAR, 80), tablet.ask(FAR, 7), tablet.fetch(a.base + ".9", 80, seconds=1)
            right(got == (b"a", b"a", None), "the internet, and nothing of the home", got)
            m.say("weiter")
            stage("lan")
            got = tablet.fetch(a.base + ".9", 80)
            right(got == b"a", "the home as well, as the person said", got)
            m.say("weiter")
            stage("aus")
            got = phone.fetch(FAR, 80, seconds=1), phone.lease(seconds=1), phone.name("wo.example", MINE)
            right(got == (None, False, None), "off: no way, no address, no names", got)
            m.say("weiter")
            m.until("DIENSTE: ALLES OK", 60)
            right("DIENSTE: ALLES OK" in m.text, "the services' own checks", m.text[-600:])
            right(not a.damaged and not g.damaged, "every checksum is right", a.damaged[:1] + g.damaged[:1])
            right("PANIK" not in m.all and "] verweigert" not in m.all and "kernel panic" not in m.all, "no panic")
        finally:
            m.p.kill()
            if wrong:
                print(m.all[-3000:])


def main():
    with tempfile.TemporaryDirectory() as work:
        a, g = gespielt.Net("a", "192.0.2", work), gespielt.Guests("g", work)
        a.tcp = {80: lambda d: b"a", 25: lambda d: b"a"}
        a.udp[7] = lambda d: b"a"
        phone, tablet = gespielt.Device(g, 1), gespielt.Device(g, 2)
        tablet.ip, tablet.router = "10.42.0.8", MINE
        m = gespielt.boot(sys.argv[1], [a, g], work)
        try:
            at = Desk(m)
            right(a.leases > 0, "an address from the home network")
            at.rule(f"eth1: static {MINE}/24"), at.rule("eth1: teilen an")
            service(at, a, phone)
            outwards(at, a, phone, tablet)
            narrow(at, a, phone)
            forged(at, a, phone, tablet)
            told(at, a, phone)
            right(not a.damaged and not g.damaged, "every checksum is right", a.damaged[:1] + g.damaged[:1])
            m.do("ende", "KARTEN: ende", 10)
            right("KARTEN: ende" in m.text and "PANIK" not in m.all and "kernel panic" not in m.all, "no panic")
        finally:
            m.p.kill()
            if wrong:
                print(m.all[-3000:])


if __name__ == "__main__":
    dienst() if sys.argv[1] == "--dienst" else main()
    print("HOTSPOT: " + ("FEHLER " + "; ".join(wrong) if wrong else "ALLES OK"))
    sys.exit(bool(wrong))
