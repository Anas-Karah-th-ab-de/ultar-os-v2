//! TLS over a connection of the service: the handshake with whatever certificate the
//! application shows, and a verdict about it. The connection is used although the certificate
//! may be wrong – to look at the pages of an application under development, never to tell it
//! anything: no request of the cell carries a secret.

use super::link::Wire;
use crate::wire::Cert;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct};
use rustls::{RootCertStore, SignatureScheme, StreamOwned};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A certificate that ends within this time is worth a word.
const SOON: Duration = Duration::from_secs(14 * 86_400);

/// The connection inside TLS.
pub type Inside<'a, S> = StreamOwned<ClientConnection, Wire<'a, S>>;

/// The authorities of the web, and what they say about the certificate shown.
#[derive(Debug)]
struct Judge {
    web: Arc<WebPkiServerVerifier>,
    verdict: Mutex<Option<Cert>>,
}

fn kind(error: &rustls::Error) -> Cert {
    use CertificateError as E;
    match error {
        rustls::Error::InvalidCertificate(
            E::Expired | E::ExpiredContext { .. } | E::NotValidYet | E::NotValidYetContext { .. },
        ) => Cert::Time,
        rustls::Error::InvalidCertificate(
            E::NotValidForName | E::NotValidForNameContext { .. },
        ) => Cert::Name,
        _ => Cert::Issuer,
    }
}

impl ServerCertVerifier for Judge {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let at = |time| {
            self.web
                .verify_server_cert(end_entity, intermediates, name, ocsp, time)
        };
        let later = Duration::from_secs(now.as_secs()).saturating_add(SOON);
        let verdict = match at(now) {
            Err(error) => Some(kind(&error)),
            Ok(_) if at(UnixTime::since_unix_epoch(later)).is_err() => Some(Cert::Soon),
            Ok(_) => None,
        };
        if let Ok(mut said) = self.verdict.lock() {
            *said = verdict;
        }
        Ok(ServerCertVerified::assertion())
    }

    // (whoever shows a certificate has to hold its key all the same)
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.web.verify_tls12_signature(message, cert, signed)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.web.verify_tls13_signature(message, cert, signed)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.web.supported_verify_schemes()
    }
}

/// Whether this device can speak TLS here (`ultar_svckit::cpu::runs_graviola`).
pub fn possible() -> bool {
    ultar_svckit::cpu::runs_graviola()
}

/// The handshake over `way` with `host`: the connection inside, and what is wrong with the
/// certificate. The way comes back when there is no TLS.
pub fn enter<'a, S: Read + Write>(
    mut way: Wire<'a, S>,
    host: &str,
) -> Result<(Inside<'a, S>, Option<Cert>), Wire<'a, S>> {
    let Some((config, judge)) = config() else {
        return Err(way);
    };
    let name = ServerName::try_from(host.to_owned());
    let Some(mut tls) = name
        .ok()
        .and_then(|n| ClientConnection::new(config, n).ok())
    else {
        return Err(way);
    };
    while tls.is_handshaking() {
        if tls.complete_io(&mut way).is_err() {
            return Err(way);
        }
    }
    let verdict = judge.verdict.lock().ok().and_then(|said| *said);
    Ok((StreamOwned::new(tls, way), verdict))
}

fn config() -> Option<(Arc<ClientConfig>, Arc<Judge>)> {
    if !possible() {
        return None;
    }
    let provider = Arc::new(rustls_graviola::default_provider());
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let web = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone());
    let judge = Arc::new(Judge {
        web: web.build().ok()?,
        verdict: Mutex::new(None),
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .ok()?
        .dangerous()
        .with_custom_certificate_verifier(judge.clone())
        .with_no_client_auth();
    Some((Arc::new(config), judge))
}
