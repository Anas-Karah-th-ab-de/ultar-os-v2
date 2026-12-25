#!/bin/sh
# Signer program of the GitHub delivery with the owner's signing service (tools/release/sign-dienst.py on the runner
# `ultar-signer`; docs/archiv/integration/delivery.md, "Signing service"). Same protocol as secret-signer.sh, but the keys are
# not here: every call goes over the service's Unix socket with the owner's approval, and the service signs only
# for exactly the approved release files, within the approval's time window.
#
#   dienst-signer.sh public <name>        hex of the DER SubjectPublicKeyInfo
#   dienst-signer.sh sign <name>          message (1..4096 bytes) on stdin → raw Ed25519 signature
#   dienst-signer.sh sign-digest <name>   SHA-256 digest on stdin → raw RSA PKCS#1 v1.5 signature
#
# ULTAR_SIGN_SOCKET (default /run/ultar-sign/sock), FREIGABE_LISTE (the approval list; its signatures are the files
# <list>.<name>.sig beside it), FREIGABE_DIR (the release files the list names).
set -eu
# the program comes from a variable: stdin is the message
PROG=$(cat <<'PY'
import base64, glob, json, os, socket, sys
args = sys.argv[1:]
if len(args) != 2 or args[0] not in ("public", "sign", "sign-digest"):
    sys.exit("dienst-signer: public|sign|sign-digest <name>")
cmd, name = args
req = {"cmd": cmd, "name": name}
if cmd != "public":
    liste, folder = os.environ.get("FREIGABE_LISTE"), os.environ.get("FREIGABE_DIR")
    req["msg"] = base64.b64encode(sys.stdin.buffer.read(4097)).decode()
    if liste and folder:  # without a list: only a service in the test phase (SIGN_MIN=0) signs
        req["liste"] = open(liste, encoding="utf-8").read()
        req["sigs"] = {}
        for p in sorted(glob.glob(glob.escape(liste) + ".*.sig")):
            who = p[len(liste) + 1:-4]
            req["sigs"][who] = open(p, encoding="utf-8").read()
        req["dir"] = os.path.abspath(folder)
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(900)
try:
    s.connect(os.environ.get("ULTAR_SIGN_SOCKET", "/run/ultar-sign/sock"))
except OSError as e:
    sys.exit("dienst-signer: Signierdienst nicht erreichbar (%s)" % e)
s.sendall((json.dumps(req) + "\n").encode())
line = s.makefile("rb").readline()
try:
    ans = json.loads(line)
except ValueError:
    sys.exit("dienst-signer: keine Antwort des Signierdienstes")
if not ans.get("ok"):
    sys.exit("dienst-signer: abgelehnt: %s" % ans.get("error"))
sys.stdout.buffer.write(base64.b64decode(ans["out"]))
PY
)
exec python3 -I -c "$PROG" "$@"
