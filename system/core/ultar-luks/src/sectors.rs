//! `aes-xts-plain64`: the tweak is the number of the 512-byte sector (little endian) an
//! encryption block begins at, counted from the start of the encrypted area – as dm-crypt does,
//! also for the blocks of 4096 bytes that `cryptsetup` prefers on newer drives.

use crate::{Key, KEY_LEN, SECTOR};
use aes::cipher::KeyInit;
use aes::{Aes128, Aes256};
use xts_mode::{get_tweak_default, Xts128};

/// The two key lengths of AES-XTS.
enum Cipher {
    Long(Box<Xts128<Aes256>>),
    Short(Box<Xts128<Aes128>>),
}

/// Encrypts and decrypts whole sectors with one XTS key.
pub struct Sectors(Cipher);

/// Both halves of an XTS key; the copies are cleared.
fn halves<const N: usize, T>(key: &[u8], build: impl FnOnce([u8; N], [u8; N]) -> T) -> T {
    let mut data = [0u8; N];
    let mut tweak = [0u8; N];
    data.copy_from_slice(&key[..N]);
    tweak.copy_from_slice(&key[N..]);
    let pair = build(data, tweak);
    data.fill(0);
    tweak.fill(0);
    pair
}

impl Sectors {
    /// XTS with the first half of `key` for the data, the second for the tweak.
    pub fn new(key: &[u8; KEY_LEN]) -> Sectors {
        // fixed-size halves: no length to get wrong, nothing that can fail
        halves(key, |data: [u8; 32], tweak: [u8; 32]| {
            let (data, tweak) = (Aes256::new(&data.into()), Aes256::new(&tweak.into()));
            Sectors(Cipher::Long(Box::new(Xts128::new(data, tweak))))
        })
    }

    /// The same for a key of 64 bytes (AES-256) or 32 bytes (AES-128); `None` for others.
    pub fn of(key: &[u8]) -> Option<Sectors> {
        if let Ok(long) = key.try_into() {
            return Some(Sectors::new(long));
        }
        (key.len() == KEY_LEN / 2).then(|| {
            halves(key, |data: [u8; 16], tweak: [u8; 16]| {
                let (data, tweak) = (Aes128::new(&data.into()), Aes128::new(&tweak.into()));
                Sectors(Cipher::Short(Box::new(Xts128::new(data, tweak))))
            })
        })
    }

    /// From a master key.
    pub fn from_key(key: &Key) -> Sectors {
        Sectors::new(key)
    }

    /// Encrypts `buf` (whole sectors) that starts at sector `first` of the area.
    pub fn encrypt(&self, first: u64, buf: &mut [u8]) {
        self.encrypt_blocks(first, SECTOR, buf);
    }

    /// Decrypts `buf` (whole sectors) that starts at sector `first` of the area.
    pub fn decrypt(&self, first: u64, buf: &mut [u8]) {
        self.decrypt_blocks(first, SECTOR, buf);
    }

    /// Encrypts `buf`, whole encryption blocks of `block` bytes from sector `first` on.
    pub fn encrypt_blocks(&self, first: u64, block: u64, buf: &mut [u8]) {
        let (size, at, step) = blocks(first, block, buf.len());
        let tweak = |n: u128| get_tweak_default(n * step);
        match &self.0 {
            Cipher::Long(x) => x.encrypt_area(buf, size, at, tweak),
            Cipher::Short(x) => x.encrypt_area(buf, size, at, tweak),
        }
    }

    /// Decrypts `buf`, whole encryption blocks of `block` bytes from sector `first` on.
    pub fn decrypt_blocks(&self, first: u64, block: u64, buf: &mut [u8]) {
        let (size, at, step) = blocks(first, block, buf.len());
        let tweak = |n: u128| get_tweak_default(n * step);
        match &self.0 {
            Cipher::Long(x) => x.decrypt_area(buf, size, at, tweak),
            Cipher::Short(x) => x.decrypt_area(buf, size, at, tweak),
        }
    }
}

/// Size of a block, number of the first one and sectors per block.
fn blocks(first: u64, block: u64, len: usize) -> (usize, u128, u128) {
    let step = block / SECTOR;
    assert!(step > 0 && first.is_multiple_of(step), "whole blocks only");
    assert_eq!(len as u64 % block, 0, "whole sectors only");
    (block as usize, u128::from(first / step), u128::from(step))
}
