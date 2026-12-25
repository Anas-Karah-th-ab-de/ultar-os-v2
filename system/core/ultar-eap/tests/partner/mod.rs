//! The other side of a sign-in, for tests: an authentication server (EAP-TLS, PEAP with MS-CHAPv2,
//! EAP-TTLS), with certificates it makes itself. Checked against `wpa_supplicant`
//! (`tools/kern-test/eap-partner.sh`), so that this crate's peer is not only right towards its own
//! author.
#![allow(dead_code)]

use rcgen::{BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::WebPkiClientVerifier;
use rustls::{
    ProtocolVersion, RootCertStore, ServerConfig, ServerConnection, SupportedProtocolVersion,
};
use std::io::{Read, Write};
use std::sync::Arc;
use ultar_eap::avp::{self, MICROSOFT};
use ultar_eap::mschap;
use ultar_eap::packet::{end, kind, packet, Packet, FAILURE, REQUEST, RESPONSE, SUCCESS};

pub const TLS12: &[&SupportedProtocolVersion] = &[&rustls::version::TLS12];
pub const TLS13: &[&SupportedProtocolVersion] = &[&rustls::version::TLS13];

/// An authority and what it signed, all PEM.
pub struct Certificates {
    pub authority: String,
    pub server: String,
    pub server_key: String,
    pub device: String,
    pub device_key: String,
}

impl Certificates {
    /// The server's certificate is for `name`; `old`: its time is over.
    pub fn make(name: &str, old: bool) -> Certificates {
        let mut ca = CertificateParams::new(vec![]).unwrap();
        ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca.distinguished_name
            .push(DnType::CommonName, "Test Authority");
        let ca_key = KeyPair::generate().unwrap();
        let ca = ca.self_signed(&ca_key).unwrap();
        let sign = |names: Vec<String>, common: &str, purpose, old: bool| {
            let mut p = CertificateParams::new(names).unwrap();
            p.distinguished_name.push(DnType::CommonName, common);
            p.extended_key_usages = vec![purpose];
            if old {
                p.not_before = rcgen::date_time_ymd(2020, 1, 1);
                p.not_after = rcgen::date_time_ymd(2021, 1, 1);
            }
            let key = KeyPair::generate().unwrap();
            (
                p.signed_by(&key, &ca, &ca_key).unwrap().pem(),
                key.serialize_pem(),
            )
        };
        let (to_serve, to_ask) = (
            ExtendedKeyUsagePurpose::ServerAuth,
            ExtendedKeyUsagePurpose::ClientAuth,
        );
        let (server, server_key) = sign(vec![name.into()], name, to_serve, old);
        let (device, device_key) = sign(vec![], "device-7", to_ask, false);
        Certificates {
            authority: ca.pem(),
            server,
            server_key,
            device,
            device_key,
        }
    }
}

/// What the server wants.
#[derive(Clone)]
pub struct Wish {
    /// `kind::TLS`, `kind::PEAP` or `kind::TTLS`
    pub kind: u8,
    pub user: String,
    pub password: String,
    pub versions: &'static [&'static SupportedProtocolVersion],
    /// PEAP: the sign-in is bound to the tunnel
    pub bind: bool,
    /// bytes of TLS in one packet
    pub fragment: usize,
    /// says it knows the password without knowing it
    pub impostor: bool,
}

impl Wish {
    pub fn new(kind: u8) -> Wish {
        Wish {
            kind,
            user: "mona@firma.example".into(),
            password: "Sesam öffne dich".into(),
            versions: TLS13,
            bind: true,
            fragment: 1000,
            impostor: false,
        }
    }
}

/// Where the inner conversation is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Inner {
    Begin,
    Name,
    Challenge([u8; 16]),
    Said,
    Result,
    Over,
}

