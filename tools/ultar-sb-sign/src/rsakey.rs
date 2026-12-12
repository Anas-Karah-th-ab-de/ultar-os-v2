//! An RSA key of the external signer (`ext:<name>`): PKCS#1 v1.5 with SHA-256, the only
//! signature UEFI Secure Boot accepts everywhere. This crate never holds an RSA private key; each
//! signature is checked against the public key before it is used.

use rsa::pkcs8::DecodePublicKey;
use rsa::signature::Verifier;
use sha2::{Digest, Sha256};

/// An RSA signing key of the signer program.
#[derive(Debug, Clone)]
pub struct RsaSigner {
    name: String,
    spki: Vec<u8>,
    key: rsa::PublicKey,
}

impl RsaSigner {
    /// `ext:<name>`: asks the signer program for the public key (RSA, at least 2048 bits).
    pub fn open(spec: &str) -> Result<Self, String> {
        let name = ultar_signer::external_name(spec).ok_or_else(|| {
            format!("{spec}: an RSA key is only used through the signer (ext:<name>)")
        })?;
        let spki = ultar_signer::public_spki(name).map_err(|e| e.to_string())?;
        let key = rsa::PublicKey::from_public_key_der(&spki)
            .map_err(|_| format!("key {name} is not an RSA key"))?;
        if rsa::traits::PublicKeyParts::size(&key) < 256 {
            return Err(format!("key {name}: RSA below 2048 bits"));
        }
        Ok(Self {
            name: name.to_string(),
            spki,
            key,
        })
    }

    /// The DER SubjectPublicKeyInfo.
    pub fn spki(&self) -> &[u8] {
        &self.spki
    }

    /// True when `spki` (from a certificate) is this key.
    pub fn same_key(&self, spki: &[u8]) -> bool {
        rsa::PublicKey::from_public_key_der(spki).is_ok_and(|k| k == self.key)
    }

    /// Signs `message` (SHA-256 here, PKCS#1 v1.5 in the key service) and checks the answer.
    pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, String> {
        let digest: [u8; 32] = Sha256::digest(message).into();
        let sig =
            ultar_signer::sign_digest_unchecked(&self.name, &digest).map_err(|e| e.to_string())?;
        let ok = rsa::pkcs1v15::Signature::try_from(sig.as_slice()).is_ok_and(|s| {
            rsa::pkcs1v15::VerifyingKey::<Sha256>::new(self.key.clone())
                .verify(message, &s)
                .is_ok()
        });
        if ok {
            Ok(sig)
        } else {
            Err(format!(
                "signature of key {} does not verify with its public key",
                self.name
            ))
        }
    }
}
