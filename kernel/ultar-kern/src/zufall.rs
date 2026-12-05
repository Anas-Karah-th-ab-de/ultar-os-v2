//! The kernel's random service: a ChaCha20 DRBG behind a SHA-256 entropy pool.
//!
//! Before this file the kernel drew its random numbers from a xorshift state mixed with the time
//! stamp counter, RDRAND on top where the processor has it. That is no cryptographic generator:
//! without RDRAND the state is small and guessable, the load/store of the state was no atomic
//! update on several cores, and nothing said whether enough entropy was in it (audit of
//! 2026-12-05, docs/SECURITY-THREAT-MODEL.md).
//!
//! Now:
//!
//! * **Sources** feed a 256-bit pool through SHA-256 ([`mischen`]): RDSEED and RDRAND where the
//!   processor has them, timing jitter of the processor ([`jitter`]), virtio-rng
//!   (`drivers/virtio_rng.rs`) and whatever a driver hands in later. Every source brings a
//!   conservative credit in bits; the generator counts as **seeded** at 256 credited bits.
//! * **Generator**: ChaCha20 (RFC 8439 block function) keyed from the pool, with fast key erasure
//!   (every request ends by replacing the key with fresh output, so a later read of the state does
//!   not give earlier output back) and a reseed from the pool after [`RESEED_BYTES`] of output or
//!   when new entropy of a full credit arrived.
//! * **One lock** (`spin::Mutex`, interrupts off while held) around the whole state: a request on
//!   one core cannot overwrite the update of another, and an interrupt handler that asks for
//!   random numbers cannot dead-lock on its own core.
//!
//! What the callers get: [`u64`] / [`bytes`] block for the seeding on the first call (RDSEED,
//! RDRAND and jitter are always there, so this takes microseconds, never a wait on a device) and
//! never fall back to a weak generator. [`seeded`] and [`quellen`] say for `sicherheit` where the
//! entropy came from.

use core::sync::atomic::{AtomicU32, Ordering};

/// After this many bytes of output the key is derived from the pool again.
const RESEED_BYTES: u64 = 1 << 20;
/// Credit at which the generator counts as seeded and reseeds from the pool.
const SEED_BITS: u32 = 256;

/// Bit flags of the sources that contributed so far (for `sicherheit`).
static QUELLEN: AtomicU32 = AtomicU32::new(0);
const Q_RDSEED: u32 = 1;
const Q_RDRAND: u32 = 2;
const Q_JITTER: u32 = 4;
const Q_VIRTIO: u32 = 8;
const Q_ANDERE: u32 = 16;

struct Zustand {
    /// The ChaCha20 key; all zero until the first seeding.
    key: [u8; 32],
    /// Block counter and nonce of the current key (reset with every key change).
    counter: u64,
    /// Bytes given out since the last reseed from the pool.
    seit_reseed: u64,
    /// The entropy pool: SHA-256 chain over everything that was mixed in.
    pool: [u8; 32],
    /// Entropy credited to the pool since the last reseed (bits, saturating).
    kredit: u32,
    /// Whether the key ever came from a pool with a full credit.
    gesaet: bool,
    /// How often the key was derived from the pool.
    reseeds: u64,
}

static ZUSTAND: spin::Mutex<Zustand> = spin::Mutex::new(Zustand { key: [0; 32], counter: 0, seit_reseed: 0, pool: [0; 32], kredit: 0, gesaet: false, reseeds: 0 });

/// The state's lock with interrupts off on this core while it is held (an interrupt handler that
/// asks for random numbers would otherwise spin on a lock its own core holds).
/// Fields are dropped in declaration order: the lock is released first, then IF is restored.
struct Sperre {
    guard: spin::MutexGuard<'static, Zustand>,
    _irq: IrqZurueck,
}

/// Restores the interrupt flag of this core when dropped (after the lock of [`Sperre`]).
struct IrqZurueck {
    war_an: bool,
}

impl Sperre {
    fn nehmen() -> Self {
        let flags: u64;
        // SAFETY: reads RFLAGS through the stack and clears IF; no memory of the program is touched.
        unsafe { core::arch::asm!("pushfq", "pop {}", "cli", out(reg) flags) };
        let irq = IrqZurueck { war_an: flags & (1 << 9) != 0 };
        Self { guard: ZUSTAND.lock(), _irq: irq }
    }
}

impl core::ops::Deref for Sperre {
    type Target = Zustand;
    fn deref(&self) -> &Zustand {
        &self.guard
    }
}

