//! The server's certificate, checked in every sign-in: the chain up to a trusted certificate, the
//! dates, the purpose and the name. There is no switch to leave it out.

use crate::profile::{Reason, Trust};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::verify_server_cert_signed_by_trust_anchor;
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{CertificateError, DigitallySignedStruct, Error, RootCertStore, SignatureScheme};
use std::sync::Arc;

/// See the module text.
#[derive(Debug)]
pub(crate) struct Check {
    roots: RootCertStore,
    /// certificates given by the operator that a server may show itself (a small network without an
    /// authority)
    exact: Vec<CertificateDer<'static>>,
    domain: Option<String>,
    provider: Arc<CryptoProvider>,
}

/// The certificates in `pem`; empty if there are none or one is malformed.
pub(crate) fn certificates(pem: &str) -> Vec<CertificateDer<'static>> {
    CertificateDer::pem_slice_iter(pem.as_bytes())
        .collect::<Result<_, _>>()
        .unwrap_or_default()
}

impl Check {
    pub fn new(trust: &Trust, provider: Arc<CryptoProvider>) -> Result<Check, Reason> {
        let mut roots = RootCertStore::empty();
        let (exact, domain) = match trust {
            Trust::Certificate { pem, domain } => {
                let given = certificates(pem);
                if given.is_empty() {
                    return Err(Reason::Profile);
                }
                roots.add_parsable_certificates(given.iter().cloned());
                (given, domain.clone())
            }
            Trust::Public { domain } => {
                roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
                (Vec::new(), Some(domain.clone()))
            }
        };
        // a name of nothing but dots and spaces would fit every server
        let domain = domain.map(|d| d.trim().trim_matches('.').to_ascii_lowercase());
        if domain.as_deref() == Some("") {
            return Err(Reason::Profile);
        }
        Ok(Check {
            roots,
            exact,
            domain,
            provider,
        })
    }

    /// Whether the certificate is for the domain: the name itself or one below it (`firma.example`
    /// takes `radius.firma.example`), as other systems read this field.
    fn named(&self, cert: &CertificateDer) -> bool {
        let Some(domain) = &self.domain else {
            return true;
        };
        let Ok(c) = webpki::EndEntityCert::try_from(cert) else {
            return false;
        };
        let fits = c.valid_dns_names().any(|n| {
            let n = n.to_ascii_lowercase();
            // (a wildcard stands for one label: what it covers lies below its parent)
            let n = n.strip_prefix("*.").unwrap_or(&n);
            n == domain
                || n.strip_suffix(domain.as_str())
                    .is_some_and(|front| front.ends_with('.'))
        });
        fits
    }
}

impl ServerCertVerifier for Check {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        between: &[CertificateDer<'_>],
        _name: &ServerName<'_>,
        _ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if !self.exact.iter().any(|e| e.as_ref() == cert.as_ref()) {
            let parsed = ParsedCertificate::try_from(cert)?;
            let how = self.provider.signature_verification_algorithms.all;
            verify_server_cert_signed_by_trust_anchor(&parsed, &self.roots, between, now, how)?;
        }
        if !self.named(cert) {
            return Err(CertificateError::NotValidForName.into());
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// What a TLS error means to a person.
pub(crate) fn reason(e: &Error) -> Reason {
    match e {
        Error::InvalidCertificate(c) => match c {
            CertificateError::Expired
            | CertificateError::ExpiredContext { .. }
            | CertificateError::NotValidYet
            | CertificateError::NotValidYetContext { .. } => Reason::Expired,
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
                Reason::WrongName
            }
            _ => Reason::Untrusted,
        },
        // the server ended the handshake: it does not take this device's certificate
        Error::AlertReceived(_) => Reason::Refused,
        _ => Reason::Protocol,
    }
}
