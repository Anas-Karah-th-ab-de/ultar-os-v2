//! A disk image as a fuzz input: patches over a base volume or over zeros.
//!
//! ```text
//! [0]     flags: bit 0 = start from the target's base volume (else zeros); higher bits: the target's
//! [1..5]  size in 512-byte sectors (u32 LE; 0 = the base's size), at most the target's limit
//! then    patches up to the end: offset (u32 LE, modulo the size), length (u16 LE), bytes
//! ```
//!
//! A cut-off last patch writes what is there. [`encode`] makes the input that gives an image.

/// Bytes of a sector.
pub const SECTOR: usize = 512;

/// The flag that starts from the base volume.
pub const BASE: u8 = 1;

/// A decoded image and the flags of its input.
pub struct Image {
    /// The volume.
    pub bytes: Vec<u8>,
    /// The first byte of the input.
    pub flags: u8,
}

fn le32(b: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?))
}

/// The image `data` describes; `base` is the target's valid volume, `max` its largest size (bytes).
pub fn decode(data: &[u8], base: &[u8], max: usize) -> Image {
    let flags = data.first().copied().unwrap_or(0);
    let sectors = le32(data.get(1..).unwrap_or_default()).unwrap_or(0) as usize;
    let size = if sectors == 0 {
        base.len()
    } else {
        sectors.saturating_mul(SECTOR)
    }
    .clamp(SECTOR, max);
    let mut bytes = vec![0u8; size];
    if flags & BASE != 0 {
        let n = base.len().min(size);
        bytes[..n].copy_from_slice(&base[..n]);
    }
    let mut rest = data.get(5..).unwrap_or_default();
    while rest.len() >= 6 {
        let at = le32(rest).unwrap_or(0) as usize % size;
        let len = usize::from(u16::from_le_bytes([rest[4], rest[5]]));
        let patch = &rest[6..6 + len.min(rest.len() - 6)];
        let n = patch.len().min(size - at);
        bytes[at..at + n].copy_from_slice(&patch[..n]);
        rest = &rest[6 + patch.len()..];
    }
    Image { bytes, flags }
}

/// The input for `image` from zeros (the non-zero runs as patches), with `flags` (bit 0 cleared).
pub fn encode(flags: u8, image: &[u8]) -> Vec<u8> {
    let mut out = vec![flags & !BASE];
    out.extend_from_slice(&((image.len() / SECTOR) as u32).to_le_bytes());
    let mut at = 0;
    while at < image.len() {
        if image[at] == 0 {
            at += 1;
            continue;
        }
        // a run ends at 32 zero bytes in a row, or at the largest patch
        let mut end = at;
        let mut zeros = 0;
        while end < image.len() && end - at < usize::from(u16::MAX) && zeros < 32 {
            zeros = if image[end] == 0 { zeros + 1 } else { 0 };
            end += 1;
        }
        let end = end - zeros;
        out.extend_from_slice(&(at as u32).to_le_bytes());
        out.extend_from_slice(&((end - at) as u16).to_le_bytes());
        out.extend_from_slice(&image[at..end]);
        at = end;
    }
    out
}

/// The input that changes nothing of the base volume: `flags` with bit 0 set, the base's size.
pub fn unchanged(flags: u8) -> Vec<u8> {
    vec![flags | BASE, 0, 0, 0, 0]
}

/// Reads `buf.len()` bytes at `offset` of `image`; `false` past the end.
pub fn read_at(image: &[u8], offset: u64, buf: &mut [u8]) -> bool {
    let Ok(start) = usize::try_from(offset) else {
        return false;
    };
    match start
        .checked_add(buf.len())
        .and_then(|end| image.get(start..end))
    {
        Some(bytes) => {
            buf.copy_from_slice(bytes);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_then_decode_gives_the_image() {
        let mut image = vec![0u8; 8 * SECTOR];
        image[3] = 7;
        image[600..700].fill(0xAB);
        image[4000] = 1;
        let back = decode(&encode(6, &image), &[], 1 << 20);
        assert_eq!(back.bytes, image);
        assert_eq!(back.flags, 6);
    }

    #[test]
    fn patches_over_the_base_and_cut_inputs() {
        let base = vec![9u8; 2 * SECTOR];
        let mut input = unchanged(0);
        input.extend_from_slice(&(1030u32).to_le_bytes()); // 1030 % 1024 = 6
        input.extend_from_slice(&3u16.to_le_bytes());
        input.extend_from_slice(&[1, 2]); // cut short
        let img = decode(&input, &base, 1 << 20);
        assert_eq!(img.bytes.len(), 1024);
        assert_eq!(&img.bytes[5..9], &[9, 1, 2, 9]);
        assert_eq!(decode(&[], &base, 1 << 20).bytes, vec![0u8; 1024]);
    }
}
