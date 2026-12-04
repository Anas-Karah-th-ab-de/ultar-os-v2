// SPDX-License-Identifier: GPL-2.0-only
//! The sealed control channel: every message after the key exchange is encrypted in counter
//! mode and carries a 16-byte tag (encrypt, then tag).
//!
//! A sealed frame: the clear 16-byte header (type 4, sub 0x24 out / 0x45 in, a per-message
//! `aux` word, and `seq` = the block counter of its first block), the ciphertext, the tag.
//! Counter block: the 8-byte start value, four zero bytes, the block number big endian. Tag:
//! CMAC over the start value with the top bit of its first byte turned, the block number as
//! 64 bits big endian, and the ciphertext. What the dock sends is counted from start values
//! that differ from ours in one bit (and in another for the second connector).

use crate::block::{cmac_parts, Aes};
use alloc::vec::Vec;

/// `sub` of sealed frames, host to dock and dock to host.
pub const SUB_OUT: u16 = 0x24;
pub const SUB_IN: u16 = 0x45;

fn crypt(key: &[u8; 16], riv: &[u8; 8], seq: u32, data: &mut [u8]) {
    let aes = Aes::new(key);
    for (i, chunk) in data.chunks_mut(16).enumerate() {
        let mut block = [0u8; 16];
        block[..8].copy_from_slice(riv);
        block[12..].copy_from_slice(&seq.wrapping_add(i as u32).to_be_bytes());
        for (d, k) in chunk.iter_mut().zip(aes.encrypt(&block)) {
            *d ^= k;
        }
    }
}

fn tag(key: &[u8; 16], riv: &[u8; 8], seq: u32, ciphertext: &[u8]) -> [u8; 16] {
    let mut nonce = *riv;
    nonce[0] ^= 0x80;
    cmac_parts(key, &[&nonce, &u64::from(seq).to_be_bytes(), ciphertext])
}

/// The header word the dock expects for message id `id` (a constant per id, else the length of
/// the body in 32-bit words).
fn aux(id: u16, body: usize) -> u16 {
    match id {
        0x14 => 0x0a,
        0x15 => 0x09,
        0x16 | 0x26 | 0x36 => 0x08,
        0x19 => 0x05,
        0x1a | 0x2a | 0x9a => 0x04,
        0x1b => 0x03,
        0x1c => 0x02,
        0x1e => 0x00,
        0x1f => 0x0f,
        0x22 | 0x32 => 0x0c,
        0x48 => 0x06,
        _ => (body / 4) as u16,
    }
}

/// Blocks a message of `len` bytes takes (what `seq` advances by).
pub fn blocks(len: usize) -> u32 {
    len.div_ceil(16) as u32
}

/// Seal `content` (its first two bytes are the message id) at block number `seq`.
pub fn seal(key: &[u8; 16], riv: &[u8; 8], seq: u32, content: &[u8]) -> Vec<u8> {
    let id = u16::from_le_bytes([content[0], content[1]]);
    let body = content.len() + 16;
    let mut out = Vec::with_capacity(16 + body);
    crate::wire::frame(&mut out, 4, SUB_OUT, aux(id, body), seq, content);
    // the size in the header counts the tag as well
    out[2..4].copy_from_slice(&((12 + body) as u16).to_le_bytes());
    crypt(key, riv, seq, &mut out[16..]);
    let t = tag(key, riv, seq, &out[16..]);
    out.extend_from_slice(&t);
    out
}

/// Seal `content` of a connector's picture stream: like [`seal`], on the stream's own `sub`
/// with the given `aux`, under the connector's key and start value.
pub fn seal_stream(
    key: &[u8; 16],
    riv: &[u8; 8],
    sub: u16,
    aux: u16,
    seq: u32,
    content: &[u8],
) -> Vec<u8> {
    let body = content.len() + 16;
    let mut out = Vec::with_capacity(16 + body);
    crate::wire::frame(&mut out, 4, sub, aux, seq, content);
    out[2..4].copy_from_slice(&((12 + body) as u16).to_le_bytes());
    crypt(key, riv, seq, &mut out[16..]);
    let t = tag(key, riv, seq, &out[16..]);
    out.extend_from_slice(&t);
    out
}

