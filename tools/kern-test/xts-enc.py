#!/usr/bin/env python3
"""aes-xts-plain64 with 512-byte sectors, sector 0 first (dm-crypt's layout behind a LUKS2 data offset):
encrypts stdin with the 64-byte master key in the file argv[1], writes stdout (seal-e2e.py, test data only)."""
import sys
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes

key = open(sys.argv[1], "rb").read()
data = sys.stdin.buffer.read()
assert len(key) == 64 and len(data) % 512 == 0
out = bytearray()
for n in range(len(data) // 512):
    enc = Cipher(algorithms.AES(key), modes.XTS(n.to_bytes(16, "little"))).encryptor()
    out += enc.update(data[n * 512:(n + 1) * 512]) + enc.finalize()
sys.stdout.buffer.write(bytes(out))
