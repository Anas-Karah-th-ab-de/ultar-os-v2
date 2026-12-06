//! The ChaCha20 block function (RFC 8439 §2.3).
//!
//! The generator uses words 12/13 as one 64-bit block counter and words 14/15 (the rest of the
//! nonce) as zero: every key is used once per counter value, and the key changes after every
//! request ([`crate::drbg`]). [`block_raw`] takes all four words, so that the RFC's own test
//! vectors with a 32-bit counter and a 96-bit nonce can be checked.

/// One ChaCha20 block with `tail` as state words 12..16 (RFC 8439: counter, nonce).
pub fn block_raw(key: &[u8; 32], tail: [u32; 4], out: &mut [u8; 64]) {
    let mut s = [0u32; 16];
    s[0] = 0x61707865;
    s[1] = 0x3320646e;
    s[2] = 0x79622d32;
    s[3] = 0x6b206574;
    for (i, c) in key.chunks_exact(4).enumerate() {
        s[4 + i] = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
    }
    s[12..16].copy_from_slice(&tail);
    let init = s;
    let qr = |s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize| {
        s[a] = s[a].wrapping_add(s[b]);
        s[d] = (s[d] ^ s[a]).rotate_left(16);
        s[c] = s[c].wrapping_add(s[d]);
        s[b] = (s[b] ^ s[c]).rotate_left(12);
        s[a] = s[a].wrapping_add(s[b]);
        s[d] = (s[d] ^ s[a]).rotate_left(8);
        s[c] = s[c].wrapping_add(s[d]);
        s[b] = (s[b] ^ s[c]).rotate_left(7);
    };
    for _ in 0..10 {
        qr(&mut s, 0, 4, 8, 12);
        qr(&mut s, 1, 5, 9, 13);
        qr(&mut s, 2, 6, 10, 14);
        qr(&mut s, 3, 7, 11, 15);
        qr(&mut s, 0, 5, 10, 15);
        qr(&mut s, 1, 6, 11, 12);
        qr(&mut s, 2, 7, 8, 13);
        qr(&mut s, 3, 4, 9, 14);
    }
    for (i, v) in s.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.wrapping_add(init[i]).to_le_bytes());
    }
}

/// One ChaCha20 block of the generator: 64-bit block counter, nonce 0.
pub fn block(key: &[u8; 32], counter: u64, out: &mut [u8; 64]) {
    block_raw(key, [counter as u32, (counter >> 32) as u32, 0, 0], out);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn rfc_8439_section_2_3_2() {
        // key 00..1f, counter 1, nonce 00:00:00:09:00:00:00:4a:00:00:00:00
        let key: [u8; 32] = core::array::from_fn(|i| i as u8);
        let mut out = [0u8; 64];
        block_raw(&key, [1, 0x0900_0000, 0x4a00_0000, 0], &mut out);
        assert_eq!(hex(&out), "10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4ed2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e");
    }

    #[test]
    fn rfc_8439_appendix_a1_vector_1() {
        // key 0, counter 0, nonce 0: the layout of the generator gives the same block
        let mut out = [0u8; 64];
        block(&[0; 32], 0, &mut out);
        assert_eq!(hex(&out), "76b8e0ada0f13d90405d6ae55386bd28bdd219b8a08ded1aa836efcc8b770dc7da41597c5157488d7724e03fb8d84a376a43b8f41518a11cc387b669b2ee6586");
    }

    #[test]
    fn the_64_bit_counter_carries_into_word_13() {
        // reference: Python `cryptography` ChaCha20 with the 16-byte counter||nonce 05000000 01000000 0..0
        let key: [u8; 32] = core::array::from_fn(|i| i as u8);
        let mut out = [0u8; 64];
        block(&key, (1 << 32) + 5, &mut out);
        assert_eq!(hex(&out), "95236a13dedf0cccdce8b09346caeb6f3e3f2b635fcffbef0d6fc1b364d9a23ae9d4346a9dea8a10ad29e81b7bb7a5de6b480b9480eebe39ab03e4e6fdc93b0a");
    }
}
