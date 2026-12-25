//! The TLS connection inside EAP (RFC 5216 §2.1.5, §3): its bytes cut into fragments, each answered
//! by the other side, and the keys taken from it afterwards.

use crate::packet::{kind, MAX_PACKET};
use crate::profile::{Method, Profile, Reason};
use crate::verify::{self, Check};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{PrivateKeyDer, ServerName};
use rustls::{ClientConfig, ClientConnection, ProtocolVersion};
use std::io::{Read, Write};
use std::sync::Arc;
use zeroize::Zeroizing;

const LENGTH: u8 = 0x80;
const MORE: u8 = 0x40;
const START: u8 = 0x20;
/// Bytes of one message of the server: a chain of large certificates fits several times.
const MAX_MESSAGE: usize = 64 * 1024;
/// Payload of a fragment: behind the EAP header, the flags and the length.
const FRAGMENT: usize = MAX_PACKET - 10;

/// What a request did.
pub(crate) enum Moved {
    /// a piece of it: the answer goes on with this
    Piece(Vec<u8>),
    /// the whole message is there; what was in it for the inside of the tunnel (empty: only the
    /// handshake went on)
    Inside(Zeroizing<Vec<u8>>),
}

pub(crate) struct Tunnel {
    tls: ClientConnection,
    /// EAP type: also a part of the keys with TLS 1.3 (RFC 9427 §2.1)
    kind: u8,
    incoming: Vec<u8>,
    outgoing: Vec<u8>,
    sent: usize,
}

/// The crypto: Graviola where the processor has its instructions, else the portable one.
pub(crate) fn provider() -> CryptoProvider {
    if graviola_usable() {
        rustls_graviola::default_provider()
    } else {
        rustls_rustcrypto::provider()
    }
}

fn graviola_usable() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::is_x86_feature_detected as has;
        let carries = has!("adx") && has!("bmi1");
        carries && has!("aes") && has!("pclmulqdq") && has!("avx") && has!("avx2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

fn config(p: &Profile) -> Result<ClientConfig, Reason> {
    let provider = Arc::new(provider());
    let check = Check::new(&p.trust, provider.clone())?;
    let b = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| Reason::Profile)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(check));
    let mut c = match &p.method {
        Method::Tls { chain, key } => {
            let key = PrivateKeyDer::from_pem_slice(key.as_bytes()).map_err(|_| Reason::Profile)?;
            b.with_client_auth_cert(verify::certificates(chain), key)
                .map_err(|_| Reason::Profile)?
        }
        _ => b.with_no_client_auth(),
    };
    // every sign-in checks the certificate and the password anew
    c.resumption = rustls::client::Resumption::disabled();
    c.enable_sni = false;
    Ok(c)
}

impl Tunnel {
    pub fn new(p: &Profile) -> Result<Tunnel, Reason> {
        let kind = match p.method {
            Method::Tls { .. } => kind::TLS,
            Method::Peap { .. } => kind::PEAP,
            _ => kind::TTLS,
        };
        // (EAP names no server: the certificate's name is checked against the profile, `verify.rs`)
        let nobody = ServerName::try_from("eap.invalid").map_err(|_| Reason::Profile)?;
        let tls =
            ClientConnection::new(Arc::new(config(p)?), nobody).map_err(|_| Reason::Profile)?;
        Ok(Tunnel {
            tls,
            kind,
            incoming: Vec::new(),
            outgoing: Vec::new(),
            sent: 0,
        })
    }

    pub fn kind(&self) -> u8 {
        self.kind
    }

    /// Whether the handshake is over: from then on the certificate is checked and both sides have
    /// the keys.
    pub fn stands(&self) -> bool {
        !self.tls.is_handshaking()
    }

    pub fn newest(&self) -> bool {
        self.tls.protocol_version() == Some(ProtocolVersion::TLSv1_3)
    }

