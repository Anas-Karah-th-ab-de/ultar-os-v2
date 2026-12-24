#!/usr/bin/env python3
"""The tests' own 802.1X server (`system/core/ultar-eap/tests/partner`) against wpa_supplicant (OFFEN-PLAN 8.5): the peer of
this system is tested against that server, so the server has to be right towards somebody else. Runs inside a user and network
namespace of its own (eap-partner.sh): two ends of a virtual cable, wpa_supplicant (`-D wired`) at one, this script with the
server at the other.

   eap-partner.py <server program>

Right is, for EAP-TLS, PEAP-MSCHAPv2 (with the binding to the tunnel required), EAP-TTLS with PAP and with MSCHAPv2, each over
TLS 1.2 and 1.3: wpa_supplicant signs in and has the same key as the server. Last line `EAP-PARTNER: ALLES OK`."""
import os
import re
import select
import socket
import subprocess
import sys
import tempfile
import time

GROUP = bytes.fromhex("0180c2000003")
USER, PASSWORD = "mona@firma.example", "Sesam öffne dich"
CASES = [("tls", "TLS", ""), ("peap", "PEAP", "auth=MSCHAPV2"), ("ttls", "TTLS", "auth=PAP"), ("ttls", "TTLS", "auth=MSCHAPV2")]


def config(work, eap, inner, version):
    phase1 = f"tls_disable_tlsv1_3={int(version == '1.2')}" + (" crypto_binding=2" if eap == "PEAP" else "")
    lines = [f"eap={eap}", f'identity="{USER}"', f'ca_cert="{work}/ca.pem"', 'domain_suffix_match="firma.example"',
             "key_mgmt=IEEE8021X", "eapol_flags=0", f'phase1="{phase1}"']
    if eap == "TLS":
        lines += [f'client_cert="{work}/device.pem"', f'private_key="{work}/device.key"']
    else:
        lines += [f'anonymous_identity="anonymous@firma.example"', f'password="{PASSWORD}"',
                  f'phase2="{inner}"']
    return "ap_scan=0\nnetwork={\n" + "\n".join(lines) + "\n}\n"


def one(program, method, eap, inner, version):
    with tempfile.TemporaryDirectory() as work:
        server = subprocess.Popen([program, method, version, work], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        assert server.stdout.readline().strip() == "BEREIT"
        with open(work + "/w.conf", "w") as f:
            f.write(config(work, eap, inner, version))
        s = socket.socket(socket.AF_PACKET, socket.SOCK_RAW, socket.htons(0x888e))
        s.bind(("eap0", 0x888e))
        mine = s.getsockname()[4]
        log = open(work + "/w.log", "w+")
        w = subprocess.Popen(["wpa_supplicant", "-D", "wired", "-i", "eap1", "-c", work + "/w.conf", "-dd", "-K"], stdout=log, stderr=subprocess.STDOUT)
        key, end = None, time.time() + 25
        while time.time() < end and key is None:
            ready, _, _ = select.select([s, server.stdout], [], [], 0.5)
            if s in ready:
                f, address = s.recvfrom(2000)
                if address[2] != socket.PACKET_OUTGOING:
                    server.stdin.write(f[14:].hex() + "\n")
            if server.stdout in ready:
                line = server.stdout.readline().strip()
                if line.startswith("ANGEMELDET"):
                    key = line.split()[1]
                elif line == "ABGELEHNT":
                    break
                else:
                    s.send(GROUP + mine + b"\x88\x8e" + bytes.fromhex(line))
        time.sleep(1)
        w.kill()
        server.kill()
        log.seek(0)
        text = log.read()
        # (the key as wpa_supplicant prints it: "EAP-PEAP: Derived key - hexdump(len=64): ..")
        theirs = [x.replace(" ", "") for x in re.findall(r"(?:Derived key|Derived EMSK|MSK|session key)[^\n]*hexdump\(len=64\): ([0-9a-f ]+)", text)]
        good = "CTRL-EVENT-EAP-SUCCESS" in text and key is not None and key in theirs
        print(("ok     " if good else "FEHLER ") + f"{eap} {inner} over TLS {version}: signed in, same key", flush=True)
        if not good:
            print(f"  server's key {key}\n  theirs {theirs}")
            print("\n".join(x for x in text.splitlines() if re.search(r"EAP|TLS:|SSL", x))[-3000:])
        return good


def main():
    for c in ("link add eap0 type veth peer name eap1", "link set eap0 up", "link set eap1 up"):
        subprocess.run(["ip", *c.split()], check=True)
    good = all([one(sys.argv[1], *case, version) for case in CASES for version in ("1.2", "1.3")])
    print("EAP-PARTNER: " + ("ALLES OK" if good else "FEHLER"))
    return not good


sys.exit(main())
