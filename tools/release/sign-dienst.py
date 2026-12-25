#!/usr/bin/env python3
"""Signing service of the GitHub delivery on the owner's runner `ultar-signer` (docs/archiv/integration/delivery.md,
"Signing service"). The seven online keys live on the runner's encrypted volume and are readable only by the user
of this service; the delivery job reaches it only through a Unix socket (tools/release/dienst-signer.sh) and never
sees a key. A signature is made only for a release the owner approved on his own computer:

  * the job sends the approval list (tools/release/freigabe.sh liste) with the owner's SSH signatures and the path of
    the release files; freigabe.sh pruefen - the copy installed with this service, not the job's - checks that the
    files are exactly the approved ones and that FREIGABE_MIN people of the service's own allowed-signers file signed;
  * an approval is good for WINDOW seconds from its first use and never again (state in STATE_DIR), so an old or a
    copied approval signs nothing later;
  * every answer is written to the audit log.

Protocol (one request per connection): one JSON line
  {"cmd": "public"|"sign"|"sign-digest", "name": <key>, "msg": <base64>, "liste": <text>, "sigs": {<name>: <text>},
   "dir": <absolute path>}
answered by one JSON line {"ok": true, "out": <base64>} or {"ok": false, "error": <text>}.

Run by systemd socket activation (ultar-sign.socket, Accept=yes: stdin/stdout are the connection) or, for the
staging test, with --listen <socket path>. Configuration in the environment of the unit:
  SIGN_KEY_DIR (default /opt/ultar/schluessel/keys), SIGN_SIGNERS (default /etc/ultar-sign/freigabe-signers),
  SIGN_MIN (default 2; 0 = test phase: signs without an approval, the keys still never leave), SIGN_WINDOW (seconds, default 7200), SIGN_STATE (default /var/lib/ultar-sign),
  SIGN_LOG (default /var/log/ultar-sign/audit.log), SIGN_LIB (default: the directory of this file - freigabe.sh and
  secret-signer.sh are taken from there).
"""
import base64
import hashlib
import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import time

LIB = os.environ.get("SIGN_LIB") or os.path.dirname(os.path.abspath(__file__))
KEY_DIR = os.environ.get("SIGN_KEY_DIR", "/opt/ultar/schluessel/keys")
SIGNERS = os.environ.get("SIGN_SIGNERS", "/etc/ultar-sign/freigabe-signers")
MIN = os.environ.get("SIGN_MIN", "2")
WINDOW = int(os.environ.get("SIGN_WINDOW", "7200"))
STATE = os.environ.get("SIGN_STATE", "/var/lib/ultar-sign")
LOG = os.environ.get("SIGN_LOG", "/var/log/ultar-sign/audit.log")
KEYS = ("store", "system", "os", "update", "verity", "boot-kernel", "boot-rescue", "sb-db")
MAX_REQUEST = 1 << 20
MAX_MSG = 4096
NAME = re.compile(r"^[A-Za-z0-9._-]{1,64}$")


class Refused(Exception):
    pass


def audit(line):
    try:
        os.makedirs(os.path.dirname(LOG), exist_ok=True)
        with open(LOG, "a", encoding="utf-8") as f:
            f.write("%s %s\n" % (time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), line))
    except OSError:
        pass


def inner(args, data):
    env = {"PATH": "/usr/bin:/bin", "ULTAR_KEY_DIR": KEY_DIR, "LC_ALL": "C"}
    r = subprocess.run(["sh", os.path.join(LIB, "secret-signer.sh")] + args, input=data, capture_output=True,
                       env=env, timeout=60)
    if r.returncode != 0:
        raise Refused("signer: " + r.stderr.decode(errors="replace").strip()[-300:])
    return r.stdout


