//! The sign-in to a network with 802.1X (OFFEN-PLAN 8.5), as this service sees it: packets to and
//! from `ultar-eapd`, which speaks EAP and TLS in a process without rights. Here nothing is read of
//! them but the frame around ([`eap_of`]).

use std::time::Duration;
use ultar_bus::messages::eap::{Begin, End, MasterKey, Packet, Said};
use ultar_bus::messages::net::{SignIn, SignInProblem};
use ultar_bus::Client;

/// Longest wait for the first answer: the service may have to start.
const BEGIN_WAIT: Duration = Duration::from_secs(8);
/// Longest wait for an answer to a packet.
const PACKET_WAIT: Duration = Duration::from_secs(4);

/// EAPOL: an EAP packet.
const EAP: u8 = 0;
/// EAPOL: "begin".
const START: u8 = 1;

/// The service that does the sign-in; tests put the protocol itself behind it.
pub trait Helper: Send {
    /// A new attempt; its number.
    fn begin(&mut self, sign_in: &SignIn) -> Result<u32, SignInProblem>;
    /// A packet of the server.
    fn packet(&mut self, session: u32, packet: Vec<u8>) -> Said;
    /// The attempt is over.
    fn end(&mut self, session: u32);
}

/// `ultar-eapd` over the bus. The calls wait, on the thread of the Wi-Fi or of the cables.
pub struct OverBus(pub Client);

impl Helper for OverBus {
    fn begin(&mut self, sign_in: &SignIn) -> Result<u32, SignInProblem> {
        let ask = Begin {
            sign_in: sign_in.clone(),
        };
        match self.0.call(&ask, BEGIN_WAIT) {
            Ok(b) => b
                .session
                .ok_or(b.problem.unwrap_or(SignInProblem::Incomplete)),
            Err(_) => Err(SignInProblem::NoService),
        }
    }

    fn packet(&mut self, session: u32, packet: Vec<u8>) -> Said {
        let ask = Packet { session, packet };
        self.0.call(&ask, PACKET_WAIT).unwrap_or(Said {
            problem: Some(SignInProblem::NoService),
            ..Said::default()
        })
    }

    fn end(&mut self, session: u32) {
        let _ = self.0.call(&End { session }, Duration::from_secs(1));
    }
}

/// No service at all: every sign-in ends at once.
pub struct Nobody;

impl Helper for Nobody {
    fn begin(&mut self, _: &SignIn) -> Result<u32, SignInProblem> {
        Err(SignInProblem::NoService)
    }
    fn packet(&mut self, _: u32, _: Vec<u8>) -> Said {
        Said::default()
    }
    fn end(&mut self, _: u32) {}
}

/// The EAP packet in an EAPOL frame (`None`: another frame).
pub fn eap_of(frame: &[u8]) -> Option<&[u8]> {
    let len = u16::from_be_bytes([*frame.get(2)?, *frame.get(3)?]) as usize;
    (frame[1] == EAP).then(|| frame.get(4..4 + len))?
}

/// An EAP packet as an EAPOL frame.
pub fn frame_of(packet: &[u8]) -> Vec<u8> {
    let mut f = vec![1, EAP, (packet.len() >> 8) as u8, packet.len() as u8];
    f.extend_from_slice(packet);
    f
}

/// The frame "I am here, begin".
pub const START_FRAME: [u8; 4] = [1, START, 0, 0];

/// Pauses in minutes after one refused sign-in, after two in a row, … A wrong password repeated every
/// minute locks the account (often after five within a quarter of an hour); one that was refused
/// because the server was starting is right a minute later.
const RESTS_MIN: [u64; 4] = [1, 10, 20, 30];

/// How long nothing is tried again by itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rest {
    times: usize,
    until: u64,
}

impl Rest {
    /// Refused once more at `now` (ms); when the next one may begin.
    pub fn refused(&mut self, now: u64) -> u64 {
        let minutes = RESTS_MIN[self.times.min(RESTS_MIN.len() - 1)];
        self.times += 1;
        self.until = now + minutes * 60_000;
        self.until
    }

    /// Whether it is still too early.
    pub fn lasts(&self, now: u64) -> bool {
        now < self.until
    }
}

/// What one packet of the server led to.
pub enum Went {
    /// Goes back (if there is something) and on.
    On(Option<Vec<u8>>),
    /// Signed in.
    Done(MasterKey),
    /// Over; this still goes back.
    Failed(SignInProblem, Option<Vec<u8>>),
}

/// One attempt after another with the same sign-in.
#[derive(Default)]
pub struct Attempt {
    session: Option<u32>,
}

impl Attempt {
    /// A packet of the server; the first one of an attempt opens a session.
    pub fn packet(&mut self, h: &mut dyn Helper, sign_in: &SignIn, packet: &[u8]) -> Went {
        let session = match self.session {
            Some(s) => s,
            None => match h.begin(sign_in) {
                Ok(s) => *self.session.insert(s),
                Err(p) => return Went::Failed(p, None),
            },
        };
        let said = h.packet(session, packet.to_vec());
        let answer = said.answer.as_deref().map(frame_of);
        if let Some(p) = said.problem {
            self.session = None;
            return Went::Failed(p, answer);
        }
        match said.key {
            Some(k) => {
                self.session = None;
                Went::Done(k)
            }
            None => Went::On(answer),
        }
    }

    /// Whether one runs.
    pub fn runs(&self) -> bool {
        self.session.is_some()
    }

    /// Gives up.
    pub fn end(&mut self, h: &mut dyn Helper) {
        if let Some(s) = self.session.take() {
            h.end(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_wrong_passwords_take_longer_than_an_hour() {
        let (mut r, mut now, mut tries) = (Rest::default(), 0, Vec::new());
        while now <= 7_200_000 {
            assert!(!r.lasts(now));
            tries.push(now / 60_000);
            let next = r.refused(now);
            assert!(r.lasts(next - 1));
            now = next;
        }
        assert_eq!(tries, [0, 1, 11, 31, 61, 91]);
    }

    #[test]
    fn frames_there_and_back() {
        assert_eq!(eap_of(&frame_of(&[1, 2, 0, 4])), Some(&[1, 2, 0, 4][..]));
        assert_eq!(eap_of(&START_FRAME), None);
        for bad in [&[][..], &[1, 0], &[1, 0, 0, 9, 1], &[2, 3, 0, 0]] {
            assert_eq!(eap_of(bad), None, "{bad:?}");
        }
    }
}
