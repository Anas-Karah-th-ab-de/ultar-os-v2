//! Names on FAT and exFAT: what may be a name, the 8.3 short names of FAT and their aliases.

use crate::common::{Error, R};
use alloc::string::String;
use alloc::vec::Vec;

/// The name as UTF-16 when both formats can hold it: 1 to 255 units, no control character,
/// none of `" * / : < > ? \ |`, not ending in a dot or a space.
pub(crate) fn long(name: &str) -> R<Vec<u16>> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let bad = |c: char| (c as u32) < 0x20 || "\"*/:<>?\\|".contains(c);
    if units.is_empty()
        || units.len() > 255
        || name.chars().any(bad)
        || name.ends_with('.')
        || name.ends_with(' ')
    {
        return Err(Error::BadName);
    }
    Ok(units)
}

fn short_char(c: char) -> Option<u8> {
    match c {
        'A'..='Z' | '0'..='9' => Some(c as u8),
        '$' | '%' | '\'' | '-' | '_' | '@' | '~' | '`' | '!' | '(' | ')' | '{' | '}' | '^'
        | '#' | '&' => Some(c as u8),
        _ => None,
    }
}

/// The short name when `name` is one already (upper case 8.3): then no long name is written.
pub(crate) fn exact(name: &str) -> Option<[u8; 11]> {
    let (base, ext) = match name.rsplit_once('.') {
        Some((b, e)) => (b, e),
        None => (name, ""),
    };
    if base.is_empty() || base.len() > 8 || ext.len() > 3 || (name.contains('.') && ext.is_empty())
    {
        return None;
    }
    let mut out = [b' '; 11];
    for (i, c) in base.chars().enumerate() {
        out[i] = short_char(c)?;
    }
    for (i, c) in ext.chars().enumerate() {
        out[8 + i] = short_char(c)?;
    }
    Some(out)
}

/// A short name `BASE~N.EXT` for `name` that `taken` does not know.
pub(crate) fn alias(name: &str, taken: impl Fn(&[u8; 11]) -> bool) -> R<[u8; 11]> {
    let squeeze = |s: &str, n: usize| -> Vec<u8> {
        s.chars()
            .filter(|c| *c != ' ' && *c != '.')
            .map(|c| short_char(c.to_ascii_uppercase()).unwrap_or(b'_'))
            .take(n)
            .collect()
    };
    let trimmed = name.trim_start_matches('.');
    let (base, ext) = match trimmed.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() => (squeeze(b, 8), squeeze(e, 3)),
        _ => (squeeze(trimmed, 8), Vec::new()),
    };
    let base = if base.is_empty() {
        Vec::from(*b"_")
    } else {
        base
    };
    for n in 1..1_000_000u32 {
        let tail = alloc::format!("~{n}");
        let keep = base.len().min(8 - tail.len());
        let mut out = [b' '; 11];
        out[..keep].copy_from_slice(&base[..keep]);
        out[keep..keep + tail.len()].copy_from_slice(tail.as_bytes());
        out[8..8 + ext.len()].copy_from_slice(&ext);
        if !taken(&out) {
            return Ok(out);
        }
    }
    Err(Error::NoSpace)
}

/// The checksum of a short name that its long-name entries carry.
pub(crate) fn checksum(short: &[u8; 11]) -> u8 {
    short
        .iter()
        .fold(0u8, |s, b| s.rotate_right(1).wrapping_add(*b))
}

/// A short name as text (`NT` byte bits 3 and 4: base and extension in lower case).
pub(crate) fn short_text(short: &[u8], nt: u8) -> String {
    let lower = |s: &[u8], on: bool| -> String {
        s.iter()
            .map(|b| if *b == 0x05 { 0xE5 } else { *b })
            .map(|b| if on { b.to_ascii_lowercase() } else { b } as char)
            .collect::<String>()
            .trim_end()
            .into()
    };
    let base = lower(&short[..8], nt & 0x08 != 0);
    let ext = lower(&short[8..11], nt & 0x10 != 0);
    if ext.is_empty() {
        base
    } else {
        alloc::format!("{base}.{ext}")
    }
}

/// Whether two names are the same name on these volumes (case does not count, ASCII and the
/// simple case mapping of Unicode).
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.chars()
            .zip(b.chars())
            .all(|(x, y)| x == y || x.to_uppercase().eq(y.to_uppercase()))
        || a.to_uppercase() == b.to_uppercase()
}
