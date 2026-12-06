//! The generator: a ChaCha20 DRBG keyed from a SHA-256 entropy pool.
//!
//! * **Pool**: every input is hashed into a 256-bit pool together with the credit its source
//!   vouches for ([`Drbg::mischen`]). At [`SEED_BITS`] credited bits the key is derived from the
//!   pool again and the generator counts as **seeded**; the pool moves on through a second hash,
//!   so the key cannot be recomputed from a later pool.
//! * **Output** ([`Drbg::erzeugen`]): ChaCha20 blocks of the current key; afterwards the next block
//!   becomes the key (fast key erasure), so a later read of the state does not give earlier output
//!   back. After [`RESEED_BYTES`] of output the key is derived from the pool again (the caller
//!   mixes fresh processor entropy in first where it has some).
//! * **Not seeded**: [`Drbg::erzeugen`] refuses ([`NichtGesaet`]) and writes nothing - the generator
//!   has no fallback that could give weak output.

use crate::chacha;
use crate::sha256::sha256;

/// After this many bytes of output the key is derived from the pool again.
pub const RESEED_BYTES: u64 = 1 << 20;
/// Credit (bits) at which the key is derived from the pool and the generator counts as seeded.
pub const SEED_BITS: u32 = 256;

/// The generator was never keyed from a pool with a full credit: no output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NichtGesaet;

/// The state of the generator (in the kernel behind one lock).
#[derive(Clone)]
pub struct Drbg {
    key: [u8; 32],
    counter: u64,
    seit_reseed: u64,
    pool: [u8; 32],
    kredit: u32,
    gesaet: bool,
    reseeds: u64,
}

impl Default for Drbg {
    fn default() -> Self {
        Self::neu()
    }
}

impl Drbg {
    /// An empty, unseeded generator.
    pub const fn neu() -> Self {
        Self {
            key: [0; 32],
            counter: 0,
            seit_reseed: 0,
            pool: [0; 32],
            kredit: 0,
            gesaet: false,
            reseeds: 0,
        }
    }

    /// Whether the key ever came from a pool with a full credit.
    pub fn gesaet(&self) -> bool {
        self.gesaet
    }

    /// How often the key was derived from the pool.
    pub fn reseeds(&self) -> u64 {
        self.reseeds
    }

    /// Credit (bits) gathered since the last reseed.
    pub fn kredit(&self) -> u32 {
        self.kredit
    }

    /// Whether the next [`Drbg::erzeugen`] derives a new key from the pool because of the amount
    /// of output (the caller can mix fresh entropy in before).
    pub fn reseed_faellig(&self) -> bool {
        self.seit_reseed >= RESEED_BYTES
    }

    /// Hashes `data` into the pool with `credit` bits of entropy; derives a new key when the credit
    /// is full. Returns whether that happened.
    pub fn mischen(&mut self, data: &[u8], credit: u32) -> bool {
        self.pool = sha256(&[&self.pool, data, &credit.to_le_bytes()]);
        self.kredit = self.kredit.saturating_add(credit);
        if self.kredit >= SEED_BITS {
            self.reseed();
            return true;
        }
        false
    }

    fn reseed(&mut self) {
        self.reseeds += 1;
        let key = sha256(&[
            b"ultar-zufall-schluessel",
            &self.pool,
            &self.key,
            &self.reseeds.to_le_bytes(),
        ]);
        self.pool = sha256(&[
            b"ultar-zufall-vorrat",
            &self.pool,
            &self.reseeds.to_le_bytes(),
        ]);
        self.key = key;
        self.counter = 0;
        self.seit_reseed = 0;
        self.kredit = 0;
        self.gesaet = true;
    }

