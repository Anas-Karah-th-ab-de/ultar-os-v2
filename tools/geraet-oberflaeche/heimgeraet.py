#!/usr/bin/env python3
"""Ersatzgerät im Heimnetz: ein Router oder Netzspeicher als Programm, für den Beleg am Gerät, dass der Browser ihn nach einer Frage öffnet
und eine Seite aus dem Internet ihn nie erreicht (OFFEN-PLAN 2.10b, docs/technik/browser.md „Seiten im Heimnetz“). Nur Python 3, Linux und Windows.

    python3 heimgeraet.py [--port 8181] [--nur-hier] [--ordner heimgeraet]

Es steht auf einem anderen Rechner im selben Netz und sagt beim Start seine Adresse; für eine Probe-VM auf ihrem Rechner genügt --nur-hier
(sie sieht ihn unter 10.0.2.2). Offen antwortet es unter <port>, verschlüsselt unter <port>+1 mit einem Zertifikat, das es sich selbst
ausstellt (openssl, Wegwerfschlüssel im Ordner); ohne openssl gibt es nur den offenen Weg.

Damit eine Prüfung ohne Mensch daneben auskommt, zählt es mit und antwortet auf einfache Fragen:
`wget -q -O - http://<IP>:8181/stand` nennt „2 Seiten, 1 verschlüsselt, 0 aus dem Internet“, `…/leer` beginnt von vorn, `…/sechs` nennt seine
öffentliche IPv6-Adresse, wenn es eine hat.
„Aus dem Internet“ ist, was die Probeseite proben/browser/angriff.html versucht: Ihre Wege tragen alle „angriff“ im Namen.
"""
import argparse
import http.server
import os
import shutil
import socket
import ssl
import subprocess
import sys
import threading

SEITE = """<!doctype html><html lang=de><head><meta charset=utf-8><title>Probe-Router</title><style>
body{margin:40px;font:24px sans-serif;background:#fff;color:#111}</style></head><body><h1>%s</h1>
<p>Selbst gebaut</p><p id=e>Eigenes: offen</p><p id=h>Internet: offen</p><p><a href="http://203.0.113.96:8096/schutz.html?hinaus">Weiter ins Internet</a></p>
<script>
document.cookie='geraet=angemeldet; max-age=9999';
function sag(wo,was){document.getElementById(wo).textContent=was}
fetch('/eigenes').then(function(){sag('e','Eigenes: erreicht')},function(){sag('e','Eigenes: fehlt')});
fetch('http://203.0.113.96:8096/schutz.html',{mode:'cors'}).then(function(){sag('h','Internet: erreicht')},function(){sag('h','Internet: zu')});
</script></body></html>"""


class Zaehler:
    """Was ankam, seit dem Start oder dem letzten `/leer`."""

    def __init__(self):
        self.sperre, self.wege = threading.Lock(), []

    def nimm(self, weg, sicher):
        with self.sperre:
            if weg == "/leer":
                self.wege = []
            elif weg not in ("/stand", "/sechs"):
                self.wege.append((weg, sicher))
            angriff = [w for w, _ in self.wege if "angriff" in w]
            offen = [s for w, s in self.wege if w == "/"]
        letzter = f", zuletzt {angriff[-1]}" if angriff else ""
        return f"{len(offen)} Seiten, {sum(offen)} verschlüsselt, {len(angriff)} aus dem Internet{letzter}\n"


def antworten(zaehler, sicher):
    class Antwort(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            weg = self.path.split("?")[0]
            stand = zaehler.nimm(weg, sicher)
            stand = sechs(self.server.server_port) + "\n" if weg == "/sechs" else stand
            text = stand if weg in ("/stand", "/leer", "/sechs") else SEITE % ("Probe-Router, verschlüsselt" if sicher else "Hier ist der Probe-Router")
            if weg not in ("/stand", "/sechs"):
                print(f"HEIMGERAET: {'https' if sicher else 'http '} {self.command} {self.path[:120]}", flush=True)
            daten = text.encode()
            self.send_response(200 if weg in ("/", "/stand", "/leer", "/sechs", "/eigenes") else 404)
            self.send_header("Content-Type", f"text/{'plain' if text == stand else 'html'}; charset=utf-8")
            self.send_header("Content-Length", str(len(daten)))
            self.end_headers()
            if self.command != "HEAD":
                self.wfile.write(daten)

        do_HEAD = do_POST = do_OPTIONS = do_GET

        def log_message(self, *_):
            pass

    return Antwort


def ausweis(ordner):
    """Der Schlüssel des Geräts, einer je Ordner; niemand bürgt für ihn."""
    cert, key = (os.path.join(ordner, n) for n in ("ausweis.pem", "ausweis.key.pem"))
    if not os.path.exists(key):
        if not shutil.which("openssl"):
            print("HEIMGERAET: openssl fehlt, nur der offene Weg", flush=True)
            return None
        subprocess.run(["openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-days", "30",
                        "-subj", "/CN=heimgeraet", "-keyout", key, "-out", cert],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    zusammen = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    zusammen.load_cert_chain(cert, key)
    return zusammen


def eigene(art, ziel):
    """Die Adresse dieses Rechners im Netz, None ohne (es geht nichts hinaus: UDP ohne Senden)."""
    try:
        with socket.socket(art, socket.SOCK_DGRAM) as s:
            s.connect((ziel, 9))
            return s.getsockname()[0]
    except OSError:
        return None


def sechs(port):
    adresse = eigene(socket.AF_INET6, "2606:4700::1111")
    return f"[{adresse}]:{port}" if adresse else "keine"


class Server(http.server.ThreadingHTTPServer):
    """Ein Horcher für IPv4 oder, mit einem Doppelpunkt in der Adresse, für IPv6 allein."""

    def __init__(self, wo, antwort):
        self.address_family = socket.AF_INET6 if ":" in wo[0] else socket.AF_INET
        super().__init__(wo, antwort)

    def server_bind(self):
        if self.address_family == socket.AF_INET6:
            self.socket.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 1)
        super().server_bind()


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--port", type=int, default=8181)
    p.add_argument("--nur-hier", action="store_true")
    p.add_argument("--ordner", default="heimgeraet")
    wahl = p.parse_args()
    os.makedirs(wahl.ordner, mode=0o700, exist_ok=True)
    zaehler, tls, hier = Zaehler(), ausweis(wahl.ordner), ("127.0.0.1", "::1") if wahl.nur_hier else ("", "::")
    laufend = []
    for port, schutz, wo in [(p, s, w) for p, s in ((wahl.port, None), (wahl.port + 1, tls)) if s or p == wahl.port for w in hier]:
        try:
            server = Server((wo, port), antworten(zaehler, schutz is not None))
        except OSError as e:
            if ":" not in wo:
                raise
            print(f"HEIMGERAET: ohne IPv6 ({e})", flush=True)
            continue
        if schutz:   # der Handschlag gehört in den Faden der Verbindung: WebKit öffnet eine auf Vorrat und sagt darauf lange nichts
            server.socket = schutz.wrap_socket(server.socket, server_side=True, do_handshake_on_connect=False)
        laufend.append(threading.Thread(target=server.serve_forever))
        laufend[-1].start()
    adresse = "10.0.2.2" if wahl.nur_hier else eigene(socket.AF_INET, "192.0.2.1") or "127.0.0.1"
    print(f"HEIMGERAET: http://{adresse}:{wahl.port}/" + (f" und https://{adresse}:{wahl.port + 1}/" if tls else ""), flush=True)
    for faden in laufend:
        faden.join()


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(0)
