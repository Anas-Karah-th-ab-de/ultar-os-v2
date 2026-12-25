//! MS-CHAPv2 (RFC 2759) and the keys it gives (RFC 3079): MD4 and DES, broken for a long time. It
//! proves the password to a server that is known already – this crate runs it only inside a TLS
//! tunnel whose certificate was checked.

use des::cipher::{BlockCipherEncrypt, KeyInit};
use md4::Md4;
use sha1::{Digest, Sha1};
use zeroize::Zeroizing;

/// MD4 of the password in UTF-16: what a Windows server keeps, as good as the password itself.
pub fn password_hash(password: &str) -> Zeroizing<[u8; 16]> {
    let mut h = Md4::new();
    for u in password.encode_utf16() {
        h.update(u.to_le_bytes());
    }
    Zeroizing::new(h.finalize().into())
}

fn hash_hash(hash: &[u8; 16]) -> Zeroizing<[u8; 16]> {
    Zeroizing::new(Md4::digest(hash).into())
}

/// The user's name without the domain in front (`DOMAIN\name`): the hash covers only it (RFC 2759
/// §4).
pub fn bare_name(user: &str) -> &str {
    user.rsplit_once('\\').map_or(user, |(_, n)| n)
}

fn challenge_hash(peer: &[u8; 16], server: &[u8; 16], user: &str) -> [u8; 8] {
    let all = Sha1::new()
        .chain_update(peer)
        .chain_update(server)
        .chain_update(bare_name(user))
        .finalize();
    let mut out = [0; 8];
    out.copy_from_slice(&all[..8]);
    out
}

/// DES with seven key bytes (each spread over eight, the parity bits are ignored).
fn des(key: &[u8], block: &[u8; 8]) -> [u8; 8] {
    let bits = key.iter().fold(0u64, |v, b| v << 8 | u64::from(*b));
    let mut spread = Zeroizing::new([0u8; 8]);
    for (i, s) in spread.iter_mut().enumerate() {
        *s = ((bits >> (49 - 7 * i)) as u8) << 1;
    }
    let mut b = (*block).into();
    des::Des::new(&(*spread).into()).encrypt_block(&mut b);
    b.into()
}

/// What the device answers to the server's challenge: `peer` is the device's own.
pub fn response(hash: &[u8; 16], peer: &[u8; 16], server: &[u8; 16], user: &str) -> [u8; 24] {
    let challenge = challenge_hash(peer, server, user);
    let mut key = Zeroizing::new([0u8; 21]);
    key[..16].copy_from_slice(hash);
    let mut out = [0; 24];
    for i in 0..3 {
        out[8 * i..8 * i + 8].copy_from_slice(&des(&key[7 * i..7 * i + 7], &challenge));
    }
    out
}

/// What the server answers to that (`S=…`, 40 hex digits): only one that knows the password can.
pub fn server_proof(
    hash: &[u8; 16],
    response: &[u8; 24],
    peer: &[u8; 16],
    server: &[u8; 16],
    user: &str,
) -> String {
    let first = Sha1::new()
        .chain_update(*hash_hash(hash))
        .chain_update(response)
        .chain_update(b"Magic server to client signing constant")
        .finalize();
    let all = Sha1::new()
        .chain_update(first)
        .chain_update(challenge_hash(peer, server, user))
        .chain_update(b"Pad to make it do more than one iteration")
        .finalize();
    all.iter()
        .fold(String::from("S="), |s, b| s + &format!("{b:02X}"))
}

/// The session keys (RFC 3079 §3): of the device's side `sending` and receiving, 16 bytes each.
fn start_key(hash: &[u8; 16], response: &[u8; 24], sending: bool) -> [u8; 16] {
    let master = Sha1::new()
        .chain_update(*hash_hash(hash))
        .chain_update(response)
        .chain_update(b"This is the MPPE Master Key")
        .finalize();
    let magic: &[u8] = if sending {
        b"On the client side, this is the send key; on the server side, it is the receive key."
    } else {
        b"On the client side, this is the receive key; on the server side, it is the send key."
    };
    let all = Sha1::new()
        .chain_update(&master[..16])
        .chain_update([0u8; 40])
        .chain_update(magic)
        .chain_update([0xf2; 40])
        .finalize();
    let mut out = [0; 16];
    out.copy_from_slice(&all[..16]);
    out
}

/// The 32 bytes both sides know afterwards, as the inner key of a tunnel (MS-PEAP §3.1.5.5.2): the
/// device's send and receive key.
pub fn session_key(hash: &[u8; 16], response: &[u8; 24]) -> Zeroizing<[u8; 32]> {
    let mut out = Zeroizing::new([0; 32]);
    out[..16].copy_from_slice(&start_key(hash, response, true));
    out[16..].copy_from_slice(&start_key(hash, response, false));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: [u8; 16] = [
        0x5b, 0x5d, 0x7c, 0x7d, 0x7b, 0x3f, 0x2f, 0x3e, 0x3c, 0x2c, 0x60, 0x21, 0x32, 0x26, 0x26,
        0x28,
    ];
    const PEER: [u8; 16] = [
        0x21, 0x40, 0x23, 0x24, 0x25, 0x5e, 0x26, 0x2a, 0x28, 0x29, 0x5f, 0x2b, 0x3a, 0x33, 0x7c,
        0x7e,
    ];

    fn hex(b: &[u8]) -> String {
        b.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// RFC 2759 §9.2 and RFC 3079 §3.5.3: the same user and password.
    #[test]
    fn the_vectors_of_the_rfcs() {
        let hash = password_hash("clientPass");
        assert_eq!(hex(&*hash), "44ebba8d5312b8d611474411f56989ae");
        assert_eq!(hex(&*hash_hash(&hash)), "41c00c584bd2d91c4017a2a12fa59f3f");
        assert_eq!(
            hex(&challenge_hash(&PEER, &SERVER, "User")),
            "d02e4386bce91226"
        );
        let r = response(&hash, &PEER, &SERVER, "User");
        assert_eq!(hex(&r), "82309ecd8d708b5ea08faa3981cd83544233114a3d85d6df");
        assert_eq!(
            server_proof(&hash, &r, &PEER, &SERVER, "User"),
            "S=407A5589115FD0D6209F510FE9C04566932CDA56"
        );
        // (the RFC's key is the one the server sends with)
        assert_eq!(
            hex(&start_key(&hash, &r, false)),
            "8b7cdc149b993a1ba118cb153f56dccb"
        );
    }

    #[test]
    fn a_domain_is_no_part_of_the_name() {
        let hash = password_hash("clientPass");
        let of = |u| response(&hash, &PEER, &SERVER, u);
        assert_eq!(of("FIRMA\\User"), of("User"));
        assert_ne!(of("User@firma.example"), of("User"));
    }

    #[test]
    fn a_password_beyond_latin_letters() {
        assert_ne!(password_hash("كلمة السر"), password_hash("كلمة السر "));
    }
}
