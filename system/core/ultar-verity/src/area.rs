//! The verity area behind the ext4 file system of a system image.
//!
//! The file system's size (blocks count × block size from its superblock, rounded up to 4 KiB)
//! says where the area starts; this size is only a locator – `verity.conf` names the protected
//! data blocks itself and the start refuses when the two disagree.
//!
//! Header (16 KiB, [`HEADER`] bytes):
//!
//! | Offset | Field |
//! |---|---|
//! | 0 | magic `"UVH1"` |
//! | 4 | length of `verity.conf` (u32 LE, 1 … 4096) |
//! | 8 | length of `verity.sig` (u32 LE, 0 = not signed yet) |
//! | 12 … 63 | zero |
//! | 64 | `verity.conf`, then `verity.sig` (the `UVR1` envelope), the rest zero |

use crate::sign;
use crate::tree::BLOCK;
use alloc::vec;
use alloc::vec::Vec;

/// Size of the header in bytes; the hash tree follows it.
pub const HEADER: u64 = 16384;
/// Magic of the header.
pub const MAGIC: [u8; 4] = *b"UVH1";
const BODY: usize = 64;

/// Offset of the ext4 superblock in a partition and the bytes of it that are needed.
pub const EXT4_SB_OFFSET: u64 = 1024;
/// Bytes of the superblock that [`data_bytes`] reads.
pub const EXT4_SB_LEN: usize = 1024;

/// End of the ext4 file system whose superblock is `sb` (the 1024 bytes at offset 1024), rounded
/// up to [`BLOCK`]: where the header lies. `None` when `sb` is not an ext4 superblock, or when the
/// header behind that end would not fit below 2^64 bytes.
pub fn data_bytes(sb: &[u8]) -> Option<u64> {
    if sb.len() < EXT4_SB_LEN || u16::from_le_bytes([sb[0x38], sb[0x39]]) != 0xEF53 {
        return None;
    }
    let le32 = |o: usize| u64::from(u32::from_le_bytes([sb[o], sb[o + 1], sb[o + 2], sb[o + 3]]));
    let log = le32(0x18);
    if log > 6 {
        return None;
    }
    let mut blocks = le32(0x04);
    if le32(0x60) & 0x80 != 0 {
        blocks |= le32(0x150) << 32;
    }
    let bytes = blocks
        .checked_mul(1024 << log)?
        .checked_next_multiple_of(BLOCK as u64)?;
    // the header follows: where it would end past 2^64, there is none (callers add HEADER)
    bytes.checked_add(HEADER)?;
    Some(bytes)
}

/// A parsed header: the bytes of `verity.conf` and, once signed, of `verity.sig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header<'a> {
    /// `verity.conf` as built.
    pub conf: &'a [u8],
    /// `verity.sig` (`UVR1` envelope); `None` before the release server signed it.
    pub sig: Option<&'a [u8]>,
}

/// Why a header with the magic is not usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderError {
    /// Lengths out of range or reserved bytes not zero.
    Malformed,
}

/// Reads a header. `Ok(None)`: no magic – the image has no verity area.
pub fn parse(region: &[u8]) -> Result<Option<Header<'_>>, HeaderError> {
    if region.len() < HEADER as usize || region[..4] != MAGIC {
        return Ok(None);
    }
    let le = |o: usize| {
        u32::from_le_bytes([region[o], region[o + 1], region[o + 2], region[o + 3]]) as usize
    };
    let (conf_len, sig_len) = (le(4), le(8));
    if conf_len == 0
        || conf_len > sign::MAX_CONF
        || sig_len > sign::MAX_SIG
        || region[12..BODY].iter().any(|b| *b != 0)
    {
        return Err(HeaderError::Malformed);
    }
    let end = BODY + conf_len + sig_len;
    if region[end..HEADER as usize].iter().any(|b| *b != 0) {
        return Err(HeaderError::Malformed);
    }
    let conf = &region[BODY..BODY + conf_len];
    let sig = (sig_len > 0).then(|| &region[BODY + conf_len..end]);
    Ok(Some(Header { conf, sig }))
}

/// The header for `conf` and (optionally) `sig`. `None` when one of them is too long or `conf` empty.
pub fn encode(conf: &[u8], sig: Option<&[u8]>) -> Option<Vec<u8>> {
    let sig = sig.unwrap_or(&[]);
    if conf.is_empty() || conf.len() > sign::MAX_CONF || sig.len() > sign::MAX_SIG {
        return None;
    }
    let mut out = vec![0u8; HEADER as usize];
    out[..4].copy_from_slice(&MAGIC);
    out[4..8].copy_from_slice(&(conf.len() as u32).to_le_bytes());
    out[8..12].copy_from_slice(&(sig.len() as u32).to_le_bytes());
    out[BODY..BODY + conf.len()].copy_from_slice(conf);
    out[BODY + conf.len()..BODY + conf.len() + sig.len()].copy_from_slice(sig);
    Some(out)
}
