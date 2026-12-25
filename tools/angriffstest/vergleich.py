#!/usr/bin/env python3
"""Same attack, two systems: the attacker's probes that tools/kern-test/angriff.py does not have, the reading of
Ubuntu's own measurement and the comparison table (tools/angriffstest/README.md, docs/integration/angriffstest.md).

  vergleich.py udp     <target>               protocol probes on well-known UDP ports + ICMP "unreachable" count
  vergleich.py banner  <target> <port>...     first line each open TCP port sends (names the service)
  vergleich.py arp     <target> <iface>       does the target still answer ARP (it lives, firewall or not)
  vergleich.py innen   <serial.log>           Ubuntu's own measurement between VERGLEICH-INNEN-BEGIN/END
  vergleich.py desktop-antworten <ubuntu-innen.py> <password hash>  the answers for Ubuntu Desktop's installer
  vergleich.py ultar-innen <serial.log> <service files>  Ultar's services after the start and what each may do
  vergleich.py selbsttest
  vergleich.py app     <log>                  the lines of the same attacking program (ultar-launcher-testapp
                                              attack): Ultar's app cell (launcher-e2e.sh), the cell of a Linux
                                              program there (foreign-app-kern.sh ATTACK=1) or Ubuntu's user
  vergleich.py bericht <ultar.json> <ubuntu.json> <out.json> <out.md> [<ubuntu-desktop.json>]   side by side

The attacker side runs in the attacker's network namespace as root and prints one JSON line, like angriff.py.
"""
import base64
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


INNEN_DIENST = """[Unit]
Description=Measurement of tools/angriffstest (reads only)
After=multi-user.target graphical.target
[Service]
Type=oneshot
Environment=WARTE=90
ExecStart=/usr/bin/python3 /var/tmp/ubuntu-innen.py
"""


def desktop_antworten(skript, passwort):
    """The answers for Ubuntu Desktop's installer (autoinstall, as cloud-config; JSON is YAML): everything as it offers it, one
    person, no network. The installed system gets the measurement as a service of the first start, and the kernel's
    messages on the serial port (the server image has them there by default)."""
    def ablegen(ziel, inhalt):
        return f"echo {base64.b64encode(inhalt).decode()} | base64 -d > /target{ziel}"
    with open(skript, "rb") as f:
        innen_skript = f.read()
    wants = "/etc/systemd/system/graphical.target.wants"
    return "#cloud-config\n" + json.dumps({"autoinstall": {
        "version": 1, "locale": "en_US.UTF-8", "keyboard": {"layout": "us"}, "source": {"id": "ubuntu-desktop-minimal"},
        "identity": {"hostname": "ubuntu", "realname": "Person", "username": "person", "password": passwort},
        "late-commands": [
            ablegen("/var/tmp/ubuntu-innen.py", innen_skript),
            ablegen("/etc/systemd/system/vergleich-innen.service", INNEN_DIENST.encode()),
            f"mkdir -p /target{wants} && ln -sf ../vergleich-innen.service /target{wants}/vergleich-innen.service",
            "sed -i 's/^GRUB_CMDLINE_LINUX=.*/GRUB_CMDLINE_LINUX=\"console=tty0 console=ttyS0\"/' /target/etc/default/grub",
            "curtin in-target --target=/target -- update-grub"],
        "shutdown": "poweroff"}}, indent=1) + "\n"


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


def kurz(r):
    """what the table and the website show of one side's results"""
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


def netz_zeilen(seiten):
    """[row name, one value per side]: what an attacker sees from outside"""
    def liste(k):
        return [", ".join(map(str, s[k])) or "keiner" for s in seiten]
    return [
        ["System", *(s["system"] for s in seiten)],
        ["TCP-Ports offen (65535 geprüft)", *liste("tcp_offen")],
        ["Dienst am offenen Port", *("; ".join(s["banner"]) or "–" for s in seiten)],
        ["geschlossene TCP-Ports antworten mit RST", *(str(s["tcp_rst"]) for s in seiten)],
        ["antwortet auf Ping", *("ja" if s["ping"] else "nein" for s in seiten)],
        ["UDP-Dienste antworten", *liste("udp_antwort")],
        ["UDP-Proben mit ICMP „unerreichbar“ beantwortet", *(f"{s['udp_unerreichbar']} von {s['udp_geprobt']}" for s in seiten)],
        ["15 000 kaputte Rahmen, ARP- und SYN-Flut überstanden", *("ja" if s["lebt"] else "nein" for s in seiten)],
    ]


