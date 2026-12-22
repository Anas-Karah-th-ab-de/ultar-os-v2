//! Indexed (HTree) directories: the name hash and the index blocks (OFFEN-PLAN 3.15).
//!
//! A directory with the index flag keeps in its block 0 (`dx_root`: `.`, `..`, a header and
//! `(hash, block)` entries) and, with one or two more levels, in index blocks (`dx_node`: an empty
//! record over the whole block, then entries) where each name lies: the leaf whose hash range holds
//! the hash of the name. Entry 0 holds `limit` and `count` in place of its hash (hash 0). With
//! `metadata_csum` an 8-byte tail follows the `limit` entries (reserved, checksum).
//!
//! The hash is computed as Linux does (`fs/ext4/hash.c`): `legacy`, `half_md4` or `tea`, with the
//! file system's seed, each signed or unsigned as the superblock says; the low bit is cleared.
//! Every block comes from the disk and is not trusted: counts and limits are checked against the
//! block before any entry is read.

use alloc::vec::Vec;

/// The hash kinds of `dx_root_info.hash_version`.
pub const LEGACY: u8 = 0;
/// See [`LEGACY`].
pub const HALF_MD4: u8 = 1;
/// See [`LEGACY`].
pub const TEA: u8 = 2;

/// The seed Linux takes when the superblock's is all zero.
const DEFAULT_SEED: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];

fn tea_transform(buf: &mut [u32; 4], input: &[u32]) {
    const DELTA: u32 = 0x9E37_79B9;
    let (mut sum, mut b0, mut b1) = (0u32, buf[0], buf[1]);
    let (a, b, c, d) = (input[0], input[1], input[2], input[3]);
    for _ in 0..16 {
        sum = sum.wrapping_add(DELTA);
        b0 = b0.wrapping_add((b1 << 4).wrapping_add(a) ^ b1.wrapping_add(sum) ^ (b1 >> 5).wrapping_add(b));
        b1 = b1.wrapping_add((b0 << 4).wrapping_add(c) ^ b0.wrapping_add(sum) ^ (b0 >> 5).wrapping_add(d));
    }
    buf[0] = buf[0].wrapping_add(b0);
    buf[1] = buf[1].wrapping_add(b1);
}

fn half_md4_transform(buf: &mut [u32; 4], x: &[u32]) {
    const K2: u32 = 0o13240474631;
    const K3: u32 = 0o15666365641;
    let f = |x: u32, y: u32, z: u32| z ^ (x & (y ^ z));
    let g = |x: u32, y: u32, z: u32| (x & y).wrapping_add((x ^ y) & z);
    let h = |x: u32, y: u32, z: u32| x ^ y ^ z;
    let (mut a, mut b, mut c, mut d) = (buf[0], buf[1], buf[2], buf[3]);
    macro_rules! round {
        ($f:expr, $a:ident, $b:ident, $c:ident, $d:ident, $x:expr, $s:expr) => {
            $a = $a.wrapping_add($f($b, $c, $d)).wrapping_add($x).rotate_left($s)
        };
    }
    round!(f, a, b, c, d, x[0], 3);
    round!(f, d, a, b, c, x[1], 7);
    round!(f, c, d, a, b, x[2], 11);
    round!(f, b, c, d, a, x[3], 19);
    round!(f, a, b, c, d, x[4], 3);
    round!(f, d, a, b, c, x[5], 7);
    round!(f, c, d, a, b, x[6], 11);
    round!(f, b, c, d, a, x[7], 19);
    round!(g, a, b, c, d, x[1].wrapping_add(K2), 3);
    round!(g, d, a, b, c, x[3].wrapping_add(K2), 5);
    round!(g, c, d, a, b, x[5].wrapping_add(K2), 9);
    round!(g, b, c, d, a, x[7].wrapping_add(K2), 13);
    round!(g, a, b, c, d, x[0].wrapping_add(K2), 3);
    round!(g, d, a, b, c, x[2].wrapping_add(K2), 5);
    round!(g, c, d, a, b, x[4].wrapping_add(K2), 9);
    round!(g, b, c, d, a, x[6].wrapping_add(K2), 13);
    round!(h, a, b, c, d, x[3].wrapping_add(K3), 3);
    round!(h, d, a, b, c, x[7].wrapping_add(K3), 9);
    round!(h, c, d, a, b, x[2].wrapping_add(K3), 11);
    round!(h, b, c, d, a, x[6].wrapping_add(K3), 15);
    round!(h, a, b, c, d, x[1].wrapping_add(K3), 3);
    round!(h, d, a, b, c, x[5].wrapping_add(K3), 9);
    round!(h, c, d, a, b, x[0].wrapping_add(K3), 11);
    round!(h, b, c, d, a, x[4].wrapping_add(K3), 15);
    buf[0] = buf[0].wrapping_add(a);
    buf[1] = buf[1].wrapping_add(b);
    buf[2] = buf[2].wrapping_add(c);
    buf[3] = buf[3].wrapping_add(d);
}