impl core::ops::DerefMut for Sperre {
    fn deref_mut(&mut self) -> &mut Zustand {
        &mut self.guard
    }
}

impl Drop for IrqZurueck {
    fn drop(&mut self) {
        if self.war_an {
            // SAFETY: restores IF to what it was when the lock was taken.
            unsafe { core::arch::asm!("sti") };
        }
    }
}

// ------------------------------------------------------------------ SHA-256 (FIPS 180-4)

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// One SHA-256 compression step: mixes a 64-byte block into the state `h`.
fn sha256_block(block: &[u8; 64], h: &mut [u32; 8]) {
    let mut w = [0u32; 64];
    for (i, c) in block.chunks_exact(4).enumerate() {
        w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        hh = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
        *x = x.wrapping_add(y);
    }
}

/// SHA-256 of a message built from `parts` (concatenated), without an allocation.
pub fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut block = [0u8; 64];
    let mut fill = 0usize;
    let mut total = 0u64;
    for part in parts {
        for &byte in *part {
            block[fill] = byte;
            fill += 1;
            total += 1;
            if fill == 64 {
                sha256_block(&block, &mut h);
                fill = 0;
            }
        }
    }
    block[fill] = 0x80;
    fill += 1;
    if fill > 56 {
        block[fill..].fill(0);
        sha256_block(&block, &mut h);
        fill = 0;
    }
    block[fill..56].fill(0);
    block[56..].copy_from_slice(&(total * 8).to_be_bytes());
    sha256_block(&block, &mut h);
    let mut out = [0u8; 32];
    for (c, v) in out.chunks_exact_mut(4).zip(h) {
        c.copy_from_slice(&v.to_be_bytes());
    }
    out
}

// ------------------------------------------------------------------ ChaCha20 (RFC 8439)

fn chacha_block(key: &[u8; 32], counter: u64, out: &mut [u8; 64]) {
    let mut s = [0u32; 16];
    s[0] = 0x61707865;
    s[1] = 0x3320646e;
    s[2] = 0x79622d32;
    s[3] = 0x6b206574;
    for (i, c) in key.chunks_exact(4).enumerate() {
        s[4 + i] = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
    }
    // 64-bit block counter, 64-bit nonce (the nonce stays 0: every key is used once per counter)
    s[12] = counter as u32;
    s[13] = (counter >> 32) as u32;
    let init = s;
    let qr = |s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize| {
        s[a] = s[a].wrapping_add(s[b]);
        s[d] = (s[d] ^ s[a]).rotate_left(16);
        s[c] = s[c].wrapping_add(s[d]);
        s[b] = (s[b] ^ s[c]).rotate_left(12);
        s[a] = s[a].wrapping_add(s[b]);
        s[d] = (s[d] ^ s[a]).rotate_left(8);
        s[c] = s[c].wrapping_add(s[d]);
        s[b] = (s[b] ^ s[c]).rotate_left(7);
    };
    for _ in 0..10 {
        qr(&mut s, 0, 4, 8, 12);
        qr(&mut s, 1, 5, 9, 13);
        qr(&mut s, 2, 6, 10, 14);
        qr(&mut s, 3, 7, 11, 15);
        qr(&mut s, 0, 5, 10, 15);
        qr(&mut s, 1, 6, 11, 12);
        qr(&mut s, 2, 7, 8, 13);
        qr(&mut s, 3, 4, 9, 14);
    }
    for (i, v) in s.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.wrapping_add(init[i]).to_le_bytes());
    }
}

// ------------------------------------------------------------------ sources

/// Whether the processor reports RDRAND (`rdrand`: CPUID.1.ECX[30]) or RDSEED (CPUID.7.EBX[18]).
fn cpu_has(rdrand: bool) -> bool {
    // CPUID is available on every x86_64 processor (safe intrinsic)
    if rdrand {
        core::arch::x86_64::__cpuid(1).ecx & (1 << 30) != 0
    } else {
        core::arch::x86_64::__cpuid_count(7, 0).ebx & (1 << 18) != 0
    }
}

/// Fills `out` from RDSEED (true entropy) and reports how many bytes it got.
fn rdseed(out: &mut [u64]) -> usize {
    if !cpu_has(false) {
        return 0;
    }
    let mut n = 0;
    for slot in out.iter_mut() {
        let mut v = 0u64;
        // RDSEED may say "no entropy yet" a few times in a row
        for _ in 0..64 {
            // SAFETY: the processor reports RDSEED in CPUID.7.EBX[18].
            if unsafe { core::arch::x86_64::_rdseed64_step(&mut v) } == 1 {
                *slot = v;
                n += 1;
                break;
            }
            crate::arch::pause();
        }
    }
    n
}

