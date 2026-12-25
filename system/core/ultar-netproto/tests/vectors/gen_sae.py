#!/usr/bin/env python3
"""Independent reference for the SAE test vector (tests/vectors/sae.txt): plain Python integers
for the P-256 arithmetic, hashlib/hmac for the rest. IEEE 802.11-2016 12.4, group 19, hunting and
pecking. Run: python3 gen_sae.py > sae.txt"""
import hashlib, hmac

P = 0xffffffff00000001000000000000000000000000ffffffffffffffffffffffff
A = P - 3
B = 0x5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b
N = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551


def add(p, q):
    if p is None: return q
    if q is None: return p
    (x1, y1), (x2, y2) = p, q
    if x1 == x2 and (y1 + y2) % P == 0: return None
    if p == q: l = (3 * x1 * x1 + A) * pow(2 * y1, -1, P) % P
    else: l = (y2 - y1) * pow(x2 - x1, -1, P) % P
    x3 = (l * l - x1 - x2) % P
    return (x3, (l * (x1 - x3) - y1) % P)


def mul(k, p):
    r = None
    while k:
        if k & 1: r = add(r, p)
        p = add(p, p); k >>= 1
    return r


def b32(i): return i.to_bytes(32, 'big')
def h(key, *parts): return hmac.new(key, b''.join(parts), hashlib.sha256).digest()


def kdf(key, label, context, bits):
    out = b''; i = 1
    while len(out) * 8 < bits:
        out += h(key, i.to_bytes(2, 'little'), label, context, bits.to_bytes(2, 'little')); i += 1
    return out[:bits // 8]


def pwe(password, a, b):
    key = max(a, b) + min(a, b)
    for counter in range(1, 256):
        seed = h(key, password, bytes([counter]))
        x = int.from_bytes(kdf(seed, b'SAE Hunting and Pecking', b32(P), 256), 'big')
        if x >= P: continue
        y2 = (x * x * x + A * x + B) % P
        y = pow(y2, (P + 1) // 4, P)
        if y * y % P != y2: continue
        if (y & 1) != (seed[31] & 1): y = P - y
        return (x, y), counter


def side(password, own, peer, rand, mask):
    e, counter = pwe(password, own, peer)
    scalar = (rand + mask) % N
    el = mul(mask, e); el = (el[0], P - el[1])
    return e, counter, scalar, el


def el_bytes(e): return b32(e[0]) + b32(e[1])


sta = bytes.fromhex('020000000051'); ap = bytes.fromhex('0200000000a1'); pw = b'nur-zum-pruefen'
rs, ms = int.from_bytes(hashlib.sha256(b'sta rand').digest(), 'big') % N, int.from_bytes(hashlib.sha256(b'sta mask').digest(), 'big') % N
ra, ma = int.from_bytes(hashlib.sha256(b'ap rand').digest(), 'big') % N, int.from_bytes(hashlib.sha256(b'ap mask').digest(), 'big') % N
e, counter, ss, es = side(pw, sta, ap, rs, ms)
_, _, sa, ea = side(pw, ap, sta, ra, ma)
k = mul(rs, add(mul(sa, e), ea))
assert k == mul(ra, add(mul(ss, e), es))
keyseed = h(bytes(32), b32(k[0]))
total = b32((ss + sa) % N)
keys = kdf(keyseed, b'SAE KCK and PMK', total, 512)
kck, pmk = keys[:32], keys[32:]
one = (1).to_bytes(2, 'little')
print('password', pw.hex()); print('sta', sta.hex()); print('ap', ap.hex())
print('random_sta', (hashlib.sha256(b'sta rand').digest() + hashlib.sha256(b'sta mask').digest()).hex())
print('random_ap', (hashlib.sha256(b'ap rand').digest() + hashlib.sha256(b'ap mask').digest()).hex())
print('pwe', el_bytes(e).hex()); print('pwe_counter', '%02x' % counter)
print('commit_sta', ((19).to_bytes(2, 'little') + b32(ss) + el_bytes(es)).hex())
print('commit_ap', ((19).to_bytes(2, 'little') + b32(sa) + el_bytes(ea)).hex())
print('confirm_sta', (one + h(kck, one, b32(ss), el_bytes(es), b32(sa), el_bytes(ea))).hex())
print('confirm_ap', (one + h(kck, one, b32(sa), el_bytes(ea), b32(ss), el_bytes(es))).hex())
print('pmk', pmk.hex()); print('pmkid', total[:16].hex())
