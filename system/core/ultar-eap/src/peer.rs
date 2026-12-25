//! The device's side of a sign-in: one packet of the server in, one out (RFC 3748, RFC 4137).

use crate::packet::{kind, packet, Packet, FAILURE, REQUEST, RESPONSE, SUCCESS};
use crate::peap::Peap;
use crate::profile::{Method, Profile, Reason};
use crate::ttls::Ttls;
use crate::tunnel::{Moved, Tunnel};
use crate::Random;
use zeroize::Zeroizing;

/// The key both ends of the network connection know after the sign-in (`MSK`); its first half is
/// the PMK of a Wi-Fi network.
pub type Key = Zeroizing<[u8; 64]>;

/// What a packet of the server led to.
pub enum Step {
    /// this goes back
    Answer(Vec<u8>),
    /// signed in
    Done(Key),
    /// over, without success
    Failed(Reason),
    /// nothing to do: a packet that does not belong here
    Nothing,
}

enum Inner {
    Tls {
        /// the server showed that it is satisfied
        done: bool,
    },
    Peap(Box<Peap>),
    Ttls(Box<Ttls>),
}

/// One sign-in, from the first request to the success.
pub struct Peer {
    outer: String,
    tunnel: Tunnel,
    inner: Inner,
    random: Random,
    /// the method began: from then on no other is spoken about
    begun: bool,
    failed: Option<Reason>,
    /// the last request and the answer to it: a repeated request gets the same one (RFC 3748 §4.1)
    last: Option<(Vec<u8>, Vec<u8>)>,
}

impl Peer {
    /// `random`: fills with random bytes, `false` if it cannot.
    pub fn new(profile: &Profile, random: Random) -> Result<Peer, Reason> {
        let id = &profile.identity;
        let inner = match &profile.method {
            Method::Tls { .. } => Inner::Tls { done: false },
            Method::Peap { password } => Inner::Peap(Box::new(Peap::new(id, password))),
            Method::TtlsPap { password } => Inner::Ttls(Ttls::new(id, password, false).into()),
            Method::TtlsMschapV2 { password } => Inner::Ttls(Ttls::new(id, password, true).into()),
        };
        Ok(Peer {
            outer: profile.outer_identity(),
            tunnel: Tunnel::new(profile)?,
            inner,
            random,
            begun: false,
            failed: None,
            last: None,
        })
    }

    /// Why this sign-in cannot succeed any more. The answer that tells the server goes out first.
    pub fn failed(&self) -> Option<Reason> {
        self.failed
    }

    /// A packet of the server.
    pub fn receive(&mut self, bytes: &[u8]) -> Step {
        let Some(p) = Packet::parse(bytes) else {
            return Step::Nothing;
        };
        match p.code {
            // a success before this side is satisfied is none (RFC 3748 §4.2): anybody can send
            // four bytes
            SUCCESS if self.failed.is_none() && self.done() => match self.key() {
                Ok(k) => Step::Done(k),
                Err(r) => Step::Failed(r),
            },
            SUCCESS => Step::Nothing,
            FAILURE => Step::Failed(self.failed.unwrap_or(Reason::Refused)),
            REQUEST => self.request(bytes, &p),
            _ => Step::Nothing,
        }
    }

    fn request(&mut self, bytes: &[u8], p: &Packet) -> Step {
        if let Some((_, answer)) = self.last.as_ref().filter(|(asked, _)| asked == bytes) {
            return Step::Answer(answer.clone());
        }
        let own = self.tunnel.kind();
        let answer = match p.kind {
            kind::IDENTITY if !self.begun => {
                packet(RESPONSE, p.id, kind::IDENTITY, self.outer.as_bytes())
            }
            kind::NOTIFICATION => packet(RESPONSE, p.id, kind::NOTIFICATION, &[]),
            k if k == own => {
                self.begun = true;
                let data = self.method(p.data).unwrap_or_else(|r| {
                    self.failed = self.failed.or(Some(r));
                    // the server learns of it: an alert, if TLS has one to give
                    self.tunnel.answer()
                });
                packet(RESPONSE, p.id, own, &data)
            }
            _ if self.begun => return Step::Nothing,
            _ => packet(RESPONSE, p.id, kind::NAK, &[own]),
        };
        self.last = Some((bytes.to_vec(), answer.clone()));
        Step::Answer(answer)
    }

    /// The data of a request of our method; returns the data of the answer.
    fn method(&mut self, data: &[u8]) -> Result<Vec<u8>, Reason> {
        if let Some(r) = self.failed {
            return Err(r);
        }
        let plain = match self.tunnel.receive(data)? {
            Moved::Piece(p) => return Ok(p),
            Moved::Inside(plain) => plain,
        };
        if self.tunnel.stands() {
            let say = self.inside(&plain)?;
            if let Some(say) = say {
                self.tunnel.say(&say)?;
            }
            let refused = match &self.inner {
                Inner::Tls { .. } => false,
                Inner::Peap(p) => p.refused(),
                Inner::Ttls(t) => t.refused(),
            };
            if refused {
                self.failed = Some(Reason::Refused);
            }
        }
        Ok(self.tunnel.answer())
    }

    /// The tunnel stands; `plain` came through it.
    fn inside(&mut self, plain: &[u8]) -> Result<Option<Vec<u8>>, Reason> {
        match &mut self.inner {
            // TLS 1.3 ends with this device's message: the server says "accepted" with one zero
            // byte (RFC 9190 §2.1.1)
            Inner::Tls { done } => {
                *done |= !self.tunnel.newest() || plain == [0];
                Ok(None)
            }
            Inner::Peap(_) if plain.is_empty() => Ok(None),
            Inner::Peap(p) => {
                let material = self.tunnel.key_material()?;
                p.receive(plain, &material, &mut self.random).map(Some)
            }
            Inner::Ttls(t) => t.receive(plain, &self.tunnel, &mut self.random),
        }
    }

    fn done(&self) -> bool {
        self.tunnel.stands()
            && match &self.inner {
                Inner::Tls { done } => *done,
                Inner::Peap(p) => p.done(),
                Inner::Ttls(t) => t.done(),
            }
    }

    fn key(&self) -> Result<Key, Reason> {
        let mut key = Key::new([0; 64]);
        match &self.inner {
            Inner::Peap(p) if p.bound_key().is_some() => {
                key.copy_from_slice(p.bound_key().ok_or(Reason::Protocol)?);
            }
            _ => key.copy_from_slice(&self.tunnel.key_material()?[..64]),
        }
        Ok(key)
    }
}
