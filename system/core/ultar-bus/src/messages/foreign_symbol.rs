//! The symbol of an app from another system as raw pixels, beside the picture the app brought
//! (`<icons>/<id>.png` → `<id>.pix`): the service that installs it decodes the picture once, the
//! surfaces of the system read only these bounded bytes and never decode a foreign file.

/// Ending of the file.
pub const EXTENSION: &str = "pix";
/// Longest edge of a symbol in pixels.
pub const MAX_EDGE: u16 = 128;

const MAGIC: &[u8; 4] = b"UPIX";
const HEAD: usize = 8;

/// Most bytes such a file has.
pub const MAX_BYTES: usize = HEAD + MAX_EDGE as usize * MAX_EDGE as usize * 4;

/// The file of `width` × `height` pixels (straight-alpha RGBA, rows top to bottom); `None`
/// when a size is 0 or too large or the length of `rgba` does not match.
pub fn encode(width: u16, height: u16, rgba: &[u8]) -> Option<Vec<u8>> {
    let fits = |edge: u16| (1..=MAX_EDGE).contains(&edge);
    let len = usize::from(width) * usize::from(height) * 4;
    if !fits(width) || !fits(height) || rgba.len() != len {
        return None;
    }
    let mut out = Vec::with_capacity(HEAD + len);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(rgba);
    Some(out)
}

/// Width, height and pixels of such a file; `None` for anything else.
pub fn decode(file: &[u8]) -> Option<(u16, u16, &[u8])> {
    let (head, rgba) = file.split_at_checked(HEAD)?;
    let edge = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
    let (width, height) = (edge(4), edge(6));
    let fits = |edge: u16| (1..=MAX_EDGE).contains(&edge);
    let whole = rgba.len() == usize::from(width) * usize::from(height) * 4;
    (head.starts_with(MAGIC) && fits(width) && fits(height) && whole)
        .then_some((width, height, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_symbol_round_trips_and_anything_else_is_refused() {
        let file = encode(2, 1, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        assert_eq!(decode(&file), Some((2, 1, &[1, 2, 3, 4, 5, 6, 7, 8][..])));
        assert!(encode(2, 1, &[0; 7]).is_none() && encode(0, 1, &[]).is_none());
        assert!(encode(MAX_EDGE + 1, 1, &[0; 516]).is_none());
        assert!(decode(b"UPIX").is_none() && decode(&file[..15]).is_none());
        let mut other = file.clone();
        other[0] = b'V';
        assert!(decode(&other).is_none());
        // a size that promises more than there is
        let mut large = file;
        large[5] = 1;
        assert!(decode(&large).is_none());
    }
}