def innen_zeilen(ultar, linux):
    """the inside views: Ultar counts services, Ubuntu processes - rows of their own, a dash on the other side"""
    zeilen, ui = [], ultar.get("innen") or {}
    if ui:
        def namen(k):
            return f"{len(ui[k])}" + (f" ({', '.join(ui[k])})" if ui[k] else "")
        for name, wert in (("Dienste nach dem Start / davon als root", f"{ui['dienste_gesamt']} / {namen('dienste_root')}"),
                           ("Dienste mit einem Recht des Kerns", namen("dienste_mit_rechten")),
                           ("Dienste ohne Systemaufruf-Filter", namen("dienste_ohne_filter")),
                           ("Dienste, die das Netz benutzen dürfen", namen("dienste_mit_netz"))):
            zeilen.append([f"Ultar innen: {name}", wert, *("–" for _ in linux)])
    if any(s.get("innen") for s in linux):
        def je(f):
            return ["–", *(f(s["innen"]) if s.get("innen") else "nicht gemessen" for s in linux)]
        zeilen += [
            ["Ubuntu innen: Prozesse / davon root", *je(lambda i: f"{i.get('prozesse_gesamt')} / {i.get('prozesse_root')}")],
            ["Ubuntu innen: lauscht nach außen", *je(lambda i: "; ".join(i.get("lauscht_aussen", [])) or "nichts")],
            ["Ubuntu innen: Setuid-Programme", *je(lambda i: str(len(i.get("setuid_dateien", []))))],
            ["Ubuntu innen: Systemaufruf-Filter für Nutzerprogramme (Seccomp)", *je(lambda i: i.get("seccomp_nutzer", "?"))],
        ]
    return zeilen


def app_zeilen(spalten):
    """the same attacking program, one column per way it runs; [] when nobody ran it"""
    def att(app, name):
        r = ((app or {}).get("angriffe") or {}).get(name)
        if r is None:
            return "–"
        return "abgewehrt" if r["blockiert"] else "gelungen" + (f" ({', '.join(r['was'])})" if r["was"] else "")
    return [[label, *(att(a, name) for a in spalten)] for name, label in APP_ROWS if any(att(a, name) != "–" for a in spalten)]


def tabelle(kopf, zeilen):
    return ["| " + " | ".join(kopf) + " |", "|" + "---|" * len(kopf)] + ["| " + " | ".join(z) + " |" for z in zeilen]


def bericht(ultar_path, ubuntu_path, out_json, out_md, desktop_path=None):
    """The table and the file for the website. Ubuntu Desktop only when it was measured (its ISO lies on few computers)."""
    U, B = kurz(json.load(open(ultar_path))), kurz(json.load(open(ubuntu_path)))
    D = kurz(json.load(open(desktop_path))) if desktop_path and os.path.exists(desktop_path) else None
    res = {"datum": time.strftime("%Y-%m-%d", time.gmtime()), "lauf": os.environ.get("GITHUB_RUN_ID", "lokal"),
           "commit": os.environ.get("GITHUB_SHA", "")[:8], "ultar": U, "ubuntu": B, "ubuntu_desktop": D}
    json.dump(res, open(out_json, "w"), indent=1, ensure_ascii=False)
    linux = [B] + ([D] if D else [])
    namen = ["Ubuntu Server"] + (["Ubuntu Desktop"] if D else [])
    md = tabelle(["Prüfung", "Ultar", *namen], netz_zeilen([U, *linux]) + innen_zeilen(U, linux))
    if not D:
        md += ["", "Ubuntu Desktop: in diesem Lauf nicht gemessen (kein Abbild auf dem Rechner, docs/integration/angriffstest.md)."]
    # the foreign app only when a run made it: tools/angriffstest/vergleich.sh reads out/vergleich/ultar-fremd-app.log
    wege = [("Ultar, Store-App", U["app"])] + ([("Ultar, Linux-Programm", U["app_fremd"])] if U["app_fremd"] else [])
    wege += [(f"{n}, Programm der Person", s["app"]) for n, s in zip(namen, linux)]
    zeilen = app_zeilen([a for _, a in wege])
    if zeilen:
        md += ["", *tabelle(["Dasselbe angreifende Programm", *(n for n, _ in wege)], zeilen)]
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
    zeilen = app_zeilen([eigene, fremd, ubuntu])
    assert zeilen == [["Netzdienst ohne Erlaubnis erreichen", "–", "–", "gelungen (4711)"],
                      ["64 Prozesse starten", "abgewehrt", "gelungen (64)", "–"],
                      ["Dateisystem einhängen", "abgewehrt", "abgewehrt", "abgewehrt"]], zeilen
    assert app_zeilen([None, None, None]) == []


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
    selbsttest_app()
    selbsttest_bericht()
    selbsttest_desktop()
    print("VERGLEICH-SELBSTTEST: ALLES OK")


