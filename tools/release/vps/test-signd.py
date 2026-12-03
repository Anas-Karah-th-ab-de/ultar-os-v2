#!/usr/bin/env python3
"""TEST ONLY – a stand-in for ultar-signd's client commands (server/ultar-signd/SIGNING.md §3), for
test-portal-publish.sh and tools/release/component-e2e.sh. Never installed on the release server.

It signs with real Ed25519 keys kept in $ULTAR_TEST_SIGN_KEYS/<role>.key (hex seed, made on first use)
and writes exactly the formats of the real service: the .uap (outer tar: ultar-manifest.toml,
ultar-payload.tar.gz, ultar-sig.ed25519 = "<key id>\\n<base64>" over "ultar-pkg-v1\\n<sha256 manifest>\\n
<sha256 payload>\\n") and <catalogue>.sig ("<key id>\\n<base64>\\n" over "ultar-catalog-v1\\n<sha256 body>\\n").
The key id is the first 16 hex digits of the SHA-256 of the public key. The socket argument is ignored.

  test-signd.py sign-uap <socket> <system|store> <manifest> <payload.tar.gz> <out.uap>
  test-signd.py sign-catalog <socket> <catalogue>
  test-signd.py pubkey <socket> <system|store>
  test-signd.py verify-catalog <catalogue> <hex public key>     (exit 0 when the .sig verifies)
  test-signd.py verify-uap <uap> <hex public key>               (exit 0 when the signature verifies)
"""
import base64
import hashlib
import io
import os
import sys
import tarfile

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey

RAW = (serialization.Encoding.Raw, serialization.PublicFormat.Raw)


def key(role):
    if role not in ("system", "store"):
        sys.exit("test-signd: role")
    d = os.environ["ULTAR_TEST_SIGN_KEYS"]
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, role + ".key")
    if not os.path.exists(path):
        with open(path, "w") as f:
            f.write(os.urandom(32).hex())
    return Ed25519PrivateKey.from_private_bytes(bytes.fromhex(open(path).read().strip()))


def kid(public):
    return hashlib.sha256(public.public_bytes(*RAW)).hexdigest()[:16]


def sha(data):
    return hashlib.sha256(data).hexdigest()


def member(tar, name, data):
    info = tarfile.TarInfo(name)
    info.size, info.mode = len(data), 0o644
    tar.addfile(info, io.BytesIO(data))


def sign_uap(role, manifest, payload, out):
    m, p = open(manifest, "rb").read(), open(payload, "rb").read()
    k = key(role)
    sig = k.sign(("ultar-pkg-v1\n%s\n%s\n" % (sha(m), sha(p))).encode())
    blob = "%s\n%s" % (kid(k.public_key()), base64.b64encode(sig).decode())
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w", format=tarfile.GNU_FORMAT) as tar:
        member(tar, "ultar-manifest.toml", m)
        member(tar, "ultar-payload.tar.gz", p)
        member(tar, "ultar-sig.ed25519", blob.encode())
    with open(out, "wb") as f:
        f.write(buf.getvalue())


def sign_catalog(path):
    k = key("store")
    sig = k.sign(("ultar-catalog-v1\n%s\n" % sha(open(path, "rb").read())).encode())
    with open(path + ".sig", "w") as f:
        f.write("%s\n%s\n" % (kid(k.public_key()), base64.b64encode(sig).decode()))
    print(path + ".sig")


def public(hex_key):
    return Ed25519PublicKey.from_public_bytes(bytes.fromhex(hex_key.strip()))


def main(a):
    if len(a) == 6 and a[0] == "sign-uap":
        sign_uap(a[2], a[3], a[4], a[5])
        print(kid(key(a[2]).public_key()))
    elif len(a) == 3 and a[0] == "sign-catalog":
        sign_catalog(a[2])
    elif len(a) == 3 and a[0] == "pubkey":
        print(key(a[2]).public_key().public_bytes(*RAW).hex())
    elif len(a) == 3 and a[0] == "verify-catalog":
        blob = open(a[1] + ".sig").read().splitlines()
        msg = ("ultar-catalog-v1\n%s\n" % sha(open(a[1], "rb").read())).encode()
        public(a[2]).verify(base64.b64decode(blob[1]), msg)
    elif len(a) == 3 and a[0] == "verify-uap":
        with tarfile.open(a[1]) as tar:
            m = tar.extractfile("ultar-manifest.toml").read()
            p = tar.extractfile("ultar-payload.tar.gz").read()
            blob = tar.extractfile("ultar-sig.ed25519").read().decode().splitlines()
        public(a[2]).verify(base64.b64decode(blob[1]), ("ultar-pkg-v1\n%s\n%s\n" % (sha(m), sha(p))).encode())
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
