//! The attributes inside an EAP-TTLS tunnel (RFC 5281 §10): code, flags, length, perhaps a vendor,
//! data, filled up to four bytes.

const VENDOR: u8 = 0x80;
const MANDATORY: u8 = 0x40;
/// Microsoft's number: the attributes of MS-CHAP (RFC 2548).
pub const MICROSOFT: u32 = 311;

pub const USER_NAME: u32 = 1;
pub const USER_PASSWORD: u32 = 2;
/// With [`MICROSOFT`].
pub const MS_CHAP_ERROR: u32 = 2;
pub const MS_CHAP_CHALLENGE: u32 = 11;
pub const MS_CHAP2_RESPONSE: u32 = 25;
pub const MS_CHAP2_SUCCESS: u32 = 26;

/// Appends an attribute (`vendor` 0: none).
pub fn put(out: &mut Vec<u8>, vendor: u32, code: u32, data: &[u8]) {
    let head = if vendor == 0 { 8 } else { 12 };
    let len = head + data.len() as u32;
    let flags = MANDATORY | if vendor == 0 { 0 } else { VENDOR };
    out.extend_from_slice(&code.to_be_bytes());
    out.extend_from_slice(&(u32::from(flags) << 24 | len).to_be_bytes());
    if vendor != 0 {
        out.extend_from_slice(&vendor.to_be_bytes());
    }
    out.extend_from_slice(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

/// The data of the first attribute `code` of `vendor` in `all`.
pub fn find(mut all: &[u8], vendor: u32, code: u32) -> Option<&[u8]> {
    while let Some((head, _)) = all.split_first_chunk::<8>() {
        let word = |i: usize| u32::from_be_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
        let (flags, len) = (head[4], (word(4) & 0xff_ffff) as usize);
        let mut data = all.get(8..len)?;
        let mut whose = 0;
        if flags & VENDOR != 0 {
            let (v, rest) = data.split_first_chunk::<4>()?;
            (whose, data) = (u32::from_be_bytes(*v), rest);
        }
        if (whose, word(0)) == (vendor, code) {
            return Some(data);
        }
        all = all.get(len.next_multiple_of(4)..).unwrap_or_default();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_there_and_back() {
        let mut a = Vec::new();
        put(&mut a, 0, USER_NAME, b"mona");
        put(&mut a, MICROSOFT, MS_CHAP2_SUCCESS, b"\x07S=AB");
        put(&mut a, 0, USER_PASSWORD, b"");
        assert_eq!(
            a[..12],
            [0, 0, 0, 1, 0x40, 0, 0, 12, b'm', b'o', b'n', b'a']
        );
        assert_eq!(a.len() % 4, 0);
        assert_eq!(find(&a, 0, USER_NAME), Some(&b"mona"[..]));
        assert_eq!(
            find(&a, MICROSOFT, MS_CHAP2_SUCCESS),
            Some(&b"\x07S=AB"[..])
        );
        assert_eq!(find(&a, 0, USER_PASSWORD), Some(&b""[..]));
        assert_eq!(find(&a, 0, MS_CHAP2_SUCCESS), None, "another vendor");
    }

    #[test]
    fn lengths_that_lie() {
        for bad in [
            &[0, 0, 0, 1, 0x40, 0, 0, 7][..],
            &[0, 0, 0, 1, 0x40, 0, 0, 200, 1, 2],
            &[0, 0, 0, 1, 0xc0, 0, 0, 10, 0, 0],
            &[0, 0, 0, 1],
        ] {
            assert_eq!(find(bad, 0, 1), None, "{bad:?}");
        }
    }
}
