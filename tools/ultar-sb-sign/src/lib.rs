//! UEFI Secure Boot signing through the external signer (`ultar-signer`): Authenticode of PE
//! images and the X.509 certificates of the key ceremony. No private key ever enters this crate –
//! the key service (AWS KMS in the GitHub delivery, `tools/release/test-signer.sh` in tests) signs a
//! SHA-256 digest, and the answer is checked against the certificate before it is used.
//!
//! Why own code instead of `sbsign`: `sbsign` needs the key in OpenSSL (a file or an engine), and
//! OpenSSL 4 has no engines any more; a key in a key service never reaches OpenSSL. The output has
//! the layout `sbsign` writes (`docs/archiv/integration/secure-boot.md`, "Release chain"); `sbverify`,
//! `osslsigncode verify` and OVMF check it in `tools/release/test-authenticode.sh`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

pub mod authenticode;
pub mod der;
pub mod pe;
pub mod rsakey;
pub mod x509;