    /// The data of a request of this tunnel's type.
    pub fn receive(&mut self, data: &[u8]) -> Result<Moved, Reason> {
        let (&flags, mut rest) = data.split_first().ok_or(Reason::Protocol)?;
        if flags & LENGTH != 0 {
            let (len, r) = rest.split_first_chunk::<4>().ok_or(Reason::Protocol)?;
            if u32::from_be_bytes(*len) as usize > MAX_MESSAGE {
                return Err(Reason::Protocol);
            }
            rest = r;
        }
        if flags & START != 0 {
            self.incoming.clear();
        } else if self.sent < self.outgoing.len() {
            // the server took the last fragment of ours
            return Ok(Moved::Piece(self.fragment()));
        }
        if self.incoming.len() + rest.len() > MAX_MESSAGE {
            return Err(Reason::Protocol);
        }
        self.incoming.extend_from_slice(rest);
        if flags & MORE != 0 {
            return Ok(Moved::Piece(vec![0]));
        }
        let message = std::mem::take(&mut self.incoming);
        self.inside(&message).map(Moved::Inside)
    }

    /// Hands a whole message to TLS; returns what was inside.
    fn inside(&mut self, mut message: &[u8]) -> Result<Zeroizing<Vec<u8>>, Reason> {
        let mut plain = Zeroizing::new(Vec::new());
        while !message.is_empty() {
            if self
                .tls
                .read_tls(&mut message)
                .map_err(|_| Reason::Protocol)?
                == 0
            {
                break;
            }
            let state = self.tls.process_new_packets().map_err(|e| {
                self.collect(); // the alert: the server learns why
                verify::reason(&e)
            })?;
            let mut piece = Zeroizing::new(vec![0; state.plaintext_bytes_to_read()]);
            self.tls
                .reader()
                .read_exact(&mut piece)
                .map_err(|_| Reason::Protocol)?;
            plain.extend_from_slice(&piece);
        }
        Ok(plain)
    }

    /// Puts `data` into the tunnel.
    pub fn say(&mut self, data: &[u8]) -> Result<(), Reason> {
        self.tls
            .writer()
            .write_all(data)
            .map_err(|_| Reason::Protocol)
    }

    /// Takes what TLS wants to send.
    fn collect(&mut self) {
        if self.sent == self.outgoing.len() {
            self.outgoing.clear();
            self.sent = 0;
        }
        while self.tls.wants_write() {
            if self.tls.write_tls(&mut self.outgoing).is_err() {
                return;
            }
        }
    }

    /// The data of the answer: the first fragment of what there is to say; nothing: an
    /// acknowledgement.
    pub fn answer(&mut self) -> Vec<u8> {
        self.collect();
        self.fragment()
    }

    fn fragment(&mut self) -> Vec<u8> {
        let left = &self.outgoing[self.sent..];
        let n = left.len().min(FRAGMENT);
        let mut flags = 0;
        let mut out = vec![0];
        if self.sent == 0 && left.len() > n {
            flags |= LENGTH;
            out.extend_from_slice(&(left.len() as u32).to_be_bytes());
        }
        if left.len() > n {
            flags |= MORE;
        }
        out[0] = flags;
        out.extend_from_slice(&left[..n]);
        self.sent += n;
        out
    }

    /// 128 bytes both sides know: the first half is the key for the network (`MSK`).
    pub fn key_material(&self) -> Result<Zeroizing<[u8; 128]>, Reason> {
        let own_type = [self.kind];
        let (label, context): (&[u8], Option<&[u8]>) = match (self.newest(), self.kind) {
            (true, _) => (b"EXPORTER_EAP_TLS_Key_Material", Some(&own_type)),
            (false, kind::TTLS) => (b"ttls keying material", None),
            (false, _) => (b"client EAP encryption", None),
        };
        self.export([0; 128], label, context).map(Zeroizing::new)
    }

    /// The challenge both sides take instead of sending one (RFC 5281 §11.1, RFC 9427 §2.3).
    pub fn challenge(&self) -> Result<[u8; 17], Reason> {
        self.export([0; 17], b"ttls challenge", None)
    }

    fn export<const N: usize>(
        &self,
        out: [u8; N],
        label: &[u8],
        context: Option<&[u8]>,
    ) -> Result<[u8; N], Reason> {
        self.tls
            .export_keying_material(out, label, context)
            .map_err(|_| Reason::Protocol)
    }
}
