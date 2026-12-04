// SPDX-License-Identifier: GPL-2.0-only
//! The framing of every message, the three that open a session and those of the key exchange.
//!
//! A frame: 16 bytes of header, little endian – `0 0 | size = total − 4 | type (4) | sub (2) |
//! sub_len_dw (2) | seq (4)` – and the body. The dock checks fixed `sub_len_dw` values that are
//! not the body's length, so every builder names its own.

use alloc::vec::Vec;

/// `sub` of the frames that carry the key exchange, host to dock and dock to host.
pub const SUB_HDCP_OUT: u16 = 0x04;
pub const SUB_HDCP_IN: u16 = 0x25;

/// Message ids of the key exchange (HDCP 2.2, and three of the vendor's own).
pub mod id {
    pub const AKE_INIT: u8 = 2;
    pub const AKE_SEND_CERT: u8 = 3;
    pub const AKE_NO_STORED_KM: u8 = 4;
    pub const AKE_SEND_RRX: u8 = 6;
    pub const AKE_SEND_H_PRIME: u8 = 7;
    pub const LC_INIT: u8 = 9;
    pub const LC_SEND_L_PRIME: u8 = 10;
    pub const SKE_SEND_EKS: u8 = 11;
    pub const RECEIVER_ID_LIST: u8 = 12;
    pub const REPEATER_ACK: u8 = 15;
    pub const STREAM_MANAGE: u8 = 16;
    pub const STREAM_READY: u8 = 17;
    pub const RECEIVER_AUTH_STATUS: u8 = 0x12;
    pub const TRANSMITTER_INFO: u8 = 0x13;
}

/// Append a frame to `out`.
pub fn frame(out: &mut Vec<u8>, kind: u32, sub: u16, sub_len_dw: u16, seq: u32, body: &[u8]) {
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&((12 + body.len()) as u16).to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&sub.to_le_bytes());
    out.extend_from_slice(&sub_len_dw.to_le_bytes());
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(body);
}

