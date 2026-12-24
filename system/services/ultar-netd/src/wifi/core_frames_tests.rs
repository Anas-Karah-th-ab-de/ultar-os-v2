//! Frames of the made-up access point (`core_fakes`), built from the IEEE 802.11 rules.

use super::STA;
use aes_kw::{KeyInit, KwAes128};
use ultar_netproto::wpa::eapol::{info, KeyFrame};
use ultar_netproto::wpa::KeyMgmt;

pub fn frame(info_bits: u16, replay: u64, nonce: [u8; 32], data: Vec<u8>) -> KeyFrame {
    frame_of(KeyMgmt::Psk, info_bits, replay, nonce, data)
}

pub fn frame_of(
    mgmt: KeyMgmt,
    info_bits: u16,
    replay: u64,
    nonce: [u8; 32],
    data: Vec<u8>,
) -> KeyFrame {
    let version = match mgmt {
        KeyMgmt::Psk | KeyMgmt::Eap => info::VERSION_2,
        KeyMgmt::EapSha256 => info::VERSION_3,
        KeyMgmt::Sae => info::VERSION_AKM,
    };
    KeyFrame {
        version: 2,
        info: info_bits | version,
        key_len: 16,
        replay,
        nonce,
        rsc: [3, 0, 0, 0, 0, 0, 0, 0],
        mic: [0; 16],
        data,
    }
}

pub fn wrap(kek: &[u8], mut plain: Vec<u8>) -> Vec<u8> {
    plain.push(0xdd);
    while !plain.len().is_multiple_of(8) || plain.len() < 16 {
        plain.push(0);
    }
    let kek: [u8; 16] = kek.try_into().unwrap();
    let mut out = vec![0u8; plain.len() + 8];
    let len = KwAes128::new(&kek.into())
        .wrap_key(&plain, &mut out)
        .unwrap()
        .len();
    out.truncate(len);
    out
}

pub fn gtk_kde(index: u8, key: &[u8]) -> Vec<u8> {
    let mut k = vec![0xdd, 6 + key.len() as u8, 0x00, 0x0f, 0xac, 0x01, index, 0];
    k.extend_from_slice(key);
    k
}

/// The IGTK KDE (key id, packet number, key).
pub fn igtk_kde(index: u8, key: &[u8]) -> Vec<u8> {
    let mut k = vec![0xdd, 12 + key.len() as u8, 0x00, 0x0f, 0xac, 0x09, index, 0];
    k.extend_from_slice(&[0; 6]);
    k.extend_from_slice(key);
    k
}

/// An SAE authentication frame of the access point `from`.
pub fn auth_frame(from: [u8; 6], transaction: u16, status: u16, body: &[u8]) -> Vec<u8> {
    let mut f = vec![0xb0, 0, 0, 0];
    f.extend(STA);
    f.extend(from);
    f.extend(from);
    f.extend([0, 0]);
    for w in [3u16, transaction, status] {
        f.extend(w.to_le_bytes());
    }
    f.extend_from_slice(body);
    f
}