/// Fills `out` from RDRAND and reports how many bytes it got.
fn rdrand(out: &mut [u64]) -> usize {
    if !cpu_has(true) {
        return 0;
    }
    let mut n = 0;
    for slot in out.iter_mut() {
        let mut v = 0u64;
        for _ in 0..16 {
            // SAFETY: the processor reports RDRAND in CPUID.1.ECX[30].
            if unsafe { core::arch::x86_64::_rdrand64_step(&mut v) } == 1 {
                *slot = v;
                n += 1;
                break;
            }
        }
    }
    n
}

/// Timing jitter of the processor: the low bits of the time between two short, data-dependent
/// pieces of work vary with cache, pipeline and interrupt state. `samples` deltas go into the
/// pool; credited conservatively at 1 bit per 8 samples (the Linux jitter entropy source credits
/// about 1 bit per sample after its health tests, which this kernel does not run).
fn jitter(samples: u32) -> ([u8; 32], u32) {
    let mut h = [0u8; 32];
    let mut last = crate::arch::rdtsc();
    let mut acc = [0u64; 8];
    let mut i = 0usize;
    let mut done = 0u32;
    while done < samples {
        // a little memory work whose timing depends on the previous deltas
        let k = (acc[i & 7] as usize) & 7;
        acc[k] = acc[k].wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(last);
        let now = crate::arch::rdtsc();
        acc[i & 7] ^= now.wrapping_sub(last).rotate_left((i & 63) as u32);
        last = now;
        i += 1;
        done += 1;
        if i % 8 == 0 {
            let mut raw = [0u8; 64];
            for (c, v) in raw.chunks_exact_mut(8).zip(acc) {
                c.copy_from_slice(&v.to_le_bytes());
            }
            h = sha256(&[&h, &raw]);
        }
    }
    (h, samples / 8)
}

// ------------------------------------------------------------------ the pool and the generator

/// Hashes `data` into the pool with `credit` bits of entropy and reseeds the key when the credit
/// is full. `quelle` = source flag for `sicherheit`.
fn pool_mischen(z: &mut Zustand, data: &[u8], credit: u32, quelle: u32) {
    z.pool = sha256(&[&z.pool, data, &credit.to_le_bytes()]);
    z.kredit = z.kredit.saturating_add(credit);
    QUELLEN.fetch_or(quelle, Ordering::Relaxed);
    if z.kredit >= SEED_BITS {
        reseed(z);
    }
}

/// Key from the pool; the pool moves on so that the key cannot be recomputed from it.
fn reseed(z: &mut Zustand) {
    z.reseeds += 1;
    let key = sha256(&[b"ultar-zufall-schluessel", &z.pool, &z.key, &z.reseeds.to_le_bytes()]);
    z.pool = sha256(&[b"ultar-zufall-vorrat", &z.pool, &z.reseeds.to_le_bytes()]);
    z.key = key;
    z.counter = 0;
    z.seit_reseed = 0;
    z.kredit = 0;
    z.gesaet = true;
}

/// Seeds from the processor's own sources until the credit is full. Called under the lock on the
/// first request and from [`init`].
fn saeen(z: &mut Zustand) {
    let mut buf = [0u64; 8];
    let n = rdseed(&mut buf);
    if n > 0 {
        let bytes: [u8; 64] = core::array::from_fn(|i| buf[i / 8].to_le_bytes()[i % 8]);
        // RDSEED is conditioned true entropy: full credit
        pool_mischen(z, &bytes[..n * 8], (n * 64) as u32, Q_RDSEED);
    }
    let n = rdrand(&mut buf);
    if n > 0 {
        let bytes: [u8; 64] = core::array::from_fn(|i| buf[i / 8].to_le_bytes()[i % 8]);
        // RDRAND is DRBG output of the processor: credited at half
        pool_mischen(z, &bytes[..n * 8], (n * 32) as u32, Q_RDRAND);
    }
    // jitter until the credit is full (a processor without RDSEED/RDRAND, or a hypervisor that
    // hides them, still gets a seeded generator: 2048 samples = 256 bits at the conservative rate)
    let mut rounds = 0;
    while !z.gesaet && rounds < 8 {
        let (h, credit) = jitter(2048);
        pool_mischen(z, &h, credit, Q_JITTER);
        rounds += 1;
    }
    // always some jitter on top, so two machines with the same hardware state differ
    let (h, credit) = jitter(256);
    pool_mischen(z, &h, credit, Q_JITTER);
}

