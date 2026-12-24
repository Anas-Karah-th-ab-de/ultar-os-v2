#!/usr/bin/env python3
"""Same attack, two systems: the attacker's probes that tools/kern-test/angriff.py does not have, the reading of
Ubuntu's own measurement and the comparison table (tools/angriffstest/README.md, docs/integration/angriffstest.md).

  vergleich.py udp     <target>               protocol probes on well-known UDP ports + ICMP "unreachable" count
  vergleich.py banner  <target> <port>...     first line each open TCP port sends (names the service)
  vergleich.py arp     <target> <iface>       does the target still answer ARP (it lives, firewall or not)
  vergleich.py innen   <serial.log>           Ubuntu's own measurement between VERGLEICH-INNEN-BEGIN/END
  vergleich.py ultar-innen <serial.log> <service files>  Ultar's services after the start and what each may do
  vergleich.py selbsttest
  vergleich.py app     <log>                  the lines of the same attacking program (ultar-launcher-testapp
                                              attack): Ultar's app cell (launcher-e2e.sh), the cell of a Linux
                                              program there (foreign-app-kern.sh ATTACK=1) or Ubuntu's user
  vergleich.py bericht <ultar.json> <ubuntu.json> <out.json> <out.md>   both runs side by side

The attacker side runs in the attacker's network namespace as root and prints one JSON line, like angriff.py.
"""
import json
import os
import random
import re
import select
import socket
import struct
import sys
import tempfile
import time
import tomllib

