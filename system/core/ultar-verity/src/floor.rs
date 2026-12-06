//! The updater's rollback floor, read by the kernel at start: `<state_dir>/state/rollback.a` and
//! `.b`, each `<decimal> <sha256 hex of the decimal>\n` (`ultar-update` `monotonic.rs`, the same
//! format as `ultar-secure` `counter.rs`). The larger valid copy counts; both copies missing = 0
//! (first start); copies present but none valid = error (the start refuses instead of assuming 0).
//!
//! The updater raises the floor when it confirms a release (`commit`), not when it installs one,
//! so the slot a trial falls back to is never below it.

use crate::hex;

/// Both copies present, none valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Corrupt;

/// The value of one copy, if it is valid (only the canonical spelling).
pub fn decode(bytes: &[u8]) -> Option<u64> {
    let text = core::str::from_utf8(bytes).ok()?;
    let line = text.strip_suffix('\n')?;
    let (number, digest) = line.split_once(' ')?;
    if number.is_empty()
        || !number.bytes().all(|b| b.is_ascii_digit())
        || (number.len() > 1 && number.starts_with('0'))
    {
        return None;
    }
    let value: u64 = number.parse().ok()?;
    let want = hex::encode(&crate::digest(&[], number.as_bytes()));
    (digest == want).then_some(value)
}

/// The floor from the two copies (`None` = file missing).
pub fn read(a: Option<&[u8]>, b: Option<&[u8]>) -> Result<u64, Corrupt> {
    let (va, vb) = (a.map(decode), b.map(decode));
    match (va, vb) {
        (Some(Some(x)), Some(Some(y))) => Ok(x.max(y)),
        (Some(Some(x)), _) | (_, Some(Some(x))) => Ok(x),
        (None, None) => Ok(0),
        _ => Err(Corrupt),
    }
}
