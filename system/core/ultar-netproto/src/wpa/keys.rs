//! Keys of WPA2-Personal (IEEE 802.11-2016 12.7.1): the PMK from the
//! passphrase (PBKDF2-HMAC-SHA1, 4096 rounds, J.4), the PRF (12.7.1.2) and
//! the pairwise transient key for CCMP (KCK, KEK, TK). Every key is wiped
//! when dropped and never printed.

use super::WpaError;
use crate::Mac;
use aes::cipher::{BlockCipherEncrypt, KeyInit};
use hmac::{Hmac, Mac as _};
use sha1::Sha1;
use sha2::Sha256;
use zeroize::Zeroize;

/// Rounds of PBKDF2 for the PMK.
pub const PBKDF2_ROUNDS: u32 = 4096;

/// The pairwise master key (32 bytes).
#[derive(Clone, PartialEq, Eq)]
pub struct Pmk([u8; 32]);

impl Drop for Pmk {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for Pmk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pmk(..)")
    }
}

impl Pmk {
    /// The PMK of a passphrase (8–63 printable ASCII characters) for an
    /// SSID, or a PSK given as 64 hexadecimal digits.
    pub fn from_passphrase(passphrase: &str, ssid: &[u8]) -> Result<Pmk, WpaError> {
        let bytes = passphrase.as_bytes();
        if bytes.len() == 64 && bytes.iter().all(u8::is_ascii_hexdigit) {
            let mut key = [0u8; 32];
            for (i, pair) in bytes.chunks_exact(2).enumerate() {
                key[i] = (hex(pair[0]) << 4) | hex(pair[1]);
            }
            return Ok(Pmk(key));
        }
        if !(8..=63).contains(&bytes.len()) || !bytes.iter().all(|b| (0x20..=0x7e).contains(b)) {
            return Err(WpaError::BadPassphrase);
        }
        if ssid.is_empty() || ssid.len() > crate::ie::MAX_SSID {
            return Err(WpaError::BadSsid);
        }
        let mut key = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<Sha1>(bytes, ssid, PBKDF2_ROUNDS, &mut key);
        Ok(Pmk(key))
    }

    /// A PMK from its 32 bytes (a saved network).
    pub fn from_bytes(bytes: [u8; 32]) -> Pmk {
        Pmk(bytes)
    }

    /// The key bytes (for storing it 0600; whoever calls this is responsible
    /// for where they go).
    pub fn expose(&self) -> &[u8; 32] {
        &self.0
    }
}

fn hex(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

/// HMAC-SHA1 of `parts` (concatenated) with `key`.
pub fn hmac_sha1(key: &[u8], parts: &[&[u8]]) -> [u8; 20] {
    // HMAC accepts keys of any length: the error case cannot happen.
    let mut mac = match <Hmac<Sha1> as hmac::KeyInit>::new_from_slice(key) {
        Ok(m) => m,
        Err(_) => return [0; 20],
    };
    for p in parts {
        mac.update(p);
    }
    mac.finalize().into_bytes().into()
}

/// HMAC-SHA256 of `parts` (concatenated) with `key`.
pub fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    // HMAC accepts keys of any length: the error case cannot happen.
    let mut mac = match <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key) {
        Ok(m) => m,
        Err(_) => return [0; 32],
    };
    for p in parts {
        mac.update(p);
    }
    mac.finalize().into_bytes().into()
}

/// KDF-SHA256-Length of 12.7.1.6.2: `out.len()` bytes from `key`, `label` and `context`.
pub fn kdf_sha256(key: &[u8], label: &[u8], context: &[u8], out: &mut [u8]) {
    let bits = (out.len() as u16 * 8).to_le_bytes();
    for (i, chunk) in out.chunks_mut(32).enumerate() {
        let mut block = hmac_sha256(key, &[&(i as u16 + 1).to_le_bytes(), label, context, &bits]);
        chunk.copy_from_slice(&block[..chunk.len()]);
        block.zeroize();
    }
}