def check_approval(req):
    liste, sigs, folder = req.get("liste"), req.get("sigs"), req.get("dir")
    if not isinstance(liste, str) or not liste.startswith("ultar-freigabe 1\n"):
        raise Refused("keine Freigabeliste")
    if not isinstance(sigs, dict) or not sigs:
        raise Refused("keine Freigabe-Unterschrift")
    if not isinstance(folder, str) or not os.path.isabs(folder) or not os.path.isdir(folder):
        raise Refused("kein Ordner der Lieferung")
    digest = hashlib.sha256(liste.encode()).hexdigest()
    with tempfile.TemporaryDirectory() as t:
        path = os.path.join(t, "freigabe.txt")
        with open(path, "w", encoding="utf-8") as f:
            f.write(liste)
        for who, text in sigs.items():
            if not isinstance(who, str) or not NAME.match(who) or not isinstance(text, str):
                raise Refused("Name einer Unterschrift ungültig")
            with open("%s.%s.sig" % (path, who), "w", encoding="utf-8") as f:
                f.write(text)
        env = {"PATH": "/usr/bin:/bin", "LC_ALL": "C", "FREIGABE_SIGNERS": SIGNERS, "FREIGABE_MIN": MIN}
        r = subprocess.run(["bash", os.path.join(LIB, "freigabe.sh"), "pruefen", path, folder], capture_output=True,
                           env=env, timeout=600)
        if r.returncode != 0:
            raise Refused(r.stderr.decode(errors="replace").strip().splitlines()[-1:][0] if r.stderr else "Freigabe ungültig")
    # first use opens the window; after it the approval is spent for good
    os.makedirs(os.path.join(STATE, "used"), exist_ok=True)
    mark = os.path.join(STATE, "used", digest)
    now = int(time.time())
    try:
        fd = os.open(mark, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(fd, "w") as f:
            f.write("%d\n" % now)
        first = now
    except FileExistsError:
        with open(mark, encoding="utf-8") as f:
            first = int(f.read().split()[0])
    if now - first > WINDOW:
        raise Refused("Freigabe verbraucht (erste Nutzung vor %d s, Fenster %d s)" % (now - first, WINDOW))
    return digest


def handle(req):
    cmd, name = req.get("cmd"), req.get("name")
    if cmd not in ("public", "sign", "sign-digest") or name not in KEYS:
        raise Refused("public|sign|sign-digest <%s>" % "|".join(KEYS))
    if cmd == "public":
        return inner(["public", name], b"")
    try:
        msg = base64.b64decode(req.get("msg") or "", validate=True)
    except ValueError:
        raise Refused("Nachricht nicht base64")
    if not 0 < len(msg) <= MAX_MSG:
        raise Refused("Nachricht 1..%d Bytes" % MAX_MSG)
    approval = "ohne-freigabe" if MIN == "0" else check_approval(req)
    out = inner([cmd, name], msg)
    audit("SIGNIERT %s %s freigabe=%s nachricht=%s" % (cmd, name, approval[:16], hashlib.sha256(msg).hexdigest()))
    return out


def serve(rfile, wfile):
    line = rfile.readline(MAX_REQUEST + 1)
    try:
        if len(line) > MAX_REQUEST:
            raise Refused("Anfrage zu groß")
        req = json.loads(line)
        if not isinstance(req, dict):
            raise Refused("Anfrage ungültig")
        answer = {"ok": True, "out": base64.b64encode(handle(req)).decode()}
    except (Refused, ValueError) as e:
        audit("ABGELEHNT %s" % str(e).replace("\n", " ")[:300])
        answer = {"ok": False, "error": str(e)}
    except Exception as e:  # noqa: BLE001 - every failure is a refusal, never a signature
        audit("FEHLER %s" % type(e).__name__)
        answer = {"ok": False, "error": "interner Fehler (%s)" % type(e).__name__}
    wfile.write((json.dumps(answer) + "\n").encode())
    wfile.flush()


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--listen":
        path = sys.argv[2]
        if os.path.exists(path):
            os.unlink(path)
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.bind(path)
        os.chmod(path, 0o600)
        s.listen(4)
        while True:
            c, _ = s.accept()
            with c, c.makefile("rb") as r, c.makefile("wb") as w:
                serve(r, w)
    serve(sys.stdin.buffer, sys.stdout.buffer)


if __name__ == "__main__":
    main()
