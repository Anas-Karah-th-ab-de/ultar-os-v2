//! CRC32C (Castagnoli), the checksum at the end of every control packet.
//!
//! Reflected polynomial 0x82F63B78, start value all ones, result inverted. The packet carries it
//! as a big-endian dword after the packet's own (big-endian) dwords.

/// The reflected Castagnoli polynomial.
const POLY: u32 = 0x82F6_3B78;

/// Table for one byte at a time, built at compile time.
const TABLE: [u32; 256] = table();

const fn table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { (c >> 1) ^ POLY } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

/// CRC32C of `data`.
pub fn crc32c(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c = TABLE[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    !c
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn check_value() {
        // the standard check value of CRC-32C
        assert_eq!(crc32c(b"123456789"), 0xE306_9283);
        assert_eq!(crc32c(b""), 0);
    }

    #[test]
    fn known_vector_32_zero_bytes() {
        // RFC 3720 (iSCSI) B.4: 32 bytes of zeroes
        assert_eq!(crc32c(&[0u8; 32]), 0x8A91_36AA);
        assert_eq!(crc32c(&[0xffu8; 32]), 0x62A8_AB43);
    }
}