/// AES-128-CMAC (RFC 4493) of `msg` with the 16-byte `key` (zeros for a key of another length).
pub fn aes_cmac(key: &[u8], msg: &[u8]) -> [u8; 16] {
    let Ok(cipher) = aes::Aes128::new_from_slice(key) else {
        return [0; 16];
    };
    let enc = |b: &mut [u8; 16]| {
        let mut blk = aes::Block::from(*b);
        cipher.encrypt_block(&mut blk);
        b.copy_from_slice(&blk);
    };
    let double = |b: &[u8; 16]| {
        let mut o = [0u8; 16];
        for i in 0..16 {
            o[i] = (b[i] << 1) | if i < 15 { b[i + 1] >> 7 } else { 0 };
        }
        o[15] ^= 0x87 & 0u8.wrapping_sub(b[0] >> 7);
        o
    };
    let mut l = [0u8; 16];
    enc(&mut l);
    let k1 = double(&l);
    let k2 = double(&k1);
    let whole = !msg.is_empty() && msg.len().is_multiple_of(16);
    let (head, tail) = msg.split_at(if whole {
        msg.len() - 16
    } else {
        msg.len() - msg.len() % 16
    });
    let mut x = [0u8; 16];
    for block in head.chunks_exact(16) {
        for i in 0..16 {
            x[i] ^= block[i];
        }
        enc(&mut x);
    }
    let mut last = [0u8; 16];
    last[..tail.len()].copy_from_slice(tail);
    if !whole {
        last[tail.len()] = 0x80;
    }
    let k = if whole { k1 } else { k2 };
    for i in 0..16 {
        x[i] ^= last[i] ^ k[i];
    }
    enc(&mut x);
    l.zeroize();
    x
}

/// The PRF of 12.7.1.2 with HMAC-SHA1: `out.len()` bytes.
pub fn prf(key: &[u8], label: &[u8], data: &[u8], out: &mut [u8]) {
    for (i, chunk) in out.chunks_mut(20).enumerate() {
        let mut block = hmac_sha1(key, &[label, &[0], data, &[i as u8]]);
        chunk.copy_from_slice(&block[..chunk.len()]);
        block.zeroize();
    }
}

/// The pairwise transient key for CCMP-128: KCK ‖ KEK ‖ TK.
#[derive(Clone, PartialEq, Eq)]
pub struct Ptk([u8; 48]);

impl Drop for Ptk {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for Ptk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ptk(..)")
    }
}

impl Ptk {
    /// Derives the PTK from the PMK, both addresses and both nonces.
    pub fn derive(pmk: &Pmk, aa: &Mac, spa: &Mac, anonce: &[u8; 32], snonce: &[u8; 32]) -> Ptk {
        let mut data = [0u8; 76];
        let (lo, hi) = if aa < spa { (aa, spa) } else { (spa, aa) };
        data[..6].copy_from_slice(lo);
        data[6..12].copy_from_slice(hi);
        let (lo, hi) = if anonce < snonce {
            (anonce, snonce)
        } else {
            (snonce, anonce)
        };
        data[12..44].copy_from_slice(lo);
        data[44..].copy_from_slice(hi);
        let mut out = [0u8; 48];
        prf(&pmk.0, b"Pairwise key expansion", &data, &mut out);
        Ptk(out)
    }

    /// Derives the PTK the way `mgmt` asks for (SAE: KDF-SHA256 instead of the SHA-1 PRF).
    pub fn derive_for(
        mgmt: super::KeyMgmt,
        pmk: &Pmk,
        aa: &Mac,
        spa: &Mac,
        anonce: &[u8; 32],
        snonce: &[u8; 32],
    ) -> Ptk {
        if mgmt == super::KeyMgmt::Psk {
            return Ptk::derive(pmk, aa, spa, anonce, snonce);
        }
        let mut data = [0u8; 76];
        let (lo, hi) = if aa < spa { (aa, spa) } else { (spa, aa) };
        data[..6].copy_from_slice(lo);
        data[6..12].copy_from_slice(hi);
        let (lo, hi) = if anonce < snonce {
            (anonce, snonce)
        } else {
            (snonce, anonce)
        };
        data[12..44].copy_from_slice(lo);
        data[44..].copy_from_slice(hi);
        let mut out = [0u8; 48];
        kdf_sha256(&pmk.0, b"Pairwise key expansion", &data, &mut out);
        data.zeroize();
        Ptk(out)
    }

    /// Key confirmation key (MIC of EAPOL-Key frames).
    pub fn kck(&self) -> &[u8] {
        &self.0[..16]
    }