/// Open a sealed frame from the dock: the plaintext if its tag verifies under one of the start
/// values the dock uses (`out_riv`: ours). A clear frame of the exchange channel is returned as
/// it is.
pub fn open(key: &[u8; 16], out_riv: &[u8; 8], frame: &[u8]) -> Option<Vec<u8>> {
    if frame.len() <= 16 {
        return None;
    }
    let sub = u16::from_le_bytes([frame[8], frame[9]]);
    if sub == crate::wire::SUB_HDCP_IN {
        return Some(frame[16..].to_vec());
    }
    if sub != SUB_IN || frame.len() < 32 {
        return None;
    }
    let seq = u32::from_le_bytes([frame[12], frame[13], frame[14], frame[15]]);
    let (ciphertext, theirs) = frame[16..].split_at(frame.len() - 32);
    for variant in 0..4u8 {
        let mut riv = *out_riv;
        if variant & 1 == 0 {
            riv[7] ^= 0x01;
        }
        if variant & 2 != 0 {
            riv[0] ^= 0x80;
        }
        let ours = tag(key, &riv, seq, ciphertext);
        if ours.iter().zip(theirs).fold(0u8, |d, (a, b)| d | (a ^ b)) == 0 {
            let mut plain = ciphertext.to_vec();
            crypt(key, &riv, seq, &mut plain);
            return Some(plain);
        }
    }
    None
}

/// The usual 32-byte message: id, sub, the running counter, and `fixed` from byte 22 on; the
/// rest of the tail is `token` (random bytes the dock cannot check).
pub fn message(id: u16, sub: u16, counter: u16, fixed: &[u8], token: &[u8; 10]) -> [u8; 32] {
    let mut c = [0u8; 32];
    c[0..2].copy_from_slice(&id.to_le_bytes());
    c[2..4].copy_from_slice(&sub.to_le_bytes());
    c[4..6].copy_from_slice(&counter.to_le_bytes());
    c[22..].copy_from_slice(token);
    c[22..22 + fixed.len()].copy_from_slice(fixed);
    c
}

/// The two clear frames that must precede the first sealed one.
pub const ARM: [u8; 64] = {
    let mut a = [0u8; 64];
    a[2] = 0x1c;
    a[4] = 2;
    a[8] = 0x24;
    a[16] = 4;
    a[18] = 6;
    a[34] = 0x1c;
    a[36] = 2;
    a[40] = 0x45;
    a[48] = 5;
    a[50] = 0x0e;
    a
};

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 16] = [7; 16];
    const RIV: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

    /// What the dock would send for `content`: sealed under its own start value.
    fn from_dock(content: &[u8], seq: u32, second: bool) -> Vec<u8> {
        let mut riv = RIV;
        riv[7] ^= 1;
        if second {
            riv[0] ^= 0x80;
        }
        let mut f = seal(&KEY, &riv, seq, content);
        f[8] = SUB_IN as u8;
        f
    }

    #[test]
    fn a_sealed_frame_has_header_ciphertext_and_tag() {
        let m = message(0x14, 0, 9, &[], &[0xaa; 10]);
        let f = seal(&KEY, &RIV, 0, &m);
        assert_eq!(f.len(), 16 + 32 + 16);
        assert_eq!((f[2], f[4], f[8], f[10], f[12]), (60, 4, 0x24, 0x0a, 0));
        assert_ne!(&f[16..48], &m[..], "encrypted");
        let again = seal(&KEY, &RIV, 2, &m);
        assert_ne!(
            &f[16..48],
            &again[16..48],
            "another block number, another keystream"
        );
    }

    #[test]
    fn frames_from_the_dock_open_under_its_start_values_only() {
        let m = message(0x16, 0x2a, 3, &[1, 1], &[0x55; 10]);
        for second in [false, true] {
            assert_eq!(
                open(&KEY, &RIV, &from_dock(&m, 6, second)).as_deref(),
                Some(&m[..])
            );
        }
        let mut bad = from_dock(&m, 6, false);
        bad[20] ^= 1;
        assert_eq!(open(&KEY, &RIV, &bad), None, "a changed byte");
        assert_eq!(
            open(&[8; 16], &RIV, &from_dock(&m, 6, false)),
            None,
            "another key"
        );
        let mut clear = alloc::vec![0u8; 40];
        clear[8] = 0x25;
        clear[16] = 0x14;
        assert_eq!(
            open(&KEY, &RIV, &clear).map(|p| (p.len(), p[0])),
            Some((24, 0x14))
        );
    }

    #[test]
    fn the_arm_frames_are_the_ones_the_dock_wants() {
        assert_eq!(
            &ARM[..20],
            &[0, 0, 0x1c, 0, 2, 0, 0, 0, 0x24, 0, 0, 0, 0, 0, 0, 0, 4, 0, 6, 0]
        );
        assert_eq!(
            &ARM[32..52],
            &[0, 0, 0x1c, 0, 2, 0, 0, 0, 0x45, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0x0e, 0]
        );
        assert_eq!(blocks(32), 2);
        assert_eq!(blocks(160), 10);
        assert_eq!(blocks(33), 3);
    }
}
