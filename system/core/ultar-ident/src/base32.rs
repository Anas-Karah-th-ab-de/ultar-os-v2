//! Crockford base32: digits and capitals without I, L, O and U; reading is lenient.

/// The 32 symbols in value order.
pub const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Symbol of a value below 32.
pub fn symbol(value: u8) -> char {
    char::from(ALPHABET[usize::from(value & 31)])
}

/// Value of a symbol; lower case is accepted, `I`/`L` read as 1 and `O` as 0.
pub fn value(symbol: char) -> Option<u8> {
    let c = match symbol.to_ascii_uppercase() {
        'I' | 'L' => '1',
        'O' => '0',
        c => c,
    };
    ALPHABET
        .iter()
        .position(|&a| char::from(a) == c)
        .map(|p| p as u8)
}

/// The first `count` 5-bit groups of `bytes`, most significant bit first.
pub fn groups(bytes: &[u8], count: usize) -> Vec<u8> {
    (0..count)
        .map(|i| {
            let bit = i * 5;
            let word =
                u16::from(bytes[bit / 8]) << 8 | u16::from(*bytes.get(bit / 8 + 1).unwrap_or(&0));
            ((word >> (11 - bit % 8)) & 31) as u8
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_symbol_round_trips() {
        for v in 0..32 {
            assert_eq!(value(symbol(v)), Some(v));
            assert_eq!(value(symbol(v).to_ascii_lowercase()), Some(v));
        }
        assert_eq!(value('I'), Some(1));
        assert_eq!(value('o'), Some(0));
        assert_eq!(value('U'), None);
    }

    #[test]
    fn groups_take_bits_in_order() {
        assert_eq!(groups(&[0b1000_0100, 0b0010_0000], 3), vec![16, 16, 16]);
        assert_eq!(groups(&[0xff; 8], 12), vec![31; 12]);
    }
}
