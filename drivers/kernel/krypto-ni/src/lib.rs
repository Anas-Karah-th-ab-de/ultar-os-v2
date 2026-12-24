//! # ultar-krypto-ni – AES-256-XTS and SHA-256 with the processor's own instructions
//!
//! For the encrypted data partition of the Ultar kernel (`crypt.rs`): in software one core reached 24 MB/s
//! writing and 31 MB/s reading on the Beelink G1 (24.12.2026, cipher and checksum per sector), far below its
//! disk. The instructions (AES-NI, SHA extensions) are constant in time as well.
//!
//! * Only legacy SSE instructions on XMM registers: the kernel is built without vector registers, its entries
//!   save them for programs and for an interrupted kernel (`trap.rs`), so they are free inside a system call.
//! * [`Xts::neu`] and [`sha256`] answer `None` where the processor lacks the instructions or a known answer does
//!   not come out; the caller stays with the software then.
//! * Same results as RustCrypto's `aes`/`xts-mode` and `sha2` (tests with random keys, sectors and lengths).
//!
//! `no_std`, no allocation, no hardware access beyond the instructions.
#![cfg_attr(not(test), no_std)]
#![warn(missing_docs)]

use core::sync::atomic::{compiler_fence, AtomicU8, Ordering};

core::arch::global_asm!(include_str!("xts.s"));
core::arch::global_asm!(include_str!("sha256.s"));

/// Bytes per sector: each has its own tweak.
pub const SEKTOR: usize = 512;
/// Round keys of AES-256.
type Runden = [[u8; 16]; 15];

extern "sysv64" {
    fn ultar_ni_aes256_keys(key: *const u8, verschluesseln: *mut Runden, entschluesseln: *mut Runden);
    fn ultar_ni_xts_sectors(daten_schluessel: *const Runden, daten: *mut u8, sektoren: usize, tweak_schluessel: *const Runden, nummer: u64, richtung: u32);
    fn ultar_ni_sha256_blocks(zustand: *mut [u32; 8], daten: *const u8, bloecke: usize, tafel: *const Tafel);
}

/// The 64 constants of SHA-256 and the byte order mask behind them, aligned for the instructions.
#[repr(C, align(16))]
struct Tafel([u32; 64], [u8; 16]);

#[rustfmt::skip]
static TAFEL: Tafel = Tafel([
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
], [3, 2, 1, 0, 7, 6, 5, 4, 11, 10, 9, 8, 15, 14, 13, 12]);

/// The state of SHA-256 before the first block.
const ANFANG: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];

/// (AES-NI with SSE4.1 and SSSE3, SHA extensions with the same) as CPUID reports them.
fn faehigkeiten() -> (bool, bool) {
    use core::arch::x86_64::{__cpuid, __cpuid_count};
    let ecx = __cpuid(1).ecx;
    let sse = ecx & (1 << 9 | 1 << 19) == (1 << 9 | 1 << 19);
    let sha = __cpuid(0).eax >= 7 && __cpuid_count(7, 0).ebx & (1 << 29) != 0;
    (sse && ecx & (1 << 25) != 0, sse && sha)
}

/// AES-256 in XTS mode (`aes-xts-plain64`, 512-byte sectors); the round keys are wiped when it goes.
pub struct Xts {
    hin: Runden,
    her: Runden,
    tweak: Runden,
}

impl Xts {
    /// For the master key `key` (data key, then tweak key); `None`: not on this processor.
    pub fn neu(key: &[u8; 64]) -> Option<Xts> {
        if !faehigkeiten().0 {
            return None;
        }
        Xts::gerechnet(&probe::SCHLUESSEL).stimmt().then(|| Xts::gerechnet(key))
    }

    /// The round keys of `key`. Only where the processor has AES-NI.
    fn gerechnet(key: &[u8; 64]) -> Xts {
        let mut x = Xts { hin: [[0; 16]; 15], her: [[0; 16]; 15], tweak: [[0; 16]; 15] };
        let mut nie = [[0; 16]; 15];
        // SAFETY: `key` holds two keys of 32 bytes, the targets are 15 round keys each; the caller saw AES-NI.
        unsafe {
            ultar_ni_aes256_keys(key.as_ptr(), &mut x.hin, &mut x.her);
            ultar_ni_aes256_keys(key.as_ptr().add(32), &mut x.tweak, &mut nie);
        }
        wischen(&mut nie);
        x
    }

    fn sektoren(&self, nummer: u64, daten: &mut [u8], richtung: u32) {
        assert!(daten.len().is_multiple_of(SEKTOR), "whole sectors");
        let schluessel = if richtung == 0 { &self.hin } else { &self.her };
        // SAFETY: `daten` is that many whole sectors, the keys are 15 round keys each; an `Xts` exists only where
        // the processor has the instructions.
        unsafe { ultar_ni_xts_sectors(schluessel, daten.as_mut_ptr(), daten.len() / SEKTOR, &self.tweak, nummer, richtung) }
    }

