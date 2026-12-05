//! `verity.conf` of a system image for the Ultar kernel: `name=value` lines (the format of
//! `ultar-secure`'s `verity.conf`, whose `uverity-sign` signs it unchanged). Required here:
//!
//! | Line | Meaning |
//! |---|---|
//! | `roothash=` | root hash, 64 hex digits |
//! | `salt=` | salt, 0 … 128 hex digits |
//! | `hash_alg=sha256`, `data_block_size=4096`, `hash_block_size=4096` | fixed values |
//! | `data_blocks=` | protected 4 KiB blocks from the start of the partition |
//! | `hash_offset=` | byte offset of the hash tree in the partition |
//! | `rollback_index=` | version number (as in the update manifest) |
//!
//! `data_dev=`, `hash_dev=` and `state_dev=` (needed by `uverity-sign`) are written as
//! `ultar-system`, `ultar-system` and `ultar-data` and not read here. A repeated line refuses the
//! whole file (no guessing which one counts).

use crate::hex;
use crate::tree::{BLOCK, MAX_SALT};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The values of a `verity.conf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conf {
    /// Root hash of the tree.
    pub root: [u8; 32],
    /// Salt (at most [`MAX_SALT`] bytes).
    pub salt: Vec<u8>,
    /// Protected data blocks.
    pub data_blocks: u64,
    /// Byte offset of the hash tree.
    pub hash_offset: u64,
    /// Version number.
    pub rollback_index: u64,
}

const KEYS: [&str; 11] = [
    "roothash",
    "salt",
    "hash_alg",
    "data_block_size",
    "hash_block_size",
    "data_blocks",
    "hash_offset",
    "rollback_index",
    "data_dev",
    "hash_dev",
    "state_dev",
];

/// Parses the bytes of a `verity.conf`. `None`: not UTF-8, a required line missing, a value
/// malformed, or a known line repeated.
pub fn parse(bytes: &[u8]) -> Option<Conf> {
    let text = core::str::from_utf8(bytes).ok()?;
    let mut seen = [false; KEYS.len()];
    let mut vals: [&str; KEYS.len()] = [""; KEYS.len()];
    for line in text.lines().map(str::trim) {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if let Some(i) = KEYS.iter().position(|x| *x == k.trim()) {
            if seen[i] {
                return None;
            }
            seen[i] = true;
            vals[i] = v.trim();
        }
    }
    if !seen[..8].iter().all(|s| *s) {
        return None;
    }
    let mut root = [0u8; 32];
    if !hex::decode_into(vals[0], &mut root) {
        return None;
    }
    let salt_hex = vals[1];
    if !salt_hex.len().is_multiple_of(2) || salt_hex.len() > MAX_SALT * 2 {
        return None;
    }
    let mut salt = alloc::vec![0u8; salt_hex.len() / 2];
    if !hex::decode_into(salt_hex, &mut salt) {
        return None;
    }
    let block = format!("{BLOCK}");
    if vals[2] != "sha256" || vals[3] != block || vals[4] != block {
        return None;
    }
    let num = |s: &str| -> Option<u64> {
        (!s.is_empty()
            && s.bytes().all(|b| b.is_ascii_digit())
            && (s == "0" || !s.starts_with('0')))
        .then(|| s.parse().ok())
        .flatten()
    };
    Some(Conf {
        root,
        salt,
        data_blocks: num(vals[5])?,
        hash_offset: num(vals[6])?,
        rollback_index: num(vals[7])?,
    })
}

/// The text of a `verity.conf` for `c` (what `uverity-mk format` writes).
pub fn render(c: &Conf) -> String {
    format!(
        "data_dev=ultar-system\nhash_dev=ultar-system\nroothash={}\nsalt={}\nhash_alg=sha256\ndata_block_size={BLOCK}\nhash_block_size={BLOCK}\ndata_blocks={}\nhash_offset={}\nrollback_index={}\nstate_dev=ultar-data\n",
        hex::encode(&c.root),
        hex::encode(&c.salt),
        c.data_blocks,
        c.hash_offset,
        c.rollback_index
    )
}