    /// Fills `out` with output of the generator; refuses (and writes nothing) while not seeded.
    pub fn erzeugen(&mut self, out: &mut [u8]) -> Result<(), NichtGesaet> {
        if !self.gesaet {
            return Err(NichtGesaet);
        }
        if self.reseed_faellig() {
            self.reseed();
        }
        let mut block = [0u8; 64];
        for chunk in out.chunks_mut(64) {
            chacha::block(&self.key, self.counter, &mut block);
            self.counter += 1;
            chunk.copy_from_slice(&block[..chunk.len()]);
        }
        self.seit_reseed = self.seit_reseed.saturating_add(out.len() as u64);
        // fast key erasure: the next block becomes the key, the old one is gone
        chacha::block(&self.key, self.counter, &mut block);
        self.key.copy_from_slice(&block[..32]);
        self.counter = 0;
        block.fill(0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn gesaet() -> Drbg {
        let mut d = Drbg::neu();
        assert!(!d.mischen(b"erste haelfte", 128));
        assert!(d.mischen(b"zweite haelfte", 128));
        d
    }

    #[test]
    fn no_output_before_the_seeding() {
        let mut d = Drbg::neu();
        let mut out = [0xAAu8; 32];
        assert_eq!(d.erzeugen(&mut out), Err(NichtGesaet));
        assert_eq!(out, [0xAA; 32], "nothing written");
        // input without credit (or too little) does not seed
        d.mischen(b"ohne kredit", 0);
        d.mischen(b"zu wenig", SEED_BITS - 1);
        assert!(!d.gesaet());
        assert_eq!(d.erzeugen(&mut out), Err(NichtGesaet));
        d.mischen(b"das letzte bit", 1);
        assert!(d.gesaet());
        assert_eq!(d.reseeds(), 1);
        assert_eq!(d.kredit(), 0);
        assert!(d.erzeugen(&mut out).is_ok());
        assert_ne!(out, [0xAA; 32]);
    }

    #[test]
    fn known_answer_of_the_first_output() {
        // the first output is ChaCha20 under key = SHA-256("ultar-zufall-schluessel" || pool ||
        // zero key || reseeds = 1), pool = SHA-256(SHA-256(0^32 || "x" || 256 LE) ...) - recomputed
        // here from the parts to pin the construction
        let mut d = Drbg::neu();
        d.mischen(b"x", 256);
        let pool = sha256(&[&[0u8; 32], b"x", &256u32.to_le_bytes()]);
        let key = sha256(&[
            b"ultar-zufall-schluessel",
            &pool,
            &[0u8; 32],
            &1u64.to_le_bytes(),
        ]);
        let mut want = [0u8; 64];
        chacha::block(&key, 0, &mut want);
        let mut out = [0u8; 64];
        d.erzeugen(&mut out).unwrap();
        assert_eq!(out, want);
        // the key afterwards is the first 32 bytes of block 1 (fast key erasure)
        let mut next = [0u8; 64];
        chacha::block(&key, 1, &mut next);
        assert_eq!(d.key, next[..32]);
    }

    #[test]
    fn the_key_changes_after_every_request() {
        let mut d = gesaet();
        let mut keys = HashSet::new();
        keys.insert(d.key);
        for n in [0usize, 1, 8, 63, 64, 65, 4096] {
            let before = d.key;
            let mut out = vec![0u8; n];
            d.erzeugen(&mut out).unwrap();
            assert_ne!(d.key, before, "{n} bytes");
            assert!(keys.insert(d.key), "a key came back");
            assert_eq!(d.counter, 0);
        }
        // the old key does not give the next output (it is gone, not just moved)
        let old = d.key;
        let mut a = [0u8; 64];
        d.erzeugen(&mut a).unwrap();
        let mut b = [0u8; 64];
        d.erzeugen(&mut b).unwrap();
        let mut from_old = [0u8; 64];
        chacha::block(&old, 0, &mut from_old);
        assert_eq!(a, from_old);
        assert_ne!(b, from_old);
    }

    #[test]
    fn reseed_after_the_amount_of_output() {
        let mut d = gesaet();
        assert_eq!(d.reseeds(), 1);
        let mut buf = vec![0u8; 64 * 1024];
        for _ in 0..RESEED_BYTES / buf.len() as u64 {
            d.erzeugen(&mut buf).unwrap();
        }
        assert!(d.reseed_faellig());
        assert_eq!(d.reseeds(), 1, "the reseed comes with the next request");
        d.erzeugen(&mut buf[..8]).unwrap();
        assert_eq!(d.reseeds(), 2);
        assert!(!d.reseed_faellig());
        // fresh credit also reseeds
        d.mischen(b"neu", SEED_BITS);
        assert_eq!(d.reseeds(), 3);
    }

    #[test]
    fn no_output_repeats_across_reseeds() {
        let mut d = gesaet();
        let mut seen = HashSet::new();
        let mut buf = vec![0u8; 32 * 1024];
        for i in 0..(3 * RESEED_BYTES / buf.len() as u64 + 2) {
            if i == 10 || i == 70 {
                d.mischen(&i.to_le_bytes(), SEED_BITS);
            }
            d.erzeugen(&mut buf).unwrap();
            for block in buf.chunks_exact(16) {
                assert!(
                    seen.insert(<[u8; 16]>::try_from(block).unwrap()),
                    "output repeated"
                );
            }
        }
        // the seeding, new entropy at requests 10 and 70, and one by amount between them (60
        // requests = 1.875 MiB; a reseed by entropy restarts the count, 27 requests after 70 stay
        // below 1 MiB)
        assert_eq!(d.reseeds(), 4);
        // two generators with the same input give the same output; different input, different output
        let mut a = gesaet();
        let mut b = gesaet();
        let mut c = Drbg::neu();
        c.mischen(b"anders", SEED_BITS);
        let (mut x, mut y, mut z) = ([0u8; 32], [0u8; 32], [0u8; 32]);
        a.erzeugen(&mut x).unwrap();
        b.erzeugen(&mut y).unwrap();
        c.erzeugen(&mut z).unwrap();
        assert_eq!(x, y);
        assert_ne!(x, z);
    }
}
