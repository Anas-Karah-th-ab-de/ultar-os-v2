//! Hexadecimal text (keys, root hash, salt) without allocation in the decoder.

#[cfg(feature = "alloc")]
use alloc::string::String;

fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Decodes `text` into `out`; `false` unless `text` is exactly `2 * out.len()` hex digits.
pub fn decode_into(text: &str, out: &mut [u8]) -> bool {
    let b = text.as_bytes();
    if b.len() != out.len() * 2 {
        return false;
    }
    for (i, pair) in b.chunks(2).enumerate() {
        match (nibble(pair[0]), nibble(pair[1])) {
            (Some(h), Some(l)) => out[i] = h << 4 | l,
            _ => return false,
        }
    }
    true
}

/// Lower-case hex of `bytes`.
#[cfg(feature = "alloc")]
pub fn encode(bytes: &[u8]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(D[usize::from(b >> 4)] as char);
        s.push(D[usize::from(b & 15)] as char);
    }
    s
}