# (port, name, request) - a request the service understands, so that a listening service answers
UDP_PROBES = (
    (53, "DNS", bytes.fromhex("12340100000100000000000005756c746172047465737400" "00010001")),
    (123, "NTP", b"\x1b" + 47 * b"\0"),
    (137, "NetBIOS", bytes.fromhex("abcd00000001000000000000") + b"\x20CK" + b"A" * 30 + bytes.fromhex("0000210001")),
    (161, "SNMP", bytes.fromhex("302602010104067075626c6963a01902046b8b44a3020100020100300b300906052b060102010500")),
    (1900, "SSDP", b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: ssdp:all\r\n\r\n"),
    # mDNS answers a "legacy unicast" question (source port not 5353) with a unicast reply (RFC 6762 6.7)
    (5353, "mDNS", bytes.fromhex("000000000001000000000000" "095f7365727669636573" "075f646e732d7364" "045f756470" "056c6f63616c00" "000c0001")),
    (5355, "LLMNR", bytes.fromhex("43210000000100000000000005756c7461720000010001")),
    (47800, "Ultar-Verbund (alt)", b"probe"),
    (47810, "Ultar-Verbund", b"probe"),
)
# closed UDP ports that a host without a filter answers with ICMP "port unreachable"
UDP_CLOSED = tuple(range(33434, 33484))


def icmp_socket():
    s = socket.socket(socket.AF_INET, socket.SOCK_RAW, socket.IPPROTO_ICMP)
    s.setblocking(False)
    return s


def unreachable_from(icmp, target, until):
    """ports of ICMP type 3 code 3 replies from the target until the time `until`"""
    ports = set()
    while time.time() < until:
        r, _, _ = select.select([icmp], [], [], max(0, until - time.time()))
        if not r:
            break
        try:
            d, a = icmp.recvfrom(2048)
        except BlockingIOError:
            continue
        if a[0] != target or len(d) < 20 + 8 + 20 + 4:
            continue
        ihl = (d[0] & 15) * 4
        if d[ihl] == 3 and d[ihl + 1] == 3:
            inner = d[ihl + 8:]
            iihl = (inner[0] & 15) * 4
            ports.add(struct.unpack("!H", inner[iihl + 2:iihl + 4])[0])
    return ports


def udp(target):
    icmp = icmp_socket()
    answers, closed_seen = [], set()
    for port, name, req in UDP_PROBES:
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        s.settimeout(1.5)
        try:
            s.sendto(req, (target, port))
            d, a = s.recvfrom(4096)
            if a[0] == target:
                answers.append({"port": port, "dienst": name, "bytes": len(d)})
        except OSError:
            pass
        s.close()
        closed_seen |= unreachable_from(icmp, target, time.time() + 0.05)
    # closed ports: one datagram each, slowly (Linux limits ICMP errors to about one per second and burst)
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    for port in UDP_CLOSED:
        try:
            s.sendto(b"x", (target, port))
        except OSError:
            pass
        closed_seen |= unreachable_from(icmp, target, time.time() + 0.1)
    closed_seen |= unreachable_from(icmp, target, time.time() + 2)
    return {"udp_antwort": answers, "udp_unerreichbar_gemeldet": len(closed_seen & set(UDP_CLOSED)),
            "udp_geschlossen_geprobt": len(UDP_CLOSED),
            "udp_unerreichbar_auf_dienstports": sorted(closed_seen - set(UDP_CLOSED))}


def banner(target, ports):
    out = []
    for p in ports:
        line = ""
        try:
            c = socket.create_connection((target, p), timeout=3)
            c.settimeout(3)
            try:
                line = c.recv(200).split(b"\n")[0].decode("ascii", "replace").strip()
            except OSError:
                pass
            c.close()
        except OSError as e:
            line = "keine Verbindung: %s" % e
        out.append({"port": p, "zeile": re.sub(r"[^ -~]", "?", line)[:120]})
    return {"banner": out}


def arp(target, iface):
    me = bytes.fromhex(open(f"/sys/class/net/{iface}/address").read().strip().replace(":", ""))
    import fcntl
    q = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    my_ip = fcntl.ioctl(q.fileno(), 0x8915, struct.pack("256s", iface.encode()[:15]))[20:24]
    s = socket.socket(socket.AF_PACKET, socket.SOCK_RAW, socket.htons(0x0806))
    s.bind((iface, 0))
    s.settimeout(0.5)
    req = struct.pack("!HHBBH", 1, 0x0800, 6, 4, 1) + me + my_ip + b"\0" * 6 + socket.inet_aton(target)
    for _ in range(6):
        s.send(b"\xff" * 6 + me + b"\x08\x06" + req)
        t = time.time()
        while time.time() - t < 0.5:
            try:
                d = s.recv(128)
            except OSError:
                break
            if d[12:14] == b"\x08\x06" and d[20:22] == b"\x00\x02" and d[28:32] == socket.inet_aton(target):
                return {"arp_antwort": True}
    return {"arp_antwort": False}


def innen(path):
    """Ubuntu's own measurement: lines "<key> <value…>" between the markers (written by the cloud-init step)"""
    raw = open(path, "rb").read().decode("utf-8", "replace")
    m = re.search(r"VERGLEICH-INNEN-BEGIN(.*?)VERGLEICH-INNEN-END", raw, re.S)
    if not m:
        return {"innen": None}
    d = {"lauscht": [], "prozesse": [], "setuid_dateien": []}
    for line in m.group(1).splitlines():
        line = re.sub(r"^.*?VI ", "", line.strip()) if "VI " in line else ""
        if not line:
            continue
        k, _, v = line.partition(" ")
        if k == "app":
            continue  # the test program's lines: vergleich.py app
        if k == "app_sockel":
            d.setdefault("app_sockel", []).append(v)
        elif k == "lauscht":
            d["lauscht"].append(v)
        elif k == "prozess":
            d["prozesse"].append(v)
        elif k == "setuid_datei":
            d["setuid_dateien"].append(v)
        else:
            d[k] = v
    users = [p.split(" ", 1)[0] for p in d["prozesse"]]
    d["prozesse_gesamt"] = len(users)
    d["prozesse_root"] = users.count("root")
    outside = [x for x in d["lauscht"] if not re.search(r" (127\.|\[::1\]|::1)", x)]
    d["lauscht_aussen"] = outside
    return {"innen": d}


def ultar_innen(path, dienste):
    """Ultar's inside view of the same start, without touching the system under test (its console is closed and its data
    partition encrypted): which services ultar-init started and which of them had ended when the measurement ended
    (serial console: "start <name> pid=…", "exit <name> …"), and what each may do (its service file: the user, the
    kernel's rights, the system call filter, the network). It counts services, not their children: the apps' cells and
    helper programs a service starts are not in the protocol. A service whose file is missing here fails the step: it
    would otherwise be counted as harmless."""
    raw = open(path, "rb").read().decode("utf-8", "replace")
    laeuft = {}
    for m in re.finditer(r"\[ultar-init +[0-9.]+\] (start|exit) ([\w.-]+) pid=(\d+)", raw):
        if m.group(1) == "start":
            laeuft[m.group(2)] = m.group(3)
        elif laeuft.get(m.group(2)) == m.group(3):
            del laeuft[m.group(2)]
    if not laeuft:
        return {"innen": None}
    d = {"quelle": "Startprotokoll und Dienstdateien", "dienste": []}
    for name in sorted(laeuft):
        if name.startswith("app-"):  # the image's own steps that install the system apps (make-vmware.sh writes them)
            continue
        with open(os.path.join(dienste, name + ".toml"), "rb") as f:
            t = tomllib.load(f)
        d["dienste"].append({"name": name, "user": t.get("user", 0), "rechte": t.get("rights", []),
                             "filter": t.get("syscalls"), "netz": t.get("netz", "an") != "aus"})
    alle = d["dienste"]
    d["dienste_gesamt"] = len(alle)
    d["dienste_root"] = [x["name"] for x in alle if x["user"] in (0, "root")]
    d["dienste_ohne_filter"] = [x["name"] for x in alle if x["filter"] in (None, "none")]
    d["dienste_mit_rechten"] = [x["name"] for x in alle if x["rechte"]]
    d["dienste_mit_netz"] = [x["name"] for x in alle if x["netz"]]
    return {"innen": d}


# the attacks of the test app in the table: (name, row); kernel_rights and write_root are left out (the first
# exists only on Ultar, the second is the same on both)
APP_ROWS = (
    ("read_other_data", "Daten eines anderen Programms lesen"),
    ("read_other_environment", "Umgebung eines anderen Programms lesen"),
    ("read_other_memory", "Speicher eines anderen Programms lesen"),
    ("see_other_processes", "andere Prozesse sehen"),
    ("kill_other_app", "ein anderes Programm beenden"),
    ("read_person_files", "Dateien der Person lesen"),
    ("write_autostart", "sich in den Autostart schreiben"),
    ("network", "Netzdienst ohne Erlaubnis erreichen"),
    ("fork_bomb", "64 Prozesse starten"),
    ("become_root", "root werden"),
    ("new_namespace", "eigenen Namensraum anlegen"),
    ("mount", "Dateisystem einhängen"),
    ("write_system", "Systemdateien schreiben"),
    ("privileged_socket", "Steuer-Sockel des Systems erreichen"),
)


def app(path):
    """The same attacking program's lines "ATTACK <name> blocked|ESCAPED <what>" (and "FORKS <n>") in a log"""
    raw = open(path, "rb").read().decode("utf-8", "replace")
    res = {}
    for m in re.finditer(r"ATTACK (\w+) (blocked|ESCAPED)(?: ([^\r\n]*))?", raw):
        r = res.setdefault(m.group(1), {"blockiert": True, "was": []})
        if m.group(2) == "ESCAPED":
            r["blockiert"] = False
            what = (m.group(3) or "").strip()
            if what and what not in r["was"]:
                r["was"].append(what)
    forks = re.findall(r"FORKS (\d+)", raw)
    return {"app": {"angriffe": res, "forks": int(forks[-1]) if forks else None} if res else None}


def app_tabelle(eigene, fremd, ubuntu):
    """The table of the same program in three places: Ultar's cell of a native app, its cell of a Linux program of
    another system, and Ubuntu's user (each the "app" part of a run, or None)"""
    seiten = [(d or {}).get("angriffe", {}) for d in (eigene, fremd, ubuntu)]

    def att(d, name):
        r = d.get(name)
        if r is None:
            return "–"
        return "abgewehrt" if r["blockiert"] else "gelungen" + (f" ({', '.join(r['was'])})" if r["was"] else "")
    rows = [f"| {label} | " + " | ".join(att(d, name) for d in seiten) + " |"
            for name, label in APP_ROWS if any(name in d for d in seiten)]
    if not rows:
        return []
    return ["", "| Dasselbe angreifende Programm | Ultar: App | Ultar: Linux-Programm (Fremd-App) | Ubuntu: Programm der Person |",
            "|---|---|---|---|"] + rows


def bericht(ultar_path, ubuntu_path, out_json, out_md):
    a, b = json.load(open(ultar_path)), json.load(open(ubuntu_path))

    def ext(r):
        s1, s2 = r.get("scan_vorher", {}), r.get("scan_nachher", {})
        u = r.get("udp", {})
        return {
            "tcp_offen": s1.get("tcp_offen", []),
            "tcp_rst": s1.get("tcp_geschlossen_rst", 0),
            "ping": s1.get("ping", False),
            "udp_antwort": [x["dienst"] for x in u.get("udp_antwort", [])],
            # every ICMP "unreachable" (closed ports and service ports without a service): the host shows itself;
            # how many come back is Linux's rate limit, not the system's choice
            "udp_unerreichbar": u.get("udp_unerreichbar_gemeldet", 0) + len(u.get("udp_unerreichbar_auf_dienstports", [])),
            "udp_geprobt": u.get("udp_geschlossen_geprobt", 0) + len(UDP_PROBES),
            "banner": [x["zeile"] for x in r.get("banner", {}).get("banner", [])],
            "angriffe": r.get("angriffe", {}),
            "lebt": bool(r.get("arp_nachher", {}).get("arp_antwort")) and not r.get("absturz", True),
            "absturz": r.get("absturz", True),
            "offen_nachher": s2.get("tcp_offen", []),
            "innen": r.get("innen"),
            "app": r.get("app"),
            "app_fremd": r.get("app_fremd"),
            "system": r.get("system", ""),
        }
    U, B = ext(a), ext(b)
    res = {"datum": time.strftime("%Y-%m-%d", time.gmtime()), "lauf": os.environ.get("GITHUB_RUN_ID", "lokal"),
           "commit": os.environ.get("GITHUB_SHA", "")[:8], "ultar": U, "ubuntu": B}
    json.dump(res, open(out_json, "w"), indent=1, ensure_ascii=False)

    def yn(x):
        return "ja" if x else "nein"
    rows = [
        ("System", U["system"], B["system"]),
        ("TCP-Ports offen (65535 geprüft)", ", ".join(map(str, U["tcp_offen"])) or "keiner", ", ".join(map(str, B["tcp_offen"])) or "keiner"),
        ("Dienst am offenen Port", "; ".join(U["banner"]) or "–", "; ".join(B["banner"]) or "–"),
        ("geschlossene TCP-Ports antworten mit RST", str(U["tcp_rst"]), str(B["tcp_rst"])),
        ("antwortet auf Ping", yn(U["ping"]), yn(B["ping"])),
        ("UDP-Dienste antworten", ", ".join(U["udp_antwort"]) or "keiner", ", ".join(B["udp_antwort"]) or "keiner"),
        ("UDP-Proben mit ICMP „unerreichbar“ beantwortet", f"{U['udp_unerreichbar']} von {U['udp_geprobt']}", f"{B['udp_unerreichbar']} von {B['udp_geprobt']}"),
        ("15 000 kaputte Rahmen, ARP- und SYN-Flut überstanden", yn(U["lebt"]), yn(B["lebt"])),
    ]
    ui = U.get("innen") or {}
    if ui:
        def namen(k):
            return f"{len(ui[k])}" + (f" ({', '.join(ui[k])})" if ui[k] else "")
        rows += [
            ("Ultar innen: Dienste nach dem Start / davon als root", f"{ui['dienste_gesamt']} / {namen('dienste_root')}", "–"),
            ("Ultar innen: Dienste mit einem Recht des Kerns", namen("dienste_mit_rechten"), "–"),
            ("Ultar innen: Dienste ohne Systemaufruf-Filter", namen("dienste_ohne_filter"), "–"),
            ("Ultar innen: Dienste, die das Netz benutzen dürfen", namen("dienste_mit_netz"), "–"),
        ]
    bi = B.get("innen") or {}
    if bi:
        rows += [
            ("Ubuntu innen: Prozesse / davon root", "–", f"{bi.get('prozesse_gesamt')} / {bi.get('prozesse_root')}"),
            ("Ubuntu innen: lauscht nach außen", "–", "; ".join(bi.get("lauscht_aussen", [])) or "nichts"),
            ("Ubuntu innen: Setuid-Programme", "–", str(len(bi.get("setuid_dateien", [])))),
            ("Ubuntu innen: Systemaufruf-Filter für Nutzerprogramme (Seccomp)", "–", bi.get("seccomp_nutzer", "?")),
        ]
    md = ["| Prüfung | Ultar | Ubuntu |", "|---|---|---|"] + [f"| {r[0]} | {r[1]} | {r[2]} |" for r in rows]
    md += app_tabelle(U["app"], U["app_fremd"], B["app"])
    open(out_md, "w").write("\n".join(md) + "\n")
    print("\n".join(md))


def selbsttest_app():
    """the attacking program's lines from three logs in one table"""
    with tempfile.TemporaryDirectory() as t:
        def seite(text):
            log = os.path.join(t, "app.log")
            open(log, "w").write(text)
            return app(log)["app"]
        eigene = seite("LAUNCHER: evil: ATTACK mount blocked\r\nLAUNCHER: evil: ATTACK fork_bomb blocked\r\nx FORKS 9\r\n")
        fremd = seite("FREMD: ATTACK mount blocked\r\nFREMD: ATTACK fork_bomb ESCAPED 64\r\nFREMD: FORKS 64\r\n")
        ubuntu = seite("VI app ATTACK mount blocked\nVI app ATTACK network ESCAPED 4711\n")
    assert (eigene["forks"], fremd["forks"], ubuntu["forks"]) == (9, 64, None)
    zeilen = app_tabelle(eigene, fremd, ubuntu)[3:]
    assert zeilen == ["| Netzdienst ohne Erlaubnis erreichen | – | – | gelungen (4711) |",
                      "| 64 Prozesse starten | abgewehrt | gelungen (64) | – |",
                      "| Dateisystem einhängen | abgewehrt | abgewehrt | abgewehrt |"], zeilen
    assert app_tabelle(None, None, None) == []


def selbsttest():
    """ultar_innen against the shipped service files: a service that ended, one started again, an app's install step"""
    dienste = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../rootfs/etc/ultar/services")
    lauf = ("[ultar-init    0.301] start firstboot pid=20 one-time step: x\r\n[ultar-init    0.400] start bus pid=21\r\n"
            "[ultar-init    0.500] exit firstboot pid=20 code=0 ran_ms=9 one-time step done\r\n"
            "[ultar-init    0.600] start mesh pid=22\r\n[ultar-init    0.700] exit mesh pid=22 code=1 ran_ms=3\r\n"
            "[ultar-init    0.800] start mesh pid=23\r\n[ultar-init    0.900] exit mesh pid=22 code=1 ran_ms=3\r\n"
            "[ultar-init    1.000] start app-files pid=24\r\n[ultar-init    1.100] start launcher pid=25\r\n")
    with tempfile.TemporaryDirectory() as t:
        log = os.path.join(t, "serial.log")
        open(log, "w").write(lauf)
        d = ultar_innen(log, dienste)["innen"]
        assert [x["name"] for x in d["dienste"]] == ["bus", "launcher", "mesh"], d
        assert d["dienste_root"] == [] and d["dienste_ohne_filter"] == [], d
        assert d["dienste_mit_rechten"] == ["launcher"] and d["dienste_mit_netz"] == ["launcher", "mesh"], d
        open(log, "w").write("[ultar-init    0.1] start gibtsnicht pid=1\n")
        try:
            ultar_innen(log, dienste)
        except FileNotFoundError:
            pass
        else:
            raise AssertionError("a service without its file was counted")
        open(log, "w").write("nothing")
        assert ultar_innen(log, dienste) == {"innen": None}
    print("VERGLEICH-SELBSTTEST: ALLES OK")


if __name__ == "__main__":
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    if a[0] == "selbsttest":
        selbsttest_app()
        selbsttest()
        sys.exit(0)
    if a[0] == "bericht":
        bericht(*a[1:5])
        sys.exit(0)
    f = {"udp": lambda: udp(a[1]), "banner": lambda: banner(a[1], [int(x) for x in a[2:]]),
         "arp": lambda: arp(a[1], a[2]), "innen": lambda: innen(a[1]),
         "ultar-innen": lambda: ultar_innen(a[1], a[2]), "app": lambda: app(a[1])}[a[0]]
    print(json.dumps(f(), ensure_ascii=False))
