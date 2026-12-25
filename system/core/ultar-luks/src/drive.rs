//! Drives of the person and partitions of other systems (OFFEN-PLAN 9.9b, 9.6a): opening what
//! `cryptsetup` makes and made – LUKS2 and LUKS1 with `aes-xts-plain64`, keys of 256 and 512
//! bits, encryption blocks of 512 and 4096 bytes, SHA-1, SHA-256 and SHA-512 – and destroying
//! the keys of a volume. The system's own data partition keeps the narrower rules of
//! [`crate::open`].

use crate::hash::Hash;
use crate::keyslot::{material, same, MAX_ITER};
use crate::{header, num, segment, Error, Reader, Rules, Secret, DATA_OFFSET, KEY_LEN, SECTOR};
use serde_json::Value;
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use zeroize::Zeroizing;

/// Bytes of the LUKS1 header.
const HEAD1: usize = 592;
/// Mark of a keyslot in use (LUKS1).
const ACTIVE: u32 = 0x00AC_71F3;
/// Most stripes of a LUKS1 keyslot (the format's own number is 4000).
const MAX_STRIPES: u32 = 16_000;
/// Most bytes that are overwritten to destroy the keys of a volume.
const MAX_KEYS: u64 = 64 << 20;

/// What opens the data of a volume.
pub struct Volume {
    /// The master key (64 bytes: AES-256, 32 bytes: AES-128).
    pub key: Secret,
    /// Where the encrypted data begins, in bytes.
    pub offset: u64,
    /// Bytes of one encryption block (512 or 4096).
    pub block: u32,
}

/// Which version of LUKS begins with `head` (at least 8 bytes): 1, 2 or none.
pub fn version(head: &[u8]) -> Option<u8> {
    match head.get(..8)?.strip_prefix(&crate::MAGIC)? {
        [0, 1] => Some(1),
        [0, 2] => Some(2),
        _ => None,
    }
}

/// Opens a volume of either version with `passphrase`; `read` gives bytes of the partition.
pub fn open_drive(read: &mut Reader<'_>, passphrase: &[u8]) -> Result<Volume, Error> {
    let mut head = [0u8; HEAD1];
    read(0, &mut head)?;
    if version(&head) == Some(1) {
        return open_first(read, &head, passphrase);
    }
    let meta = header::read_best(read)?;
    let (offset, block) = segment(&meta, Rules::Drive)?;
    let key = crate::master_key(&meta, read, passphrase, Rules::Drive)?;
    Ok(Volume { key, offset, block })
}

/// The most memory (bytes) one of the volume's key derivations takes.
pub fn memory_needed(read: &mut Reader<'_>) -> Result<u64, Error> {
    let mut head = [0u8; 8];
    read(0, &mut head)?;
    if version(&head) == Some(1) {
        return Ok(0);
    }
    let meta = header::read_best(read)?;
    let slots = meta["keyslots"].as_object();
    let kib = slots.into_iter().flat_map(|s| s.values());
    let most = kib.filter_map(|s| num(&s["kdf"]["memory"])).max();
    Ok(most.unwrap_or(0).saturating_mul(1024))
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The text of a zero-padded field.
fn text(field: &[u8]) -> &str {
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    std::str::from_utf8(&field[..end]).unwrap_or("")
}

/// LUKS1: eight keyslots with PBKDF2, one cipher and hash for all.
fn open_first(
    read: &mut Reader<'_>,
    head: &[u8; HEAD1],
    passphrase: &[u8],
) -> Result<Volume, Error> {
    if text(&head[8..40]) != "aes" || text(&head[40..72]) != "xts-plain64" {
        return Err(Error::Unsupported("cipher (only aes-xts-plain64)"));
    }
    let hash = Hash::named(text(&head[72..104])).ok_or(Error::Unsupported("hash"))?;
    let len = be32(head, 108) as usize;
    if len != KEY_LEN && len != KEY_LEN / 2 {
        return Err(Error::Unsupported("key size"));
    }
    let offset = u64::from(be32(head, 104)) * SECTOR;
    let rounds = be32(head, 164);
    if offset < SECTOR || rounds == 0 || rounds > MAX_ITER {
        return Err(Error::Header("payload offset or iterations"));
    }
    let mut tried = false;
    for slot in head[208..].chunks_exact(48) {
        let (rounds_slot, stripes) = (be32(slot, 4), be32(slot, 44));
        let sane = (1..=MAX_ITER).contains(&rounds_slot) && (1..=MAX_STRIPES).contains(&stripes);
        if be32(slot, 0) != ACTIVE || !sane {
            continue;
        }
        tried = true;
        let mut key: Secret = Zeroizing::new(vec![0u8; len]);
        hash.pbkdf2(passphrase, &slot[8..40], rounds_slot, &mut key);
        let stripes = stripes as usize;
        let size = (len * stripes).next_multiple_of(SECTOR as usize);
        let at = u64::from(be32(slot, 40)) * SECTOR;
        let found = material(read, (at, size), &key, (hash, len, stripes))?;
        let mut digest = [0u8; 20];
        hash.pbkdf2(&found, &head[132..164], rounds, &mut digest);
        if same(&digest, &head[112..132]) {
            let block = SECTOR as u32;
            return Ok(Volume {
                key: found,
                offset,
                block,
            });
        }
    }
    Err(match tried {
        true => Error::Passphrase,
        false => Error::Unsupported("no usable keyslot"),
    })
}

/// Where the encrypted data of the volume begins: everything before it are headers and keys.
/// A damaged header: where `cryptsetup` and Ultar begin it.
fn keys_end(read: &mut Reader<'_>) -> u64 {
    let mut head = [0u8; HEAD1];
    let first = read(0, &mut head).is_ok() && version(&head) == Some(1);
    let end = if first {
        Some(u64::from(be32(&head, 104)) * SECTOR)
    } else {
        header::read_best(read).ok().and_then(|meta| {
            let segments = meta["segments"].as_object()?;
            let starts = segments.values().filter_map(|s: &Value| num(&s["offset"]));
            starts.min()
        })
    };
    end.unwrap_or(DATA_OFFSET).clamp(1 << 20, MAX_KEYS)
}

/// Destroys the keys of the volume on `drive` (`size` bytes): both headers and every keyslot are
/// overwritten with random bytes and then with zeros, each on the medium before the next. The
/// data stays, and nobody can read it any more – the passphrase opens nothing. Answers how many
/// bytes were overwritten.
pub fn destroy_keys(drive: &mut File, size: u64) -> Result<u64, Error> {
    destroy_keys_at(drive, 0, size)
}

/// The same for the volume that begins at byte `start` of a disk.
pub fn destroy_keys_at(drive: &mut File, start: u64, size: u64) -> Result<u64, Error> {
    let end = {
        let mut from = &*drive;
        let mut read = |at: u64, buf: &mut [u8]| -> Result<(), Error> {
            use std::io::Read;
            from.seek(SeekFrom::Start(start.saturating_add(at)))?;
            Ok(from.read_exact(buf)?)
        };
        keys_end(&mut read).min(size)
    };
    let mut piece = vec![0u8; 1 << 20];
    for random in [true, false] {
        drive.seek(SeekFrom::Start(start))?;
        let mut at = 0;
        while at < end {
            let n = (end - at).min(piece.len() as u64) as usize;
            match random {
                true => crate::random(&mut piece[..n])?,
                false => piece.fill(0),
            }
            drive.write_all(&piece[..n])?;
            at += n as u64;
        }
        drive.sync_all()?;
    }
    Ok(end)
}
