#!/usr/bin/env python3
"""The person's rules for networks and apps through the system's own network service (OFFEN-PLAN 8.2b, N5 and N6), on the Ultar
kernel with two played networks (gespielt.py). In the machine `dienstetest --nets` sets the rules over the bus and looks at what
a program reaches; here is looked at what each network got to see.

   regeln-e2e.py <esp.img with the services>        last line `REGELN-NETZ: ALLES OK` or `REGELN-NETZ: FEHLER …`"""
import os
import re
import sys
import tempfile

import gespielt

FAR = "203.0.113.9"
INNER, ONLY_A = "wiki.firma.example", "nur-a.example"


def main():
    with tempfile.TemporaryDirectory() as work:
        a = gespielt.Net("a", "192.0.2", work, {"wo.example": "192.0.2.77", ONLY_A: "192.0.2.78", "ultar.code-craft.tech": FAR})
        b = gespielt.Net("b", "198.51.100", work, {"wo.example": "198.51.100.77", "ultar.code-craft.tech": FAR, INNER: "198.51.100.30"})
        for n in (a, b):
            n.tcp = {80: lambda d, n=n: n.name.encode(), 443: lambda d: b""}
        m = gespielt.boot(sys.argv[1], [a, b], work, memory=2048)
        try:
            m.do("/bin/dienstetest --bin /bin --work /tmp/dienste --group-root /sys/fs/cgroup --nets", "DIENSTE: ALLES OK", 500)
            m.until("DIENSTE: FEHLER", 1)
            m.until("\n>", 2)
        finally:
            m.p.kill()
    if log := os.environ.get("LOG"):
        with open(log, "w") as f:
            f.write(m.all)
    for line in m.text.splitlines():
        if re.search(r"REGELN:|DIENSTE: (ALLES|FEHLER)|\[filter\].*verweigert|PANIK", line):
            print("  " + line.strip()[:220])
    wrong = []
    if "DIENSTE: ALLES OK" not in m.text:
        wrong.append("the services' own check")
    if re.search(r"\[filter\].*verweigert|PANIK", m.all):
        wrong.append("a refused system call or a panic")
    if INNER in a.asked or INNER not in b.asked:
        wrong.append(f"the company's name was asked at the wrong server: a {a.asked.count(INNER)}, b {b.asked.count(INNER)}")
    if ONLY_A in a.asked:
        wrong.append("a name of the app went to the network it may not use")
    if any(s[2] in (6, 17) and s[0] == a.guest for s in b.seen) or any(s[2] in (6, 17) and s[0] == b.guest for s in a.seen):
        wrong.append("a packet with the address of the other network")
    print(f"  a: {len(a.seen)} packets, asked {sorted(set(a.asked))}; b: {len(b.seen)}, asked {sorted(set(b.asked))}")
    print("REGELN-NETZ: " + ("FEHLER " + "; ".join(wrong) if wrong else "ALLES OK"))
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
