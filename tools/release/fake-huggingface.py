#!/usr/bin/env python3
"""Ersatz fuer den Teil von Hugging Face, den modell-holen.py benutzt, und fuer den Store-Server der Modellpakete –
nur fuer die Tests (test-models.sh, test-deliver.sh).

  fake-huggingface.py <ordner> <port-datei> [--licence mit] [--break BYTE] [--no-range] [--redirect]

<ordner>/<wer>/<was>/<datei> gibt es unter /api/models/<wer>/<was>/revision/<fassung> (Lizenz, Groesse, SHA-256) und
/<wer>/<was>/resolve/<fassung>/<datei> (302 auf /speicher/…, mit Range); <ordner>/store/… liegt unter /store/…. Mit
--break endet jede Antwort des Speichers und jeder Teil des Stores nach so vielen Byte. --no-range: der Store schickt immer die
ganze Datei; --redirect: er leitet jede Anfrage um (beides, was ein Geraet nicht brauchen kann).
"""
import argparse
import hashlib
import json
import os
import re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

FASSUNG = "0123456789abcdef0123456789abcdef01234567"


class H(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass

    def kurz(self, code, body=b"", **kopf):
        self.send_response(code)
        self.send_header("Content-Length", str(len(body)))
        for k, v in kopf.items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(body)

    def datei(self, pfad, bricht):
        if not os.path.isfile(pfad):
            return self.kurz(404)
        with open(pfad, "rb") as f:
            alles = f.read()
        m = None if A.no_range else re.match(r"bytes=(\d+)-$", self.headers.get("Range", ""))
        ab = int(m[1]) if m else 0
        rest = alles[ab:]
        self.send_response(206 if m else 200)
        if m:
            self.send_header("Content-Range", f"bytes {ab}-{len(alles) - 1}/{len(alles)}")
        self.send_header("Content-Length", str(len(rest)))
        self.end_headers()
        self.wfile.write(rest[:A.bruch] if bricht and A.bruch else rest)

    def do_GET(self):
        pfad = self.path.split("?")[0]
        if ".." in pfad:
            return self.kurz(400)
        if m := re.match(r"^/api/models/([^/]+/[^/]+)/revision/(main|%s)$" % FASSUNG, pfad):
            ordner = os.path.join(A.ordner, m[1])
            if not os.path.isdir(ordner):
                return self.kurz(404)
            liste = []
            for n in sorted(os.listdir(ordner)):
                with open(os.path.join(ordner, n), "rb") as f:
                    d = f.read()
                liste.append({"rfilename": n, "size": len(d), "lfs": {"sha256": hashlib.sha256(d).hexdigest()}})
            doc = {"sha": FASSUNG, "cardData": {"license": A.licence}, "tags": ["gguf", "license:" + A.licence], "siblings": liste}
            return self.kurz(200, json.dumps(doc).encode())
        if m := re.match(r"^/([^/]+/[^/]+)/resolve/%s/(.+)$" % FASSUNG, pfad):
            return self.kurz(302, Location=f"http://127.0.0.1:{self.server.server_port}/speicher/{m[1]}/{m[2]}")
        if pfad.startswith("/speicher/"):
            return self.datei(os.path.join(A.ordner, pfad[len("/speicher/"):]), True)
        if pfad.startswith("/store/") and A.redirect:
            return self.kurz(302, Location=f"http://127.0.0.1:{self.server.server_port}/anders{pfad}")
        if pfad.startswith("/store/"):
            return self.datei(os.path.join(A.ordner, pfad[1:]), re.match(r"^[0-9a-f]{64}$", os.path.basename(pfad)))
        self.kurz(404)


p = argparse.ArgumentParser()
p.add_argument("ordner")
p.add_argument("port")
p.add_argument("--licence", default="apache-2.0")
p.add_argument("--break", dest="bruch", type=int, default=0)
p.add_argument("--no-range", action="store_true")
p.add_argument("--redirect", action="store_true")
A = p.parse_args()
S = ThreadingHTTPServer(("127.0.0.1", 0), H)
with open(A.port + ".part", "w") as f:
    f.write(str(S.server_port))
os.replace(A.port + ".part", A.port)
S.serve_forever()
