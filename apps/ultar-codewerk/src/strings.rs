//! Printable strings in a program's bytes, read without running it – the oldest step of
//! studying a foreign binary: hard-coded paths, URLs, registry keys, SQL, messages and format
//! strings often tell more about what a program does than its code.
//!
//! Both one-byte (ASCII/Latin-1) and little-endian UTF-16 runs are found, since Windows holds
//! much of its text as UTF-16. Everything is bounded: a shortest length, a longest kept string,
//! and a cap on how many are returned.

/// Shortest run kept (shorter ones are mostly noise).
pub const MIN_LEN: usize = 5;
/// Longest string kept, in characters.
const MAX_LEN: usize = 200;

/// How a string was stored.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// One byte per character.
    Ascii,
    /// Little-endian UTF-16.
    Utf16,
}

/// A string found in the bytes.
#[derive(Clone, Debug)]
pub struct Found {
    pub kind: Kind,
    pub text: String,
}

fn printable(c: u32) -> bool {
    // space to ~, plus the Latin-1 range above the C1 controls (covers accented text)
    (0x20..0x7f).contains(&c) || (0xa0..=0xff).contains(&c)
}

fn push(out: &mut Vec<Found>, kind: Kind, run: &str, cap: usize) -> bool {
    if run.chars().count() >= MIN_LEN {
        out.push(Found {
            kind,
            text: run.chars().take(MAX_LEN).collect(),
        });
    }
    out.len() < cap
}

/// The ASCII/Latin-1 and UTF-16LE strings in `bytes`, in the order they appear, at most `cap`
/// of each kind. Scanning stops once `cap` of a kind is reached.
pub fn scan(bytes: &[u8], cap: usize) -> Vec<Found> {
    let mut out = Vec::new();
    // one byte per character
    let mut run = String::new();
    for &b in bytes {
        if printable(u32::from(b)) {
            run.push(b as char);
        } else {
            if !push(&mut out, Kind::Ascii, &run, cap) {
                break;
            }
            run.clear();
        }
    }
    push(&mut out, Kind::Ascii, &run, cap);

    // UTF-16LE: a printable low byte with a zero (or Latin-1) high byte
    let mut wide = String::new();
    let start = out.len();
    for pair in bytes.chunks_exact(2) {
        let c = u16::from_le_bytes([pair[0], pair[1]]) as u32;
        if printable(c) {
            wide.push(char::from_u32(c).unwrap_or('?'));
        } else {
            if !push(&mut out, Kind::Utf16, &wide, start + cap) {
                break;
            }
            wide.clear();
        }
    }
    push(&mut out, Kind::Utf16, &wide, start + cap);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_ascii_and_utf16_and_skips_short_runs() {
        let mut b = b"ab\x00https://example.com/path\x00xy".to_vec();
        // "Setup" as UTF-16LE
        for c in "Setup".chars() {
            b.push(c as u8);
            b.push(0);
        }
        b.push(0);
        let got = scan(&b, 100);
        assert!(got
            .iter()
            .any(|f| f.kind == Kind::Ascii && f.text == "https://example.com/path"));
        assert!(got
            .iter()
            .any(|f| f.kind == Kind::Utf16 && f.text == "Setup"));
        // "ab" and "xy" are shorter than MIN_LEN
        assert!(!got.iter().any(|f| f.text == "ab" || f.text == "xy"));
    }

    #[test]
    fn the_cap_holds() {
        let many = vec![b'A'; 10_000];
        let mut b = Vec::new();
        for _ in 0..50 {
            b.extend_from_slice(&many);
            b.push(0);
        }
        assert!(scan(&b, 8).len() <= 16);
    }
}