/// A byte of a name as Linux reads it: as `signed char` or `unsigned char`.
fn byte(b: u8, unsigned: bool) -> u32 {
    if unsigned {
        u32::from(b)
    } else {
        b as i8 as i32 as u32
    }
}

/// `str2hashbuf`: `num` words from (at most `num * 4` bytes of) `msg`, padded with its length.
fn str2hashbuf(msg: &[u8], unsigned: bool, out: &mut [u32], num: usize) {
    let len = msg.len() as u32;
    let mut pad = len | (len << 8);
    pad |= pad << 16;
    let mut val = pad;
    let take = msg.len().min(num * 4);
    let mut k = 0;
    for (i, &c) in msg[..take].iter().enumerate() {
        val = byte(c, unsigned).wrapping_add(val << 8);
        if i % 4 == 3 {
            out[k] = val;
            k += 1;
            val = pad;
        }
    }
    if k < num {
        out[k] = val;
        k += 1;
    }
    for w in out.iter_mut().take(num).skip(k) {
        *w = pad;
    }
}

fn legacy(name: &[u8], unsigned: bool) -> u32 {
    let (mut h0, mut h1) = (0x12a3_fe2du32, 0x37ab_e8f9u32);
    for &c in name {
        let mut h = h1.wrapping_add(h0 ^ byte(c, unsigned).wrapping_mul(7_152_373));
        if h & 0x8000_0000 != 0 {
            h = h.wrapping_sub(0x7fff_ffff);
        }
        h1 = h0;
        h0 = h;
    }
    h0 << 1
}

/// The hash of `name` in a directory indexed with `version` ([`LEGACY`], [`HALF_MD4`], [`TEA`]),
/// `unsigned` when the superblock says so (`s_flags` bit 1), with the superblock's `seed`. `None`
/// for a hash kind this writer does not compute (siphash of encrypted folders with case folding).
pub fn name_hash(version: u8, unsigned: bool, seed: [u32; 4], name: &[u8]) -> Option<u32> {
    let mut buf = if seed.iter().any(|&w| w != 0) { seed } else { DEFAULT_SEED };
    let mut input = [0u32; 8];
    let hash = match version {
        LEGACY => legacy(name, unsigned),
        HALF_MD4 => {
            let mut p = name;
            loop {
                str2hashbuf(p, unsigned, &mut input, 8);
                half_md4_transform(&mut buf, &input);
                if p.len() <= 32 {
                    break;
                }
                p = &p[32..];
            }
            buf[1]
        }
        TEA => {
            let mut p = name;
            loop {
                str2hashbuf(p, unsigned, &mut input, 4);
                tea_transform(&mut buf, &input);
                if p.len() <= 16 {
                    break;
                }
                p = &p[16..];
            }
            buf[0]
        }
        _ => return None,
    };
    let hash = hash & !1;
    // the end-of-directory value of 32-bit readdir positions is never a name's hash
    Some(if hash == 0x7fff_ffff << 1 { (0x7fff_ffff - 1) << 1 } else { hash })
}

fn u16_at(b: &[u8], o: usize) -> Option<usize> {
    Some(u16::from_le_bytes([*b.get(o)?, *b.get(o + 1)?]) as usize)
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]))
}

