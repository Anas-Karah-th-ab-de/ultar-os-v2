#!/usr/bin/env python3
"""Independent reference for the WPA3-Personal 4-way handshake tests of ultar-netproto.

Writes `handshake_sae.txt`: a recorded 4-way and group-key handshake with the key management
SAE (00-0F-AC:8): key descriptor version 0, PTK by KDF-SHA256, MIC AES-128-CMAC, key data in
AES key wrap, with GTK and IGTK. Computed with Python's hashlib/hmac and the `cryptography`
package (CMAC, RFC 3394) - independent of the Rust code under test.
Run: python3 -I gen_handshake_sae.py > handshake_sae.txt
"""
import hashlib, hmac, struct
from cryptography.hazmat.primitives.keywrap import aes_key_wrap
from cryptography.hazmat.primitives.cmac import CMAC
from cryptography.hazmat.primitives.ciphers import algorithms

AA = bytes.fromhex("020000000001")
SPA = bytes.fromhex("020000000002")
ANONCE = bytes(range(0x10, 0x30))
SNONCE = bytes(range(0x80, 0xa0))
PMK = hashlib.sha256(b"pmk of an sae exchange").digest()
GTK = bytes.fromhex("00112233445566778899aabbccddeeff")
GTK2 = bytes.fromhex("ffeeddccbbaa99887766554433221100")
IGTK = bytes.fromhex("0f1e2d3c4b5a69788796a5b4c3d2e1f0")
IGTK2 = bytes.fromhex("a0a1a2a3a4a5a6a7a8a9aaabacadaeaf")
RSN_AP = bytes.fromhex("30180100000fac040100000fac040200000fac02000fac088c00")
RSN_STA = bytes.fromhex("301a0100000fac040100000fac040100000fac08c0000000000fac06")


def kdf(key, label, context, nbytes):
    out = b""
    i = 1
    while len(out) < nbytes:
        out += hmac.new(key, struct.pack("<H", i) + label + context + struct.pack("<H", nbytes * 8), hashlib.sha256).digest()
        i += 1
    return out[:nbytes]


def frame(info, keylen, replay, nonce, rsc, keydata, version=2):
    body = struct.pack(">BHH", 2, info, keylen) + struct.pack(">Q", replay) + nonce
    body += bytes(16) + rsc + bytes(8) + bytes(16) + struct.pack(">H", len(keydata)) + keydata
    return struct.pack(">BBH", version, 3, len(body)) + body


def with_mic(kck, f):
    c = CMAC(algorithms.AES(kck))
    c.update(f)
    return f[:81] + c.finalize() + f[97:]


def pad(data):
    if len(data) < 16 or len(data) % 8:
        data += b"\xdd"
        while len(data) < 16 or len(data) % 8:
            data += b"\x00"
    return data


def gtk_kde(index, key):
    return bytes([0xdd, 6 + len(key), 0x00, 0x0f, 0xac, 0x01, index, 0x00]) + key


def igtk_kde(index, ipn, key):
    return bytes([0xdd, 12 + len(key), 0x00, 0x0f, 0xac, 0x09, index, 0x00]) + ipn + key


ptk = kdf(PMK, b"Pairwise key expansion", min(AA, SPA) + max(AA, SPA) + min(ANONCE, SNONCE) + max(ANONCE, SNONCE), 48)
kck, kek, tk = ptk[:16], ptk[16:32], ptk[32:48]
rsc = bytes.fromhex("0500000000000000")
ipn = bytes.fromhex("070000000000")
m1 = frame(0x0088, 16, 1, ANONCE, bytes(8), b"")
m2 = with_mic(kck, frame(0x0108, 0, 1, SNONCE, bytes(8), RSN_STA))
m3 = with_mic(kck, frame(0x13c8, 16, 2, ANONCE, rsc, aes_key_wrap(kek, pad(RSN_AP + gtk_kde(1, GTK) + igtk_kde(4, ipn, IGTK)))))
m4 = with_mic(kck, frame(0x0308, 0, 2, bytes(32), bytes(8), b""))
g1 = with_mic(kck, frame(0x1380, 0, 3, bytes(32), bytes.fromhex("0900000000000000"),
                         aes_key_wrap(kek, pad(gtk_kde(2, GTK2) + igtk_kde(5, ipn, IGTK2)))))
g2 = with_mic(kck, frame(0x0300, 0, 3, bytes(32), bytes(8), b""))
for name, value in [("aa", AA), ("spa", SPA), ("snonce", SNONCE), ("pmk", PMK), ("tk", tk),
                    ("gtk", GTK), ("gtk2", GTK2), ("igtk", IGTK), ("igtk2", IGTK2),
                    ("rsn_ap", RSN_AP), ("rsn_sta", RSN_STA),
                    ("m1", m1), ("m2", m2), ("m3", m3), ("m4", m4), ("g1", g1), ("g2", g2)]:
    print(f"{name} {value.hex()}")
