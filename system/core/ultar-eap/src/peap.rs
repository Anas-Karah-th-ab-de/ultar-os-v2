//! Inside a PEAP tunnel (version 0, MS-PEAP): a second EAP conversation without packet headers, in
//! it MS-CHAPv2, and at the end the result, bound to the tunnel.

use crate::mschap;
use crate::packet::{kind, packet, Packet, REQUEST, RESPONSE};
use crate::profile::Reason;
use crate::Random;
use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// Attributes of the type [`kind::TLV`]: number (with "mandatory" in front) and length.
const RESULT: u16 = 3;
const BINDING: u16 = 12;
const MANDATORY: u16 = 0x8000;
const SUCCESS: u16 = 1;
const FAILURE: u16 = 2;
/// A binding: head, version, received version, kind, nonce, MAC.
const BINDING_LEN: usize = 60;
const MAC_AT: usize = 40;

/// HMAC-SHA1 over `parts`.
fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 20] {
    let Ok(mut m) = Hmac::<Sha1>::new_from_slice(key) else {
        return [0; 20]; // (every length is a key)
    };
    parts.iter().for_each(|p| m.update(p));
    m.finalize().into_bytes().into()
}

/// MS-PEAP §3.1.5.5.2.1: `out` filled from `key`, `label` and `seed`.
fn prf_plus(key: &[u8], label: &[u8], seed: &[u8], out: &mut [u8]) {
    let mut last = Zeroizing::new(Vec::new());
    for (n, piece) in out.chunks_mut(20).enumerate() {
        *last = hmac(key, &[&last, label, seed, &[n as u8 + 1, 0, 0]]).to_vec();
        piece.copy_from_slice(&last[..piece.len()]);
    }
}

/// The keys that tie the inner sign-in to the tunnel (§3.1.5.5.2.2): someone who passes the inner
/// conversation on from another tunnel cannot make them.
struct Bound {
    compound: Zeroizing<[u8; 60]>,
}

impl Bound {
    fn new(tunnel: &[u8; 128], inner: &[u8; 32]) -> Bound {
        let mut compound = Zeroizing::new([0; 60]);
        prf_plus(
            &tunnel[..40],
            b"Inner Methods Compound Keys",
            inner,
            &mut *compound,
        );
        Bound { compound }
    }

    fn mac(&self, binding: &[u8]) -> [u8; 20] {
        hmac(&self.compound[40..], &[binding, &[0; 20], &[kind::PEAP]])
    }

    fn session(&self) -> Zeroizing<[u8; 64]> {
        let mut all = Zeroizing::new([0u8; 128]);
        // (the label ends with a zero byte here, as Windows does it)
        prf_plus(
            &self.compound[..40],
            b"Session Key Generating Function",
            &[0],
            &mut *all,
        );
        let mut out = Zeroizing::new([0; 64]);
        out.copy_from_slice(&all[..64]);
        out
    }
}

/// How far the inner conversation is.
enum State {
    Begin,
    /// answered the challenge: what the server has to say to show that it knows the password, and
    /// the key
    Answered {
        proof: String,
        key: Zeroizing<[u8; 32]>,
    },
    /// the server showed it
    Known {
        key: Zeroizing<[u8; 32]>,
    },
    Refused,
    Done {
        key: Option<Zeroizing<[u8; 64]>>,
    },
}

pub(crate) struct Peap {
    identity: String,
    hash: Zeroizing<[u8; 16]>,
    state: State,
}

impl Peap {
    pub fn new(identity: &str, password: &str) -> Peap {
        Peap {
            identity: identity.to_owned(),
            hash: mschap::password_hash(password),
            state: State::Begin,
        }
    }

    pub fn done(&self) -> bool {
        matches!(self.state, State::Done { .. })
    }

    pub fn refused(&self) -> bool {
        matches!(self.state, State::Refused)
    }

    /// The key for the network, if the server bound the sign-in to the tunnel; else the tunnel's
    /// own counts.
    pub fn bound_key(&self) -> Option<&[u8; 64]> {
        match &self.state {
            State::Done { key } => key.as_deref(),
            _ => None,
        }
    }