/// The header of a `dx_root` block: hash kind, levels of index blocks below it (0: the entries
/// name leaves) and where its entries start (`count_offset`). `None` when the block is no index
/// root this writer understands (records of `.` and `..`, `info_length` 8, at most 2 levels).
pub fn root(blk: &[u8]) -> Option<(u8, u8, usize)> {
    let dot = u16_at(blk, 4)?;
    let dotdot = u16_at(blk, 12 + 4)?;
    if dot != 12 || blk.get(6..9)? != [1, 2, b'.'] || dotdot + 12 != blk.len() || blk.get(18)? != &2 {
        return None;
    }
    let (version, info_len, levels) = (*blk.get(28)?, *blk.get(29)?, *blk.get(30)?);
    (info_len == 8 && levels <= 2).then_some((version, levels, 32))
}

/// Whether `blk` is a `dx_node` (an empty record over the whole block); its entries start at 8.
pub fn is_node(blk: &[u8]) -> bool {
    u32_at(blk, 0) == Some(0) && u16_at(blk, 4).is_some_and(|r| r == blk.len() || (r == 0 && blk.len() == 65536))
}

/// `limit` and `count` of the entries at `off`, checked: `0 < count <= limit` and the `limit`
/// entries (with the checksum tail of `tail` bytes) inside the block.
pub fn counts(blk: &[u8], off: usize, tail: usize) -> Option<(usize, usize)> {
    let (limit, count) = (u16_at(blk, off)?, u16_at(blk, off + 2)?);
    let fits = off.checked_add(limit.checked_mul(8)?)?.checked_add(tail)? <= blk.len();
    (count > 0 && count <= limit && fits).then_some((limit, count))
}

/// Entry `i` of the entries at `off`: (hash, logical block); entry 0 has hash 0.
pub fn entry(blk: &[u8], off: usize, i: usize) -> Option<(u32, u32)> {
    let at = off + i * 8;
    let hash = if i == 0 { 0 } else { u32_at(blk, at)? };
    Some((hash, u32_at(blk, at + 4)?))
}

/// The entry whose range holds `hash` among `count` entries at `off`: the last one whose hash is
/// not above it (Linux `dx_probe`).
pub fn find(blk: &[u8], off: usize, count: usize, hash: u32) -> Option<usize> {
    let mut at = 0;
    for i in 1..count {
        if entry(blk, off, i)?.0 > hash {
            break;
        }
        at = i;
    }
    Some(at)
}

/// Inserts `(hash, block)` after entry `after` among the entries at `off` (the caller checked
/// `count < limit`); entries above move up by one, `count` grows.
pub fn insert(blk: &mut [u8], off: usize, after: usize, hash: u32, block: u32) -> Option<()> {
    let (limit, count) = (u16_at(blk, off)?, u16_at(blk, off + 2)?);
    if count >= limit || after >= count {
        return None;
    }
    let at = off + (after + 1) * 8;
    let end = off + count * 8;
    blk.copy_within(at..end, at + 8);
    blk[at..at + 4].copy_from_slice(&hash.to_le_bytes());
    blk[at + 4..at + 8].copy_from_slice(&block.to_le_bytes());
    blk[off + 2..off + 4].copy_from_slice(&((count + 1) as u16).to_le_bytes());
    Some(())
}

/// The entries in use of a directory block (records below `end`): (inode, file type, name).
/// A broken record ends the walk (`None`).
pub fn live(blk: &[u8], end: usize) -> Option<Vec<(u32, u8, Vec<u8>)>> {
    let mut out = Vec::new();
    let mut o = 0usize;
    let limit = end.saturating_add(12).min(blk.len());
    while o + 8 <= end.min(blk.len()) {
        let ino = u32_at(blk, o)?;
        let rec = u16_at(blk, o + 4)?;
        let nl = *blk.get(o + 6)? as usize;
        if rec < 8 || o + rec > limit || (ino != 0 && 8 + nl > rec) {
            return None;
        }
        if ino != 0 {
            out.push((ino, *blk.get(o + 7)?, blk.get(o + 8..o + 8 + nl)?.to_vec()));
        }
        o += rec;
    }
    Some(out)
}