    /// Key encryption key (key data of EAPOL-Key frames).
    pub fn kek(&self) -> &[u8] {
        &self.0[16..32]
    }

    /// Temporal key for CCMP, installed in the driver.
    pub fn tk(&self) -> &[u8] {
        &self.0[32..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn psk_test_vectors_of_the_standard() {
        // IEEE 802.11-2016 J.4.2.
        let pmk = Pmk::from_passphrase("password", b"IEEE").unwrap();
        assert_eq!(
            pmk.expose().to_vec(),
            unhex("f42c6fc52df0ebef9ebb4b90b38a5f902e83fe1b135a70e23aed762e9710a12e")
        );
        let pmk = Pmk::from_passphrase("ThisIsAPassword", b"ThisIsASSID").unwrap();
        assert_eq!(
            pmk.expose().to_vec(),
            unhex("0dc0d6eb90555ed6419756b9a15ec3e3209b63df707dd508d14581f8982721af")
        );
        assert!(!format!("{pmk:?}").contains("0d"));
    }

    #[test]
    fn passphrase_rules() {
        let hex64 = "0DC0d6eb90555ed6419756b9a15ec3e3209b63df707dd508d14581f8982721af";
        let pmk = Pmk::from_passphrase(hex64, b"").unwrap();
        assert_eq!(pmk.expose()[0], 0x0d);
        assert_eq!(pmk, Pmk::from_bytes(*pmk.expose()));
        for bad in [
            "short",
            "tab\tinside1",
            &"x".repeat(64),
            &"y".repeat(65),
            "ünicode-pass",
        ] {
            assert_eq!(
                Pmk::from_passphrase(bad, b"s"),
                Err(WpaError::BadPassphrase),
                "{bad}"
            );
        }
        assert_eq!(
            Pmk::from_passphrase("goodpassword", b""),
            Err(WpaError::BadSsid)
        );
        assert_eq!(
            Pmk::from_passphrase("goodpassword", &[b'a'; 33]),
            Err(WpaError::BadSsid)
        );
    }

    #[test]
    fn prf_matches_hmac_sha1_reference() {
        // Reference: Python hmac (HMAC-SHA1) of "prefix" 0x00 "Hi There" i,
        // key 0x0b * 20 (IEEE 802.11 PRF test vector, J.3.2 case 1).
        let mut out = [0u8; 64];
        prf(&[0x0b; 20], b"prefix", b"Hi There", &mut out);
        assert_eq!(
            out.to_vec(),
            unhex(
                "bcd4c650b30b9684951829e0d75f9d54b862175ed9f00606e17d8da35402ffee\
                 75df78c3d31e0f889f012120c0862beb67753e7439ae242edb8373698356cf5a"
            )
        );
    }

    #[test]
    fn aes_cmac_vectors_of_rfc_4493() {
        let key = unhex("2b7e151628aed2a6abf7158809cf4f3c");
        assert_eq!(
            aes_cmac(&key, &[]).to_vec(),
            unhex("bb1d6929e95937287fa37d129b756746")
        );
        let m = unhex("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710");
        assert_eq!(
            aes_cmac(&key, &m[..16]).to_vec(),
            unhex("070a16b46b4d4144f79bdd9dd04a287c")
        );
        assert_eq!(
            aes_cmac(&key, &m[..40]).to_vec(),
            unhex("dfa66747de9ae63030ca32611497c827")
        );
        assert_eq!(
            aes_cmac(&key, &m).to_vec(),
            unhex("51f0bebf7e3b9d92fc49741779363cfe")
        );
    }

    #[test]
    fn hmac_sha256_vector_of_rfc_4231_and_the_kdf_length() {
        let mac = hmac_sha256(&[0x0b; 20], &[b"Hi ", b"There"]);
        assert_eq!(
            mac.to_vec(),
            unhex("b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7")
        );
        let mut a = [0u8; 48];
        let mut b = [0u8; 32];
        kdf_sha256(b"k", b"label", b"ctx", &mut a);
        kdf_sha256(b"k", b"label", b"ctx", &mut b);
        // the length is part of the input: a shorter output is not a prefix of a longer one
        assert_ne!(a[..32], b[..]);
    }
}