    /// A packet of the server inside the tunnel; `tunnel`: the tunnel's key material. Returns what
    /// goes back.
    pub fn receive(
        &mut self,
        plain: &[u8],
        tunnel: &[u8; 128],
        random: &mut Random,
    ) -> Result<Vec<u8>, Reason> {
        // the end of a PEAP conversation comes as a whole packet, some servers also send the first
        // request so
        let asks_name = |p: &Packet| p.kind == kind::IDENTITY && p.data.is_empty();
        let whole = |p: &Packet| p.code == REQUEST && (p.kind == kind::TLV || asks_name(p));
        if let Some(p) = Packet::parse(plain).filter(whole) {
            if p.kind == kind::TLV {
                let answer = self.result(p.data, tunnel)?;
                return Ok(packet(RESPONSE, p.id, kind::TLV, &answer));
            }
            return Ok(self.name());
        }
        let (&kind, data) = plain.split_first().ok_or(Reason::Protocol)?;
        match kind {
            kind::IDENTITY => Ok(self.name()),
            kind::MSCHAPV2 => self.mschap(data, random),
            _ => Ok(vec![kind::NAK, kind::MSCHAPV2]),
        }
    }

    fn name(&self) -> Vec<u8> {
        [&[kind::IDENTITY], self.identity.as_bytes()].concat()
    }

    /// EAP-MSCHAPv2: operation, number, length, value.
    fn mschap(&mut self, data: &[u8], random: &mut Random) -> Result<Vec<u8>, Reason> {
        let (head, value) = data.split_first_chunk::<4>().ok_or(Reason::Protocol)?;
        match head[0] {
            1 => {
                let server = value.get(1..17).and_then(|v| v.try_into().ok());
                self.challenge(head[1], server.ok_or(Reason::Protocol)?, random)
            }
            3 => {
                let State::Answered { proof, key } = &self.state else {
                    return Err(Reason::Protocol);
                };
                let said = value.get(..proof.len()).unwrap_or_default();
                if !bool::from(said.ct_eq(proof.as_bytes())) {
                    return Err(Reason::Impostor);
                }
                self.state = State::Known { key: key.clone() };
                Ok(vec![kind::MSCHAPV2, 3])
            }
            4 => {
                self.state = State::Refused;
                Ok(vec![kind::MSCHAPV2, 4])
            }
            _ => Err(Reason::Protocol),
        }
    }

    fn challenge(
        &mut self,
        number: u8,
        server: &[u8; 16],
        random: &mut Random,
    ) -> Result<Vec<u8>, Reason> {
        let mut own = [0; 16];
        if !random(&mut own) {
            return Err(Reason::Protocol);
        }
        let response = mschap::response(&self.hash, &own, server, &self.identity);
        self.state = State::Answered {
            proof: mschap::server_proof(&self.hash, &response, &own, server, &self.identity),
            key: mschap::session_key(&self.hash, &response),
        };
        let len = 54 + self.identity.len() as u16;
        let mut out = vec![kind::MSCHAPV2, 2, number, (len >> 8) as u8, len as u8, 49];
        out.extend_from_slice(&own);
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&response);
        out.push(0);
        out.extend_from_slice(self.identity.as_bytes());
        Ok(out)
    }

    /// The result of the inner conversation, and what binds it to the tunnel.
    fn result(&mut self, mut all: &[u8], tunnel: &[u8; 128]) -> Result<Vec<u8>, Reason> {
        let (mut result, mut binding) = (None, None);
        while let Some((head, rest)) = all.split_first_chunk::<4>() {
            let number = u16::from_be_bytes([head[0], head[1]]) & 0x3fff;
            let len = u16::from_be_bytes([head[2], head[3]]) as usize;
            let value = rest.get(..len).ok_or(Reason::Protocol)?;
            match number {
                RESULT if len == 2 => result = Some(u16::from_be_bytes([value[0], value[1]])),
                BINDING if len == BINDING_LEN - 4 => binding = all.first_chunk::<BINDING_LEN>(),
                _ => {}
            }
            all = &rest[len..];
        }
        let say = |r: u16| [MANDATORY | RESULT, 2, r].map(u16::to_be_bytes).concat();
        if result != Some(SUCCESS) {
            self.state = State::Refused;
            return Ok(say(FAILURE));
        }
        // (a server that says "success" without having shown that it knows the password is none)
        let State::Known { key } = &self.state else {
            return Err(Reason::Impostor);
        };
        let mut answer = say(SUCCESS);
        let mut session = None;
        if let Some(b) = binding {
            let bound = Bound::new(tunnel, key);
            if !bool::from(b[MAC_AT..].ct_eq(&bound.mac(&b[..MAC_AT]))) {
                return Err(Reason::Impostor);
            }
            let mut own = *b;
            // reserved, version, received version, "a response"
            own[4..8].copy_from_slice(&[0, 0, 0, 1]);
            let mac = bound.mac(&own[..MAC_AT]);
            own[MAC_AT..].copy_from_slice(&mac);
            answer.extend_from_slice(&own);
            session = Some(bound.session());
        }
        self.state = State::Done { key: session };
        Ok(answer)
    }
}