/// The three plaintext messages that open a session, in the order the dock wants them (it
/// acknowledges after the third, which carries the probe of the key-exchange channel).
pub fn opening() -> [Vec<u8>; 3] {
    let mut first = Vec::new();
    frame(&mut first, 1, 0, 0, 0, &[]);
    let mut second = Vec::new();
    frame(
        &mut second,
        2,
        0x25,
        0,
        0,
        &[5, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    );
    let mut third = Vec::new();
    frame(
        &mut third,
        2,
        4,
        0,
        0,
        &[4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    );
    let mut probe = [0u8; 32];
    probe[0] = 0x14;
    probe[2] = 0x90;
    frame(&mut third, 4, SUB_HDCP_OUT, 0x0a, 0, &probe);
    [first, second, third]
}

/// A key-exchange message: body of `len` bytes with the fixed head (`sub_size`, 0x0010, the
/// running `step`, marker 0x30, the message id) and `payload` from byte 28 on.
fn exchange(
    len: usize,
    sub_size: u16,
    sub_len_dw: u16,
    step: u32,
    id: u8,
    payload: &[(usize, &[u8])],
) -> Vec<u8> {
    let mut b = alloc::vec![0u8; len];
    b[0..2].copy_from_slice(&sub_size.to_le_bytes());
    b[2..4].copy_from_slice(&0x0010u16.to_le_bytes());
    b[4..8].copy_from_slice(&step.to_le_bytes());
    b[22..26].copy_from_slice(&0x30u32.to_le_bytes());
    b[27] = id;
    for (at, bytes) in payload {
        b[*at..*at + bytes.len()].copy_from_slice(bytes);
    }
    let mut out = Vec::with_capacity(16 + len);
    frame(&mut out, 4, SUB_HDCP_OUT, sub_len_dw, 0, &b);
    out
}

/// The answer to the dock's acknowledgment; it comes before `AKE_Init` and takes step 1.
pub fn session_ack(step: u32) -> Vec<u8> {
    let mut b = [0u8; 32];
    b[0..2].copy_from_slice(&0x0014u16.to_le_bytes());
    b[2..4].copy_from_slice(&0x0076u16.to_le_bytes());
    b[4..8].copy_from_slice(&step.to_le_bytes());
    let mut out = Vec::with_capacity(48);
    frame(&mut out, 4, SUB_HDCP_OUT, 0x0a, 0, &b);
    out
}

/// `AKE_Init`: our random `rtx` and three capability bytes (zero).
pub fn ake_init(step: u32, rtx: &[u8; 8]) -> Vec<u8> {
    exchange(48, 0x22, 0x0c, step, id::AKE_INIT, &[(28, rtx)])
}

/// The vendor's transmitter info.
pub fn transmitter_info(step: u32) -> Vec<u8> {
    exchange(
        48,
        0x1f,
        0x0f,
        step,
        id::TRANSMITTER_INFO,
        &[(28, &[0, 6, 2, 0, 2])],
    )
}

/// `AKE_No_Stored_km`: the master key under the dock's public key.
pub fn no_stored_km(step: u32, encrypted: &[u8; 128]) -> Vec<u8> {
    exchange(
        160,
        0x9a,
        0x04,
        step,
        id::AKE_NO_STORED_KM,
        &[(28, encrypted)],
    )
}

/// `LC_Init`: our random `rn`.
pub fn lc_init(step: u32, rn: &[u8; 8]) -> Vec<u8> {
    exchange(48, 0x22, 0x0c, step, id::LC_INIT, &[(28, rn)])
}

/// `SKE_Send_Eks`: the masked session key and the random counter start.
pub fn send_eks(step: u32, masked_ks: &[u8; 16], riv: &[u8; 8]) -> Vec<u8> {
    exchange(
        64,
        0x32,
        0x0c,
        step,
        id::SKE_SEND_EKS,
        &[(28, masked_ks), (44, riv)],
    )
}

/// `RepeaterAuth_Send_Ack`: the second half of V.
pub fn repeater_ack(step: u32, v: &[u8; 16]) -> Vec<u8> {
    exchange(48, 0x2a, 0x04, step, id::REPEATER_ACK, &[(28, v)])
}

/// `RepeaterAuth_Stream_Manage` for two streams (types 4 and 5).
pub fn stream_manage(step: u32) -> Vec<u8> {
    exchange(
        48,
        0x2d,
        0x01,
        step,
        id::STREAM_MANAGE,
        &[(32, &[2, 0, 0, 0]), (36, &[4, 0, 0, 0]), (43, &[5])],
    )
}

/// A frame from the dock as far as its header says: `sub`, and the two words and the counter
/// at the start of its body (zero where the frame is too short).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    pub sub: u16,
    pub inner_id: u16,
    pub inner_sub: u16,
    pub inner_step: u16,
}

/// The head of frame `f`, if it has a header.
pub fn head(f: &[u8]) -> Option<Head> {
    if f.len() < 16 {
        return None;
    }
    let word = |at: usize| {
        f.get(at..at + 2)
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
    };
    Some(Head {
        sub: word(8),
        inner_id: word(16),
        inner_sub: word(18),
        inner_step: word(20),
    })
}

/// Message id and payload of a key-exchange frame from the dock (`None`: another kind of frame,
/// or a status echo with id 0).
pub fn exchange_reply(f: &[u8]) -> Option<(u8, &[u8])> {
    let h = head(f)?;
    if h.sub != SUB_HDCP_IN || f.len() < 26 || f[25] == 0 {
        return None;
    }
    Some((f[25], &f[26..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opening_messages_have_the_sizes_the_dock_wants() {
        let [a, b, c] = opening();
        assert_eq!(a, [0, 0, 12, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!((b.len(), b[2], b[4], b[8]), (32, 28, 2, 0x25));
        assert_eq!(
            (c.len(), c[32 + 4], c[32 + 10], c[48], c[50]),
            (80, 4, 0x0a, 0x14, 0x90)
        );
    }

    #[test]
    fn exchange_messages_carry_head_and_payload() {
        let m = ake_init(2, &[9; 8]);
        assert_eq!(m.len(), 64);
        assert_eq!((m[4], m[8], m[10]), (4, 4, 0x0c));
        let body = &m[16..];
        assert_eq!(
            (body[0], body[2], body[4], body[22], body[27]),
            (0x22, 0x10, 2, 0x30, id::AKE_INIT)
        );
        assert_eq!(&body[28..36], &[9; 8]);
        assert_eq!(no_stored_km(4, &[7; 128]).len(), 176);
        let e = send_eks(6, &[1; 16], &[2; 8]);
        assert_eq!(
            (&e[16 + 28..16 + 44], &e[16 + 44..16 + 52]),
            (&[1u8; 16][..], &[2u8; 8][..])
        );
        let s = stream_manage(8);
        assert_eq!((s[16 + 32], s[16 + 36], s[16 + 43]), (2, 4, 5));
        assert_eq!(session_ack(1)[16..24], [0x14, 0, 0x76, 0, 1, 0, 0, 0]);
    }

    #[test]
    fn replies_are_told_apart() {
        // the dock's acknowledgment as read on the device (38 bytes)
        let mut ack = [0u8; 38];
        ack[2] = 0x22;
        ack[4] = 4;
        ack[7] = 0x80;
        ack[8] = 0x25;
        ack[16] = 0x14;
        ack[18] = 0x90;
        ack[36] = 1;
        assert_eq!(
            head(&ack),
            Some(Head {
                sub: 0x25,
                inner_id: 0x14,
                inner_sub: 0x90,
                inner_step: 0
            })
        );
        assert_eq!(exchange_reply(&ack), None, "a status echo");
        let mut cert = [0u8; 60];
        cert[8] = 0x25;
        cert[25] = id::AKE_SEND_CERT;
        cert[26] = 1;
        assert_eq!(
            exchange_reply(&cert).map(|(i, p)| (i, p[0], p.len())),
            Some((3, 1, 34))
        );
        cert[8] = 0x24;
        assert_eq!(exchange_reply(&cert), None);
        assert_eq!(head(&[0; 8]), None);
    }
}
