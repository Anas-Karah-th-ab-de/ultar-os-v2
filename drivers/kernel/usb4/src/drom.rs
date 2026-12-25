//! What a device says about itself in words: maker and model from its DROM, a small memory every device router has.
//! They are shown to the person who is asked whether the device may have PCIe ([`crate::consent`]) and mean nothing beyond
//! that: whoever builds a device writes them.
//!
//! Layout (as Linux' `eeprom.c` describes it): checksum of the id, id, CRC32C of everything from byte 13 on, revision,
//! length; then entries of a length, an index with a kind, and data. Index 1 is the maker's name, 2 the model's.

use crate::chan::Cfg;
use crate::crc::crc32c;
use crate::error::Result;
use crate::ops;
use crate::regs::router;
use crate::route::Route;
use alloc::string::String;
use alloc::vec::Vec;

/// Where the checksummed part begins, and how much of it is read at most.
const DATA: usize = 13;
const MOST: usize = 1024;
/// Longest name kept (letters).
const NAME: usize = 48;

/// `n` dwords (at most 16) from dword `at` of the DROM.
fn dwords(c: &mut impl Cfg, route: Route, at: usize, n: usize) -> Result<Vec<u32>> {
    ops::run(
        c,
        route,
        router::OP_DROM_READ,
        (n as u32 & 0xf) << 15 | (at as u32) << 2,
    )?;
    ops::data(c, route, n)
}

/// Maker and model of the router at `route`, as it names them. `None`: it has no DROM that can be read.
pub fn name(c: &mut impl Cfg, route: Route) -> Option<String> {
    let bytes = |v: Vec<u32>| v.into_iter().flat_map(u32::to_le_bytes);
    let mut b: Vec<u8> = bytes(dwords(c, route, 0, 4).ok()?).collect();
    let len = DATA + (u16::from_le_bytes([b[14], b[15]]) & 0xfff) as usize;
    if len > DATA + MOST {
        return None;
    }
    while b.len() < len {
        let n = (len - b.len()).div_ceil(4).min(16);
        b.extend(bytes(dwords(c, route, b.len() / 4, n).ok()?));
    }
    words(b.get(..len)?)
}

/// The names in the whole DROM `b`.
fn words(b: &[u8]) -> Option<String> {
    let sum = u32::from_le_bytes(b.get(9..DATA)?.try_into().ok()?);
    if crc32c(b.get(DATA..)?) != sum {
        return None;
    }
    // revision 3 (USB4) has no vendor and model numbers in front of the entries
    let mut rest = b.get(if *b.get(DATA)? == 3 { 16 } else { 22 }..)?;
    let mut said = [None, None];
    while let [len, what, ..] = *rest {
        let entry = rest.get(..len as usize).filter(|e| e.len() >= 2)?;
        // bit 7: an adapter's entry; below bit 6 the index
        if let (0, i @ 1..=2) = (what >> 7, what & 0x3f) {
            said[i as usize - 1] = readable(&entry[2..]);
        }
        rest = &rest[len as usize..];
    }
    let all: Vec<String> = said.into_iter().flatten().collect();
    (!all.is_empty()).then(|| all.join(" "))
}

/// Text of a device: up to the first zero, printable letters only.
fn readable(b: &[u8]) -> Option<String> {
    let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    let text = core::str::from_utf8(&b[..end]).ok()?;
    let keep = |c: &char| c.is_alphanumeric() || " -_.,+&()/".contains(*c);
    let text: String = text.trim().chars().filter(keep).take(NAME).collect();
    (!text.is_empty()).then_some(text)
}

/// A DROM with these names (tests).
#[cfg(test)]
pub(crate) fn made(rev: u8, entries: &[(u8, &[u8])]) -> Vec<u8> {
    let mut body = vec![rev, 0, 0];
    body.resize(if rev == 3 { 3 } else { 9 }, 0);
    for (what, data) in entries {
        body.extend([data.len() as u8 + 2, *what]);
        body.extend(*data);
    }
    let len = (body.len() as u16).to_le_bytes();
    (body[1], body[2]) = (len[0], len[1]);
    let mut all = vec![0u8; 9];
    all.extend(crc32c(&body).to_le_bytes());
    all.extend(body);
    all
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn both_kinds_of_drom_name_maker_and_model() {
        let e: &[(u8, &[u8])] = &[
            (0x81, &[1, 2]),
            (1, b"Example Corp\0"),
            (2, b"Dock 14\0"),
            (9, &[0; 14]),
        ];
        assert_eq!(words(&made(1, e)).as_deref(), Some("Example Corp Dock 14"));
        assert_eq!(words(&made(3, e)).as_deref(), Some("Example Corp Dock 14"));
        assert_eq!(
            words(&made(3, &[(2, b"Only a model")])).as_deref(),
            Some("Only a model")
        );
    }

    #[test]
    fn a_name_is_a_few_letters_and_nothing_else() {
        // line breaks, control and direction characters would let a device write into the question itself
        let evil = "Dock\n\u{202e}\u{7}<b>allow</b> \u{0645}";
        assert_eq!(
            words(&made(3, &[(1, evil.as_bytes())])).as_deref(),
            Some("Dockballow/b \u{0645}")
        );
        assert_eq!(
            words(&made(3, &[(1, &[b'x'; 200])])).map(|n| n.len()),
            Some(NAME)
        );
        assert_eq!(words(&made(3, &[(1, &[0xff, 0xfe]), (2, b"\0")])), None);
    }

    #[test]
    fn a_broken_drom_names_nothing() {
        let good = made(3, &[(1, b"Example")]);
        for i in DATA..good.len() {
            let mut b = good.clone();
            b[i] ^= 0x10;
            assert_eq!(words(&b), None, "byte {i}");
        }
        (0..good.len()).for_each(|n| assert_eq!(words(&good[..n]), None, "{n} bytes"));
        // an empty memory: it names length 0, and the checksum of nothing is 0
        assert_eq!(words(&[0; DATA]), None);
        // entries that end nowhere: length 0, longer than what is there
        for e in [&[0u8, 1, 1, 1][..], &[9, 1, b'a']] {
            let mut b = made(3, &[]);
            b.extend(e);
            let sum = crc32c(&b[DATA..]).to_le_bytes();
            b[9..DATA].copy_from_slice(&sum);
            assert_eq!(words(&b), None);
        }
    }
}