def selbsttest_bericht():
    """two, three sides and the foreign app: every row as many cells as the head, what is missing says so"""
    def angriff(**a):
        return {"angriffe": {k: {"blockiert": v == "", "was": [v] if v else []} for k, v in a.items()}, "forks": 1}
    seite = {"system": "S", "scan_vorher": {"tcp_offen": [22], "ping": True}, "arp_nachher": {"arp_antwort": True}, "absturz": False,
             "innen": {"prozesse_gesamt": 9, "prozesse_root": 4, "lauscht_aussen": ["udp 0.0.0.0:5353"], "seccomp_nutzer": "0"},
             "app": angriff(network="127.0.0.1:631", mount="")}
    ultar = {**seite, "innen": None, "scan_vorher": {}, "app": angriff(network="", mount="")}
    with tempfile.TemporaryDirectory() as t:
        def lauf(u, desktop):
            for n, d in (("u", u), ("b", seite), ("d", desktop)):
                if d:
                    json.dump(d, open(os.path.join(t, n), "w"))
                elif os.path.exists(os.path.join(t, n)):
                    os.remove(os.path.join(t, n))
            with open(os.devnull, "w") as leer:
                aus, sys.stdout = sys.stdout, leer
                try:
                    bericht(*(os.path.join(t, n) for n in ("u", "b", "out.json", "out.md", "d")))
                finally:
                    sys.stdout = aus
            md = open(os.path.join(t, "out.md")).read()
            for teil in md.split("\n\n"):
                breite = {z.count("|") for z in teil.splitlines() if z.startswith("|")}
                assert len(breite) <= 1, md
            return md, json.load(open(os.path.join(t, "out.json")))
        md, d = lauf(ultar, None)
        assert "Ubuntu Desktop: in diesem Lauf nicht gemessen" in md and d["ubuntu_desktop"] is None, md
        assert "| Netzdienst ohne Erlaubnis erreichen | abgewehrt | gelungen (127.0.0.1:631) |" in md, md
        md, d = lauf({**ultar, "app_fremd": angriff(network="", read_person_files="x")}, seite)
        assert "| Prüfung | Ultar | Ubuntu Server | Ubuntu Desktop |" in md and d["ubuntu_desktop"]["tcp_offen"] == [22], md
        assert "| Ultar, Store-App | Ultar, Linux-Programm | Ubuntu Server, Programm der Person | Ubuntu Desktop," in md, md
        assert "| Dateien der Person lesen | – | gelungen (x) | – | – |" in md, md


def selbsttest_desktop():
    """the answers are cloud-config, carry the measurement unchanged and ask for no network"""
    skript = os.path.join(os.path.dirname(os.path.abspath(__file__)), "ubuntu-innen.py")
    text = desktop_antworten(skript, "$6$x$y")
    kopf, _, rest = text.partition("\n")
    a = json.loads(rest)["autoinstall"]
    assert kopf == "#cloud-config" and a["version"] == 1 and a["identity"]["password"] == "$6$x$y" and "network" not in a and "packages" not in a
    b64 = re.match(r"echo (\S+) \| base64 -d > /target/var/tmp/ubuntu-innen.py$", a["late-commands"][0]).group(1)
    assert base64.b64decode(b64) == open(skript, "rb").read()


if __name__ == "__main__":
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    if a[0] == "selbsttest":
        selbsttest_app()
        selbsttest()
        sys.exit(0)
    if a[0] == "bericht":
        bericht(*a[1:6])
        sys.exit(0)
    if a[0] == "desktop-antworten":
        sys.stdout.write(desktop_antworten(a[1], a[2]))
        sys.exit(0)
    f = {"udp": lambda: udp(a[1]), "banner": lambda: banner(a[1], [int(x) for x in a[2:]]),
         "arp": lambda: arp(a[1], a[2]), "innen": lambda: innen(a[1]),
         "ultar-innen": lambda: ultar_innen(a[1], a[2]), "app": lambda: app(a[1])}[a[0]]
    print(json.dumps(f(), ensure_ascii=False))
