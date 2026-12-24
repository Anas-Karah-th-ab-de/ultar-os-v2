//! The encrypted way to a printer (IPPS, RFC 7472): TLS with rustls and the Graviola provider,
//! pure Rust. A printer in the home network signs its own certificate, so no authority can
//! vouch for it. What counts is its **key**: at the first contact – the person has just said
//! yes to adding it – the key is taken as it is and kept; from then on only that key is this
//! printer ([`Expect::Key`]). The printer has to prove in the handshake that it holds the key;
//! names, dates and issuers in the certificate say nothing and are not looked at.
//!
//! Nothing of a request is sent before the handshake is through ([`connect`]).

use crate::http::HttpError;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme,
    StreamOwned,
};
use sha2::{Digest, Sha256};
use std::net::TcpStream;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// How long each step of the handshake may take: what listens there may be no TLS at all and
/// wait for the end of a request that never comes.
const HANDSHAKE: Duration = Duration::from_secs(8);

/// A printer's key: SHA-256 of its public key as the certificate has it
/// (`SubjectPublicKeyInfo`).
pub type Key = [u8; 32];

/// Which key the printer may show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// Whatever it is: the printer is being added, or the person accepts a new key.
    Any,
    /// Only this one.
    Key(Key),
}

/// `true` when this processor can run the cryptography (the list is Graviola's own check at
/// its start, which would otherwise stop the process). Without it printers are used as if
/// they could not encrypt.
pub fn available() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::is_x86_feature_detected as has;
        has!("aes")
            && has!("pclmulqdq")
            && has!("bmi1")
            && has!("adx")
            && has!("avx")
            && has!("avx2")
    }
    #[cfg(target_arch = "aarch64")]
    {
        use std::arch::is_aarch64_feature_detected as has;
        has!("neon") && has!("aes") && has!("pmull") && has!("sha2")
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        false
    }
}

/// Judges the printer's certificate by its key alone.
#[derive(Debug)]
struct Pinned {
    expect: Expect,
    /// The key it showed.
    seen: Mutex<Option<Key>>,
    provider: Arc<CryptoProvider>,
}

impl Pinned {
    fn seen(&self) -> Option<Key> {
        *self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The key in a certificate.
fn key_of(cert: &CertificateDer<'_>) -> Result<Key, rustls::Error> {
    let key = ParsedCertificate::try_from(cert)?.subject_public_key_info();
    Ok(Sha256::digest(key.as_ref()).into())
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let key = key_of(end_entity)?;
        *self.seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(key);
        match self.expect {
            Expect::Key(known) if known != key => {
                Err(CertificateError::ApplicationVerificationFailure.into())
            }
            _ => Ok(ServerCertVerified::assertion()),
        }
    }

    // the printer proves that it holds the key: without this the certificate alone, which
    // anyone can copy, would be enough

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let known = &self.provider.signature_verification_algorithms;
        verify_tls12_signature(message, cert, dss, known)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let known = &self.provider.signature_verification_algorithms;
        verify_tls13_signature(message, cert, dss, known)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// An encrypted connection to a printer.
pub type Secure = StreamOwned<ClientConnection, TcpStream>;

/// The handshake over `stream` with the printer `host`: the connection and the printer's key.
/// [`HttpError::Key`]: it is another one than expected – nothing was sent; [`HttpError::Tls`]:
/// there is no encryption to be had.
pub fn connect(stream: TcpStream, host: &str, expect: Expect) -> Result<(Secure, Key), HttpError> {
    if !available() {
        return Err(HttpError::Tls);
    }
    let provider = Arc::new(rustls_graviola::default_provider());
    let judge = Arc::new(Pinned {
        expect,
        seen: Mutex::new(None),
        provider: provider.clone(),
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| HttpError::Tls)?
        .dangerous()
        .with_custom_certificate_verifier(judge.clone())
        .with_no_client_auth();
    let at = || stream.peer_addr().map(|a| ServerName::from(a.ip()));
    let name = ServerName::try_from(host.to_owned())
        .or_else(|_| at())
        .map_err(|_| HttpError::Connect)?;
    let conn = ClientConnection::new(Arc::new(config), name).map_err(|_| HttpError::Tls)?;
    let mut secure = StreamOwned::new(conn, stream);
    let _ = secure.sock.set_read_timeout(Some(HANDSHAKE));
    let _ = secure.sock.set_write_timeout(Some(HANDSHAKE));
    while secure.conn.is_handshaking() {
        if secure.conn.complete_io(&mut secure.sock).is_err() {
            return Err(match (judge.seen(), expect) {
                (Some(key), Expect::Key(known)) if key != known => HttpError::Key(key),
                _ => HttpError::Tls,
            });
        }
    }
    let key = judge.seen().ok_or(HttpError::Tls)?;
    Ok((secure, key))
}