/// A directory block of `size` bytes whose records end at `end` (`size`, or `size - 12` before a
/// checksum tail, which stays zero here) holding `entries` packed from the start; the last record
/// reaches to `end`. `None` when they do not fit.
pub fn pack(entries: &[(u32, u8, &[u8])], end: usize, size: usize) -> Option<Vec<u8>> {
    let mut blk = alloc::vec![0u8; size];
    if entries.is_empty() {
        blk[4..6].copy_from_slice(&(end as u16).to_le_bytes());
        return (end >= 8 && end <= size).then_some(blk);
    }
    let mut o = 0usize;
    for (k, (ino, kind, name)) in entries.iter().enumerate() {
        let len = super::dirent::entry_len(name.len());
        if name.is_empty() || name.len() > 255 || o + len > end {
            return None;
        }
        let rec = if k + 1 == entries.len() { end - o } else { len };
        blk[o..o + 4].copy_from_slice(&ino.to_le_bytes());
        blk[o + 4..o + 6].copy_from_slice(&(rec as u16).to_le_bytes());
        blk[o + 6] = name.len() as u8;
        blk[o + 7] = *kind;
        blk[o + 8..o + 8 + name.len()].copy_from_slice(name);
        o += len;
    }
    Some(blk)
}

/// Where a full leaf splits: `sorted` are the hashes of its entries in ascending order with the
/// bytes each takes. The upper part starts at the returned index – near half the bytes, never
/// between two equal hashes (a range boundary is one hash). `None` when no such place exists.
pub fn split_at(sorted: &[(u32, usize)]) -> Option<usize> {
    let total: usize = sorted.iter().map(|e| e.1).sum();
    let mut half = 0usize;
    let mut mid = sorted.len();
    for (i, e) in sorted.iter().enumerate() {
        if half * 2 >= total {
            mid = i;
            break;
        }
        half += e.1;
    }
    let ok = |i: usize| i > 0 && i < sorted.len() && sorted[i - 1].0 != sorted[i].0;
    // nearest allowed boundary to the middle, below or above
    (0..sorted.len()).find_map(|d| [mid.checked_sub(d), mid.checked_add(d)].into_iter().flatten().find(|&i| ok(i)))
}

/// All `count` entries at `off` (checked with [`counts`]; `tail` bytes of checksum tail).
pub fn entries(blk: &[u8], off: usize, tail: usize) -> Option<Vec<(u32, u32)>> {
    let (_, count) = counts(blk, off, tail)?;
    (0..count).map(|i| entry(blk, off, i)).collect()
}

/// Writes `list` as the entries at `off` (count and entries; the limit stays, entry 0's hash is
/// not stored). `None` when they are more than the limit or none.
pub fn set_entries(blk: &mut [u8], off: usize, list: &[(u32, u32)]) -> Option<()> {
    let limit = u16_at(blk, off)?;
    if list.is_empty() || list.len() > limit || off + limit * 8 > blk.len() {
        return None;
    }
    blk[off + 2..off + 4].copy_from_slice(&(list.len() as u16).to_le_bytes());
    for (i, &(hash, block)) in list.iter().enumerate() {
        let at = off + i * 8;
        if i > 0 {
            blk[at..at + 4].copy_from_slice(&hash.to_le_bytes());
        }
        blk[at + 4..at + 8].copy_from_slice(&block.to_le_bytes());
    }
    blk[off + list.len() * 8..off + limit * 8].fill(0);
    Some(())
}

/// A new index block (`dx_node`) of `size` bytes with `list` as its entries and as many as fit
/// before a checksum tail of `tail` bytes as its limit.
pub fn node(size: usize, tail: usize, list: &[(u32, u32)]) -> Option<Vec<u8>> {
    let mut blk = alloc::vec![0u8; size];
    // the empty record over the whole block (65536: stored as 0 on 4-KiB-page machines)
    blk[4..6].copy_from_slice(&((size & 0xffff) as u16).to_le_bytes());
    let limit = size.checked_sub(8 + tail)? / 8;
    blk[8..10].copy_from_slice(&(limit as u16).to_le_bytes());
    set_entries(&mut blk, 8, list)?;
    Some(blk)
}