fn fuellen(z: &mut Zustand, out: &mut [u8]) {
    if !z.gesaet {
        saeen(z);
    }
    if z.seit_reseed >= RESEED_BYTES {
        // fresh processor entropy on the way, then a new key from the pool
        let mut buf = [0u64; 4];
        let n = rdseed(&mut buf).max(rdrand(&mut buf));
        if n > 0 {
            let bytes: [u8; 32] = core::array::from_fn(|i| buf[i / 8].to_le_bytes()[i % 8]);
            pool_mischen(z, &bytes[..n * 8], 0, 0);
        }
        reseed(z);
    }
    let mut block = [0u8; 64];
    for chunk in out.chunks_mut(64) {
        chacha_block(&z.key, z.counter, &mut block);
        z.counter += 1;
        chunk.copy_from_slice(&block[..chunk.len()]);
    }
    z.seit_reseed += out.len() as u64;
    // fast key erasure: the next block becomes the key, the old one is gone
    chacha_block(&z.key, z.counter, &mut block);
    z.key.copy_from_slice(&block[..32]);
    z.counter = 0;
    block.fill(0);
}

// ------------------------------------------------------------------ interface

/// Seeds the generator early in the start (processor sources, jitter) so that the first consumer
/// does not pay for it, and reports the sources.
pub fn init() {
    let mut z = Sperre::nehmen();
    if !z.gesaet {
        saeen(&mut z);
    }
    let q = QUELLEN.load(Ordering::Relaxed);
    drop(z);
    crate::kprintln!("[zufall] chacha20-drbg gesaet, quellen: {}", quellen_text(q));
}

/// Random bytes from the DRBG (seeds first when needed; never a weak fallback).
pub fn bytes(out: &mut [u8]) {
    let mut z = Sperre::nehmen();
    fuellen(&mut z, out);
}

/// A random 64-bit value from the DRBG.
pub fn u64() -> u64 {
    let mut b = [0u8; 8];
    bytes(&mut b);
    u64::from_le_bytes(b)
}

/// Entropy from outside (virtio-rng, a hardware source, a driver): hashed into the pool with
/// `credit` bits (how many of the bits the source vouches for). `virtio` marks the virtio-rng
/// device for `sicherheit`.
pub fn mischen(data: &[u8], credit: u32, virtio: bool) {
    let mut z = Sperre::nehmen();
    pool_mischen(&mut z, data, credit, if virtio { Q_VIRTIO } else { Q_ANDERE });
}

/// Whether the key came from a pool with a full credit (true after the first request at the latest).
pub fn seeded() -> bool {
    Sperre::nehmen().gesaet
}

fn quellen_text(q: u32) -> &'static str {
    // the common combinations as one static text (no allocation in `sicherheit` paths)
    match (q & Q_RDSEED != 0, q & Q_RDRAND != 0, q & Q_VIRTIO != 0) {
        (true, true, true) => "rdseed+rdrand+jitter+virtio-rng",
        (true, true, false) => "rdseed+rdrand+jitter",
        (true, false, true) => "rdseed+jitter+virtio-rng",
        (true, false, false) => "rdseed+jitter",
        (false, true, true) => "rdrand+jitter+virtio-rng",
        (false, true, false) => "rdrand+jitter",
        (false, false, true) => "jitter+virtio-rng",
        (false, false, false) => "jitter",
    }
}

/// The sources that fed the pool so far, for `sicherheit`.
pub fn quellen() -> &'static str {
    quellen_text(QUELLEN.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_the_known_vectors() {
        let hex = |h: [u8; 32]| h.iter().map(|b| alloc::format!("{b:02x}")).collect::<alloc::string::String>();
        assert_eq!(hex(sha256(&[b""])), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(sha256(&[b"abc"])), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(sha256(&[b"ab", b"c"])), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn chacha20_block_matches_rfc_8439() {
        // RFC 8439 §2.3.2 uses a 32-bit counter 1 and nonce 00:00:00:09:00:00:00:4a:00:00:00:00;
        // this kernel's layout (64-bit counter, nonce 0) is checked against the all-zero vector
        // of the reference instead: key 0, counter 0 → first bytes 76 b8 e0 ad a0 f1 3d 90.
        let mut out = [0u8; 64];
        chacha_block(&[0; 32], 0, &mut out);
        assert_eq!(&out[..8], &[0x76, 0xb8, 0xe0, 0xad, 0xa0, 0xf1, 0x3d, 0x90]);
    }
}
