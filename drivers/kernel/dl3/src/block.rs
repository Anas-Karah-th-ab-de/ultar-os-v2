// SPDX-License-Identifier: GPL-2.0-only
//! AES-128: one block, and CMAC (RFC 4493).

use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};

/// A key prepared for encryption.
pub struct Aes(aes::Aes128);

impl Aes {
    /// Prepare `key`.
    pub fn new(key: &[u8; 16]) -> Self {
        Self(aes::Aes128::new(GenericArray::from_slice(key)))
    }

    /// Encrypt one block.
    pub fn encrypt(&self, block: &[u8; 16]) -> [u8; 16] {
        let mut b = GenericArray::clone_from_slice(block);
        self.0.encrypt_block(&mut b);
        b.into()
    }
}

/// Double in GF(2^128) (the subkey step of CMAC).
fn double(b: &[u8; 16]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for i in 0..16 {
        out[i] = (b[i] << 1) | if i < 15 { b[i + 1] >> 7 } else { 0 };
    }
    if b[0] & 0x80 != 0 {
        out[15] ^= 0x87;
    }
    out
}

/// AES-CMAC of the parts in order.
pub fn cmac_parts(key: &[u8; 16], parts: &[&[u8]]) -> [u8; 16] {
    let aes = Aes::new(key);
    let k1 = double(&aes.encrypt(&[0; 16]));
    let k2 = double(&k1);
    let total: usize = parts.iter().map(|p| p.len()).sum();
    let mut x = [0u8; 16];
    let mut block = [0u8; 16];
    let (mut fill, mut seen) = (0usize, 0usize);
    for &byte in parts.iter().flat_map(|p| p.iter()) {
        // a full block is only encrypted once another byte follows: the last one is special
        if fill == 16 {
            for i in 0..16 {
                x[i] ^= block[i];
            }
            x = aes.encrypt(&x);
            fill = 0;
        }
        block[fill] = byte;
        fill += 1;
        seen += 1;
    }
    debug_assert_eq!(seen, total);
    let last = if fill == 16 {
        core::array::from_fn(|i| block[i] ^ k1[i])
    } else {
        let mut padded = [0u8; 16];
        padded[..fill].copy_from_slice(&block[..fill]);
        padded[fill] = 0x80;
        core::array::from_fn::<u8, 16, _>(|i| padded[i] ^ k2[i])
    };
    for i in 0..16 {
        x[i] ^= last[i];
    }
    aes.encrypt(&x)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 16] = [
        0x2b, 0x7e, 0x15, 0x16, 0x28, 0xae, 0xd2, 0xa6, 0xab, 0xf7, 0x15, 0x88, 0x09, 0xcf, 0x4f,
        0x3c,
    ];
    const MSG: [u8; 16] = [
        0x6b, 0xc1, 0xbe, 0xe2, 0x2e, 0x40, 0x9f, 0x96, 0xe9, 0x3d, 0x7e, 0x11, 0x73, 0x93, 0x17,
        0x2a,
    ];

    #[test]
    fn one_block_of_fips_197() {
        assert_eq!(
            Aes::new(&KEY).encrypt(&MSG),
            [
                0x3a, 0xd7, 0x7b, 0xb4, 0x0d, 0x7a, 0x36, 0x60, 0xa8, 0x9e, 0xca, 0xf3, 0x24, 0x66,
                0xef, 0x97
            ]
        );
    }

    #[test]
    fn cmac_of_rfc_4493() {
        assert_eq!(
            cmac_parts(&KEY, &[]),
            [
                0xbb, 0x1d, 0x69, 0x29, 0xe9, 0x59, 0x37, 0x28, 0x7f, 0xa3, 0x7d, 0x12, 0x9b, 0x75,
                0x67, 0x46
            ]
        );
        assert_eq!(
            cmac_parts(&KEY, &[&MSG[..5], &MSG[5..]]),
            [
                0x07, 0x0a, 0x16, 0xb4, 0x6b, 0x4d, 0x41, 0x44, 0xf7, 0x9b, 0xdd, 0x9d, 0xd0, 0x4a,
                0x28, 0x7c
            ]
        );
        // 40 bytes (RFC 4493 example 3)
        let more: [u8; 24] = [
            0xae, 0x2d, 0x8a, 0x57, 0x1e, 0x03, 0xac, 0x9c, 0x9e, 0xb7, 0x6f, 0xac, 0x45, 0xaf,
            0x8e, 0x51, 0x30, 0xc8, 0x1c, 0x46, 0xa3, 0x5c, 0xe4, 0x11,
        ];
        assert_eq!(
            cmac_parts(&KEY, &[&MSG, &more]),
            [
                0xdf, 0xa6, 0x67, 0x47, 0xde, 0x9a, 0xe6, 0x30, 0x30, 0xca, 0x32, 0x61, 0x14, 0x97,
                0xc8, 0x27
            ]
        );
    }
}
