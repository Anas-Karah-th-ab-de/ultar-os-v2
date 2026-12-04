// SPDX-License-Identifier: GPL-2.0-only
//! Key derivations and verifiers of HDCP 2.2 as the dock uses them.
//!
//! `km` (16 bytes, ours, random) is the master key, sent to the dock under its public key.
//! `kd` (32 bytes) proves both ends hold `km`: H', L' and V are HMACs under it. `ks` (16 bytes,
//! ours, random) is the session key, delivered masked with a third derived key.

use crate::block::Aes;
use crate::hash::hmac;

/// `dkey_n = AES(km with its low 8 bytes XOR rn, rtx || (rrx with its last byte XOR n))`.
fn dkey(km: &[u8; 16], rn: &[u8; 8], rtx: &[u8; 8], rrx: &[u8; 8], n: u8) -> [u8; 16] {
    let mut iv = [0u8; 16];
    iv[..8].copy_from_slice(rtx);
    iv[8..].copy_from_slice(rrx);
    iv[15] ^= n;
    let mut key = *km;
    for i in 0..8 {
        key[8 + i] ^= rn[i];
    }
    Aes::new(&key).encrypt(&iv)
}

/// `kd = dkey_0 || dkey_1` (with `rn` = 0).
pub fn kd(km: &[u8; 16], rtx: &[u8; 8], rrx: &[u8; 8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[..16].copy_from_slice(&dkey(km, &[0; 8], rtx, rrx, 0));
    out[16..].copy_from_slice(&dkey(km, &[0; 8], rtx, rrx, 1));
    out
}

/// `H' = HMAC(kd, rtx with its last byte XOR repeater)`.
pub fn h(kd: &[u8; 32], rtx: &[u8; 8], repeater: bool) -> [u8; 32] {
    let mut msg = *rtx;
    msg[7] ^= u8::from(repeater);
    hmac(kd, &msg)
}

/// `L' = HMAC(kd with its last 8 bytes XOR rrx, rn)`.
pub fn l(kd: &[u8; 32], rrx: &[u8; 8], rn: &[u8; 8]) -> [u8; 32] {
    let mut key = *kd;
    for i in 0..8 {
        key[24 + i] ^= rrx[i];
    }
    hmac(&key, rn)
}

/// `V = HMAC(kd, receiver id list)`: the first half is what the dock sends, the second half is
/// what it wants back.
pub fn v(kd: &[u8; 32], list: &[u8]) -> [u8; 32] {
    hmac(kd, list)
}

/// The session key as it travels: `ks XOR (dkey_2 with its low 8 bytes XOR rrx)`.
pub fn masked_ks(
    km: &[u8; 16],
    rtx: &[u8; 8],
    rrx: &[u8; 8],
    rn: &[u8; 8],
    ks: &[u8; 16],
) -> [u8; 16] {
    let mut mask = dkey(km, rn, rtx, rrx, 2);
    for i in 0..8 {
        mask[8 + i] ^= rrx[i];
    }
    core::array::from_fn(|i| ks[i] ^ mask[i])
}

/// What the vendor XORs onto the session key to get the key of the sealed control channel.
const CONTROL_WHITEN: [u8; 16] = [
    0x26, 0xab, 0xee, 0x38, 0x93, 0xd0, 0xc4, 0x32, 0x61, 0x43, 0xa4, 0xbf, 0x5b, 0x45, 0xd6, 0xec,
];

/// The key of the sealed control channel (cipher and tag) for session key `ks`.
pub fn control_key(ks: &[u8; 16]) -> [u8; 16] {
    core::array::from_fn(|i| ks[i] ^ CONTROL_WHITEN[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    // Known answers from an independent computation (Python, `cryptography` and `hmac`) of the
    // same formulas; whether the formulas are the dock's is shown on the device (H', L' verify).
    const KM: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    const RTX: [u8; 8] = [0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17];
    const RRX: [u8; 8] = [0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27];
    const RN: [u8; 8] = [0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37];

    fn hex(b: &[u8]) -> alloc::string::String {
        b.iter().map(|x| alloc::format!("{x:02x}")).collect()
    }

    #[test]
    fn derivations_match_the_known_answers() {
        let kd = kd(&KM, &RTX, &RRX);
        assert_eq!(
            hex(&kd),
            "cec31e24c7f0eda7a15eda91a0f849627c6830bdf48e9aef88e1812169a06a81"
        );
        assert_eq!(
            hex(&h(&kd, &RTX, true)),
            "33fba6133ff053b0c47eb25a5c1b4d921256d21636e8138e0a9dbdfe60ff75f1"
        );
        assert_eq!(
            hex(&l(&kd, &RRX, &RN)),
            "89b7841305e2fe680cf1063720e78f3514ca6838ab5d967a5526f546d0e4d01f"
        );
        assert_eq!(
            hex(&masked_ks(&KM, &RTX, &RRX, &RN, &[0x55; 16])),
            "01d44bea8031c298dc042e640a87a1ba"
        );
    }
}