    /// Encrypts the whole sectors of `daten` in place; the first one has the number `nummer`.
    pub fn verschluesseln(&self, nummer: u64, daten: &mut [u8]) {
        self.sektoren(nummer, daten, 0);
    }

    /// Decrypts the whole sectors of `daten` in place; the first one has the number `nummer`.
    pub fn entschluesseln(&self, nummer: u64, daten: &mut [u8]) {
        self.sektoren(nummer, daten, 1);
    }

    /// Whether the known answer comes out, there and back.
    fn stimmt(&self) -> bool {
        let mut s = [0u8; SEKTOR];
        self.verschluesseln(probe::NUMMER, &mut s);
        let hin = s[..16] == probe::ANFANG && s[SEKTOR - 16..] == probe::ENDE;
        self.entschluesseln(probe::NUMMER, &mut s);
        hin && s == [0u8; SEKTOR]
    }
}

impl Drop for Xts {
    fn drop(&mut self) {
        [&mut self.hin, &mut self.her, &mut self.tweak].into_iter().for_each(wischen);
    }
}

/// Overwrites round keys so that the compiler keeps the writes.
fn wischen(r: &mut Runden) {
    for b in r.iter_mut().flatten() {
        // SAFETY: a valid byte of a borrowed array.
        unsafe { core::ptr::write_volatile(b, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

/// Works `daten` (blocks of 64 bytes) into a state of SHA-256.
pub type Verdichter = fn(&mut [u32; 8], &[u8]);

/// The compression of SHA-256 with the SHA extensions; `None`: not on this processor.
pub fn sha256() -> Option<Verdichter> {
    /// 0: not looked at yet, 1: no, 2: yes.
    static WAHL: AtomicU8 = AtomicU8::new(0);
    if WAHL.load(Ordering::Relaxed) == 0 {
        let gut = faehigkeiten().1 && {
            let (mut z, mut block) = (ANFANG, [0u8; 64]);
            block[..4].copy_from_slice(b"abc\x80");
            block[63] = 24;
            verdichten(&mut z, &block);
            z == probe::ABC
        };
        WAHL.store(1 + gut as u8, Ordering::Relaxed);
    }
    (WAHL.load(Ordering::Relaxed) == 2).then_some(verdichten as Verdichter)
}

fn verdichten(zustand: &mut [u32; 8], daten: &[u8]) {
    assert!(daten.len().is_multiple_of(64), "whole blocks");
    if !daten.is_empty() {
        // SAFETY: `daten` is that many whole blocks, the table is aligned and complete; handed out by `sha256`
        // only where the processor has the instructions.
        unsafe { ultar_ni_sha256_blocks(zustand, daten.as_ptr(), daten.len() / 64, &TAFEL) }
    }
}

/// Known answers, looked at before the first use.
mod probe {
    /// Data key 27 18 28 …, tweak key 31 41 59 … (the keys of IEEE 1619-2007, vectors 10 to 14).
    pub const SCHLUESSEL: [u8; 64] = [
        0x27, 0x18, 0x28, 0x18, 0x28, 0x45, 0x90, 0x45, 0x23, 0x53, 0x60, 0x28, 0x74, 0x71, 0x35, 0x26, //
        0x62, 0x49, 0x77, 0x57, 0x24, 0x70, 0x93, 0x69, 0x99, 0x59, 0x57, 0x49, 0x66, 0x96, 0x76, 0x27, //
        0x31, 0x41, 0x59, 0x26, 0x53, 0x58, 0x97, 0x93, 0x23, 0x84, 0x62, 0x64, 0x33, 0x83, 0x27, 0x95, //
        0x02, 0x88, 0x41, 0x97, 0x16, 0x93, 0x99, 0x37, 0x51, 0x05, 0x82, 0x09, 0x74, 0x94, 0x45, 0x92,
    ];
    /// A sector of zeros with this number: its first and its last block (from RustCrypto `aes`/`xts-mode`, the test
    /// `the_known_answers_are_the_ones_of_the_reviewed_software` works them out again).
    pub const NUMMER: u64 = 0xff;
    pub const ANFANG: [u8; 16] = [0x0d, 0x32, 0xcc, 0x75, 0x6a, 0x7f, 0x5c, 0x53, 0x59, 0x3a, 0x4a, 0x45, 0x44, 0x2e, 0x13, 0x50];
    pub const ENDE: [u8; 16] = [0x84, 0x86, 0x84, 0xaa, 0xb8, 0x8d, 0x9e, 0xd2, 0xd1, 0xeb, 0x74, 0x8b, 0x7f, 0x0a, 0x5c, 0x48];
    /// SHA-256("abc"), FIPS 180-4.
    pub const ABC: [u32; 8] = [0xba7816bf, 0x8f01cfea, 0x414140de, 0x5dae2223, 0xb00361a3, 0x96177a9c, 0xb410ff61, 0xf20015ad];
}

#[cfg(test)]
mod tests;