pub struct Server {
    wish: Wish,
    tls: ServerConnection,
    id: u8,
    incoming: Vec<u8>,
    outgoing: Vec<u8>,
    sent: usize,
    begun: bool,
    inner: Inner,
    session: Option<[u8; 32]>,
    /// the name said before the tunnel stood
    pub outer: Option<String>,
    /// signed in: the key
    pub key: Option<Vec<u8>>,
    pub refused: bool,
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> Vec<u8> {
    use hmac::{Hmac, KeyInit, Mac};
    let mut m = Hmac::<sha1::Sha1>::new_from_slice(key).unwrap();
    parts.iter().for_each(|p| m.update(p));
    m.finalize().into_bytes().to_vec()
}

/// MS-PEAP §3.1.5.5.2.1, written down a second time.
fn prf_plus(key: &[u8], seed: &[u8], n: usize) -> Vec<u8> {
    let (mut out, mut last, mut i) = (vec![], vec![], 0u8);
    while out.len() < n {
        i += 1;
        last = hmac(key, &[&last, seed, &[i, 0, 0]]);
        out.extend_from_slice(&last);
    }
    out.truncate(n);
    out
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::getrandom(&mut b).unwrap();
    b
}

impl Server {
    pub fn new(wish: Wish, c: &Certificates) -> Server {
        let provider = Arc::new(rustls_graviola::default_provider());
        let certs = |pem: &str| -> Vec<CertificateDer<'static>> {
            let all = CertificateDer::pem_slice_iter(pem.as_bytes());
            all.map(Result::unwrap).collect()
        };
        let b = ServerConfig::builder_with_provider(provider.clone());
        let b = b.with_protocol_versions(wish.versions).unwrap();
        let b = if wish.kind == kind::TLS {
            let mut roots = RootCertStore::empty();
            roots.add_parsable_certificates(certs(&c.authority));
            let asks = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider);
            b.with_client_cert_verifier(asks.build().unwrap())
        } else {
            b.with_no_client_auth()
        };
        let key = PrivateKeyDer::from_pem_slice(c.server_key.as_bytes()).unwrap();
        let mut config = b.with_single_cert(certs(&c.server), key).unwrap();
        config.send_tls13_tickets = 0;
        Server {
            wish,
            tls: ServerConnection::new(Arc::new(config)).unwrap(),
            id: 1,
            incoming: vec![],
            outgoing: vec![],
            sent: 0,
            begun: false,
            inner: Inner::Begin,
            session: None,
            outer: None,
            key: None,
            refused: false,
        }
    }

    /// The first packet: "who are you?"
    pub fn begin(&self) -> Vec<u8> {
        packet(REQUEST, self.id, kind::IDENTITY, &[])
    }

    /// The device's packet; returns the next one of the server. `None`: it does not belong here.
    pub fn receive(&mut self, bytes: &[u8]) -> Option<Vec<u8>> {
        let p = Packet::parse(bytes).filter(|p| p.code == RESPONSE && p.id == self.id)?;
        self.id = self.id.wrapping_add(1);
        match p.kind {
            kind::IDENTITY if !self.begun => {
                self.outer = Some(String::from_utf8_lossy(p.data).into_owned());
                self.begun = true;
                Some(packet(REQUEST, self.id, self.wish.kind, &[0x20]))
            }
            k if k == self.wish.kind => Some(self.method(p.data)),
            _ => Some(self.refuse()),
        }
    }

    fn refuse(&mut self) -> Vec<u8> {
        self.refused = true;
        end(FAILURE, self.id)
    }

    fn method(&mut self, data: &[u8]) -> Vec<u8> {
        let flags = data[0];
        let rest = &data[if flags & 0x80 != 0 { 5 } else { 1 }..];
        if self.sent < self.outgoing.len() {
            return self.fragment();
        }
        self.incoming.extend_from_slice(rest);
        if flags & 0x40 != 0 {
            return packet(REQUEST, self.id, self.wish.kind, &[0]);
        }
        let message = std::mem::take(&mut self.incoming);
        let mut left = &message[..];
        let mut plain = vec![];
        while !left.is_empty() {
            self.tls.read_tls(&mut left).unwrap();
            let Ok(state) = self.tls.process_new_packets() else {
                return self.refuse();
            };
            let mut piece = vec![0; state.plaintext_bytes_to_read()];
            self.tls.reader().read_exact(&mut piece).unwrap();
            plain.extend(piece);
        }
        if !self.tls.is_handshaking() {
            if let Some(last) = self.inside(&plain) {
                return last;
            }
        }
        self.outgoing.clear();
        self.sent = 0;
        while self.tls.wants_write() {
            self.tls.write_tls(&mut self.outgoing).unwrap();
        }
        self.fragment()
    }

    fn fragment(&mut self) -> Vec<u8> {
        let left = &self.outgoing[self.sent..];
        let n = left.len().min(self.wish.fragment);
        let mut data = vec![if left.len() > n { 0x40 } else { 0 }];
        if self.sent == 0 && left.len() > n {
            data[0] |= 0x80;
            data.extend((left.len() as u32).to_be_bytes());
        }
        data.extend_from_slice(&left[..n]);
        self.sent += n;
        packet(REQUEST, self.id, self.wish.kind, &data)
    }

    fn say(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        self.tls.writer().write_all(data).unwrap();
        None
    }

    fn material(&self) -> [u8; 128] {
        let new = self.tls.protocol_version() == Some(ProtocolVersion::TLSv1_3);
        let context = [self.wish.kind];
        let (label, context): (&[u8], Option<&[u8]>) = match (new, self.wish.kind) {
            (true, _) => (b"EXPORTER_EAP_TLS_Key_Material", Some(&context)),
            (_, kind::TTLS) => (b"ttls keying material", None),
            _ => (b"client EAP encryption", None),
        };
        self.tls
            .export_keying_material([0; 128], label, context)
            .unwrap()
    }

    fn accept(&mut self, key: &[u8]) -> Option<Vec<u8>> {
        self.key = Some(key[..64].to_vec());
        Some(end(SUCCESS, self.id))
    }

    /// The tunnel stands. `Some`: the last packet.
    fn inside(&mut self, plain: &[u8]) -> Option<Vec<u8>> {
        let step = self.inner;
        match (self.wish.kind, step) {
            (kind::TLS, Inner::Begin) => {
                self.inner = Inner::Said;
                let new = self.tls.protocol_version() == Some(ProtocolVersion::TLSv1_3);
                new.then(|| self.say(&[0])).flatten()
            }
            (kind::TLS, _) => {
                let k = self.material();
                self.accept(&k)
            }
            (kind::TTLS, _) => self.ttls(plain),
            // our Finished first (TLS 1.2)
            (_, Inner::Begin) if plain.is_empty() && self.tls.wants_write() => None,
            (_, Inner::Begin) => {
                self.inner = Inner::Name;
                self.say(&[kind::IDENTITY])
            }
            _ => self.peap(plain),
        }
    }

    fn ttls(&mut self, plain: &[u8]) -> Option<Vec<u8>> {
        if plain.is_empty() {
            if self.inner == Inner::Said {
                let k = self.material();
                return self.accept(&k);
            }
            return None;
        }
        let name = avp::find(plain, 0, avp::USER_NAME).unwrap_or_default();
        if name != self.wish.user.as_bytes() {
            return Some(self.refuse());
        }
        if let Some(p) = avp::find(plain, 0, avp::USER_PASSWORD) {
            let said: Vec<u8> = p.iter().copied().take_while(|b| *b != 0).collect();
            if said != self.wish.password.as_bytes() {
                return Some(self.refuse());
            }
            let k = self.material();
            return self.accept(&k);
        }
        let given = self
            .tls
            .export_keying_material([0; 17], b"ttls challenge", None);
        let given: [u8; 17] = given.unwrap();
        let (r, c) = (
            avp::find(plain, MICROSOFT, avp::MS_CHAP2_RESPONSE).unwrap(),
            avp::find(plain, MICROSOFT, avp::MS_CHAP_CHALLENGE).unwrap(),
        );
        assert_eq!(
            (c, r[0], r.len()),
            (&given[..16], given[16], 50),
            "the challenge both take"
        );
        let server: [u8; 16] = given[..16].try_into().unwrap();
        let Some(proof) = self.check(&r[2..18], &server, &r[26..50]) else {
            return Some(self.refuse());
        };
        self.inner = Inner::Said;
        let mut out = vec![];
        avp::put(
            &mut out,
            MICROSOFT,
            avp::MS_CHAP2_SUCCESS,
            &[&[r[0]], proof.as_bytes()].concat(),
        );
        self.say(&out)
    }

    /// Whether the device's answer shows the password; then what shows that this side knows it too.
    fn check(&mut self, peer: &[u8], server: &[u8; 16], said: &[u8]) -> Option<String> {
        let hash = mschap::password_hash(&self.wish.password);
        let peer: [u8; 16] = peer.try_into().unwrap();
        let right = mschap::response(&hash, &peer, server, &self.wish.user);
        if self.wish.impostor {
            return Some(format!("S={}", "0".repeat(40)));
        }
        if said != right {
            return None;
        }
        self.session = Some(*mschap::session_key(&hash, &right));
        Some(mschap::server_proof(
            &hash,
            &right,
            &peer,
            server,
            &self.wish.user,
        ))
    }

    fn peap(&mut self, plain: &[u8]) -> Option<Vec<u8>> {
        match self.inner {
            Inner::Name => {
                if plain != [&[kind::IDENTITY], self.wish.user.as_bytes()].concat() {
                    return Some(self.refuse());
                }
                let c = random::<16>();
                self.inner = Inner::Challenge(c);
                let mut out = vec![kind::MSCHAPV2, 1, 9, 0, 27, 16];
                out.extend(c);
                out.extend(b"radius");
                self.say(&out)
            }
            Inner::Challenge(c) => {
                assert_eq!(plain[..3], [kind::MSCHAPV2, 2, 9]);
                assert_eq!((plain[5], plain.len()), (49, 55 + self.wish.user.len()));
                assert_eq!(plain[55..], *self.wish.user.as_bytes());
                self.inner = Inner::Said;
                match self.check(&plain[6..22], &c, &plain[30..54]) {
                    Some(proof) => {
                        let text = format!("{proof} M=OK");
                        let len = (4 + text.len()) as u16;
                        let head = [kind::MSCHAPV2, 3, 9];
                        self.say(&[&head[..], &len.to_be_bytes(), text.as_bytes()].concat())
                    }
                    None => {
                        let text = b"E=691 R=0 C=00000000000000000000000000000000 V=3 M=no";
                        let len = (4 + text.len()) as u16;
                        self.say(&[&[kind::MSCHAPV2, 4, 9][..], &len.to_be_bytes(), text].concat())
                    }
                }
            }
            Inner::Said => {
                let good = plain == [kind::MSCHAPV2, 3];
                self.inner = Inner::Result;
                let mut data = vec![0x80, 3, 0, 2, 0, if good { 1 } else { 2 }];
                if good && self.wish.bind {
                    data.extend(self.binding(0, &random::<32>()));
                }
                self.say(&packet(REQUEST, self.id, kind::TLV, &data))
            }
            Inner::Result => self.peap_result(plain),
            _ => Some(self.refuse()),
        }
    }

    /// The device's word on the result, with its half of the binding.
    fn peap_result(&mut self, plain: &[u8]) -> Option<Vec<u8>> {
        self.inner = Inner::Over;
        let before = self.id.wrapping_sub(1);
        let p = Packet::parse(plain).filter(|p| p.kind == kind::TLV && p.id == before);
        if p.is_none_or(|p| !p.data.starts_with(&[0x80, 3, 0, 2, 0, 1])) {
            return Some(self.refuse());
        }
        let data = p.unwrap().data;
        if !self.wish.bind {
            let k = self.material();
            return self.accept(&k);
        }
        let nonce: [u8; 32] = data[14..46].try_into().unwrap();
        assert_eq!(
            data[6..],
            self.binding(1, &nonce)[..],
            "the device's binding"
        );
        let ipmk = self.compound();
        let key = prf_plus(&ipmk[..40], b"Session Key Generating Function\0", 128);
        self.accept(&key)
    }

    fn compound(&self) -> Vec<u8> {
        let seed = [&b"Inner Methods Compound Keys"[..], &self.session.unwrap()].concat();
        prf_plus(&self.material()[..40], &seed, 60)
    }

    fn binding(&self, kind_of: u8, nonce: &[u8; 32]) -> Vec<u8> {
        let mut b = vec![0, 12, 0, 56, 0, 0, 0, kind_of];
        b.extend(nonce);
        let mac = hmac(&self.compound()[40..], &[&b, &[0; 20], &[kind::PEAP]]);
        b.extend(mac);
        b
    }
}
