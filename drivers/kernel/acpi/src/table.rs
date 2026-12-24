//! The header every ACPI table starts with (ACPI 6.5 §5.2.6).

/// Bytes of the header.
pub const HEADER: usize = 36;
/// Largest table read (the DSDT of a laptop has some hundred KiB).
pub const MOST: usize = 4 << 20;

/// A table whose length fits its bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Table<'a> {
    /// Four letters: `DSDT`, `SSDT`, `HEST` …
    pub signature: [u8; 4],
    /// Revision of its format.
    pub revision: u8,
    /// The maker's name for it (six letters and eight letters).
    pub oem: ([u8; 6], [u8; 8]),
    /// The bytes add up to 0 as they should.
    pub sound: bool,
    /// Everything after the header.
    pub body: &'a [u8],
}

/// The length a table names for itself (from its first eight bytes), if it can be one.
pub fn length(first: &[u8]) -> Option<usize> {
    let len = u32::from_le_bytes(first.get(4..8)?.try_into().ok()?) as usize;
    (HEADER..=MOST).contains(&len).then_some(len)
}

/// The table in `bytes` (which may be longer than it).
pub fn read(bytes: &[u8]) -> Option<Table<'_>> {
    let t = bytes.get(..length(bytes)?)?;
    Some(Table {
        signature: t.get(..4)?.try_into().ok()?,
        revision: *t.get(8)?,
        oem: (t.get(10..16)?.try_into().ok()?, t.get(16..24)?.try_into().ok()?),
        sound: t.iter().fold(0u8, |s, b| s.wrapping_add(*b)) == 0,
        body: t.get(HEADER..)?,
    })
}

/// Printable letters of a name in a table; everything else (padding) is left out.
pub fn letters(name: &[u8]) -> alloc::string::String {
    name.iter().filter(|b| b.is_ascii_graphic()).map(|b| *b as char).collect()
}

/// A table with header and checksum around `body` (tests, here and in the kernel's crates).
#[cfg(test)]
pub fn build(signature: &[u8; 4], body: &[u8]) -> std::vec::Vec<u8> {
    let mut t = std::vec::Vec::new();
    t.extend_from_slice(signature);
    t.extend_from_slice(&((HEADER + body.len()) as u32).to_le_bytes());
    t.extend_from_slice(&[2, 0]);
    t.extend_from_slice(b"KMCODEULTARTST");
    t.extend_from_slice(&[0; 12]);
    t.extend_from_slice(body);
    let sum = t.iter().fold(0u8, |s, b| s.wrapping_add(*b));
    t[9] = 0u8.wrapping_sub(sum);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_read_with_its_checksum() {
        let mut b = build(b"HEST", &[1, 2, 3]);
        let t = read(&b).unwrap();
        assert_eq!((&t.signature, t.sound, t.body), (b"HEST", true, &[1u8, 2, 3][..]));
        assert_eq!(letters(&t.oem.0), "KMCODE");
        b[37] ^= 1;
        assert!(!read(&b).unwrap().sound);
    }

    #[test]
    fn a_length_that_does_not_fit_is_no_table() {
        let b = build(b"SSDT", &[0; 64]);
        assert!(read(&b[..90]).is_none());
        for len in [0u32, 35, u32::MAX] {
            let mut c = b.clone();
            c[4..8].copy_from_slice(&len.to_le_bytes());
            assert!(read(&c).is_none(), "{len}");
        }
        assert!(read(&[]).is_none() && read(&b[..7]).is_none());
    }
}
