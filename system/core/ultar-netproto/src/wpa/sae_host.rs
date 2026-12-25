//! SAE, the password exchange of WPA3-Personal, as the access point does it (IEEE 802.11-2016
//! 12.4.8.6, infrastructure): any station may begin one, several at a time. The arithmetic is
//! [`super::Sae`]; here is who is answered with what.
//!
//! * A commit is answered with the access point's own. Its confirm goes out only when the station's
//!   confirm has proven the password.
//! * With [`BUSY`] unfinished exchanges a station has to show that it hears what is sent to its
//!   address (anti-clogging token, 12.4.6) before anything is computed for it: made-up addresses
//!   cost nothing.
//! * An exchange that is not finished after [`LASTS`] is forgotten; a finished one is kept as long,
//!   for a station that did not hear the last answer.

use super::keys::{hmac_sha256, Pmk};
use super::sae::{SaeStep, GROUP, STATUS_TOKEN_REQUIRED};
use super::{Sae, WpaError};
use crate::Mac;
use std::collections::BTreeMap;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// So many unfinished exchanges are taken without a token.
pub const BUSY: usize = 5;
/// And so many at all.
pub const MOST: usize = 64;
/// How long an exchange is kept (ms).
pub const LASTS: u64 = 10_000;

/// Status "unspecified failure".
const STATUS_FAILURE: u16 = 1;
/// Status "challenge failure": another password.
const STATUS_CHALLENGE: u16 = 15;
/// Status "unsupported finite cyclic group".
const STATUS_GROUP: u16 = 77;
/// A commit without a token: group, scalar, element.
const COMMIT: usize = 98;

/// What the access point does after a frame.
#[derive(Debug, PartialEq, Eq)]
pub enum HostStep {
    /// Send the station an authentication frame (algorithm 3) with these fields.
    Send {
        /// Transaction sequence number.
        transaction: u16,
        /// Status code.
        status: u16,
        /// The body after them.
        body: Vec<u8>,
    },
    /// The station knows the password: send it this confirm (transaction 2, status 0), then it
    /// may associate with this key.
    Accepted {
        /// The confirm.
        body: Vec<u8>,
        /// The key for the 4-way handshake.
        pmk: Pmk,
        /// Its name.
        pmkid: [u8; 16],
    },
    /// Nothing.
    Quiet,
}

struct Exchange {
    sae: Sae,
    /// The station's commit and this side's answers to it.
    theirs: Vec<u8>,
    commit: Vec<u8>,
    confirm: Vec<u8>,
    begun: u64,
    done: bool,
}

/// The exchanges of an access point.
pub struct SaeHost {
    password: Zeroizing<Vec<u8>>,
    own: Mac,
    /// What the tokens are made with.
    secret: Zeroizing<[u8; 32]>,
    all: BTreeMap<Mac, Exchange>,
}

impl std::fmt::Debug for SaeHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SaeHost {{ exchanges: {}, .. }}", self.all.len())
    }
}

fn refuse(transaction: u16, status: u16, body: Vec<u8>) -> HostStep {
    HostStep::Send {
        transaction,
        status,
        body,
    }
}

impl SaeHost {
    /// For the access point `own` with `password`; `secret`: 32 fresh random bytes.
    pub fn new(password: &[u8], own: Mac, secret: [u8; 32]) -> SaeHost {
        SaeHost {
            password: Zeroizing::new(password.to_vec()),
            own,
            secret: Zeroizing::new(secret),
            all: BTreeMap::new(),
        }
    }

    /// Handles the body of an authentication frame of `from` (after algorithm, transaction and
    /// status) at `now` (ms); `random`: 64 fresh random bytes.
    pub fn receive(
        &mut self,
        from: Mac,
        (transaction, status): (u16, u16),
        body: &[u8],
        random: &[u8; 64],
        now: u64,
    ) -> HostStep {
        self.all.retain(|_, e| now.saturating_sub(e.begun) < LASTS);
        match (transaction, status) {
            (1, 0) => self.commit(from, body, random, now),
            (2, 0) => self.confirm(from, body),
            // (a station that gives up, or asks for a way that was not offered)
            _ => HostStep::Quiet,
        }
    }

    /// The station has left: its next exchange begins anew.
    pub fn forget(&mut self, station: &Mac) {
        self.all.remove(station);
    }

    fn token(&self, of: &Mac) -> [u8; 32] {
        hmac_sha256(&self.secret[..], &[of])
    }

    fn commit(&mut self, from: Mac, body: &[u8], random: &[u8; 64], now: u64) -> HostStep {
        let Some((group, rest)) = body.split_first_chunk::<2>() else {
            return HostStep::Quiet;
        };
        if u16::from_le_bytes(*group) != GROUP {
            return refuse(1, STATUS_GROUP, group.to_vec());
        }
        let Some(at) = rest.len().checked_sub(COMMIT - 2) else {
            return HostStep::Quiet;
        };
        let (token, values) = rest.split_at(at);
        let theirs = [&group[..], values].concat();
        match self.all.get(&from) {
            // (it did not hear the answer)
            Some(e) if e.theirs == theirs => return refuse(1, 0, e.commit.clone()),
            Some(_) => {}
            None if self.all.len() >= MOST => return HostStep::Quiet,
            None => {
                let own = self.token(&from);
                let open = self.all.values().filter(|e| !e.done).count();
                if open >= BUSY && !bool::from(own[..].ct_eq(token)) {
                    let body = [&group[..], &own].concat();
                    return refuse(1, STATUS_TOKEN_REQUIRED, body);
                }
            }
        }
        self.all.remove(&from);
        match self.answer(from, theirs, random, now) {
            Ok(commit) => refuse(1, 0, commit),
            Err(_) => refuse(1, STATUS_FAILURE, Vec::new()),
        }
    }

    /// A new exchange with the station whose commit is `theirs`; this side's commit.
    fn answer(
        &mut self,
        from: Mac,
        theirs: Vec<u8>,
        random: &[u8; 64],
        begun: u64,
    ) -> Result<Vec<u8>, WpaError> {
        let mut sae = Sae::new(&self.password, self.own, from, random)?;
        let commit = sae.commit(None);
        let SaeStep::Send { body: confirm, .. } = sae.receive(1, 0, &theirs)? else {
            return Err(WpaError::BadSae);
        };
        let e = Exchange {
            sae,
            theirs,
            commit: commit.clone(),
            confirm,
            begun,
            done: false,
        };
        self.all.insert(from, e);
        Ok(commit)
    }

    fn confirm(&mut self, from: Mac, body: &[u8]) -> HostStep {
        let Some(e) = self.all.get_mut(&from) else {
            return HostStep::Quiet;
        };
        if e.done {
            // (it did not hear the answer; the key was handed out)
            return refuse(2, 0, e.confirm.clone());
        }
        match e.sae.receive(2, 0, body) {
            Ok(SaeStep::Done { pmk, pmkid }) => {
                e.done = true;
                HostStep::Accepted {
                    body: e.confirm.clone(),
                    pmk,
                    pmkid,
                }
            }
            _ => {
                self.all.remove(&from);
                refuse(2, STATUS_CHALLENGE, Vec::new())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AP: Mac = [2, 0, 0, 0, 0, 1];
    const PHONE: Mac = [2, 0, 0, 0, 0, 7];

    fn host() -> SaeHost {
        SaeHost::new(b"right horse", AP, [5; 32])
    }

    fn station(password: &[u8], mac: Mac, seed: u8) -> Sae {
        Sae::new(password, mac, AP, &[seed; 64]).unwrap()
    }

    /// The fields of a frame to send.
    fn sent(step: HostStep) -> (u16, u16, Vec<u8>) {
        match step {
            HostStep::Send {
                transaction,
                status,
                body,
            } => (transaction, status, body),
            other => panic!("{other:?}"),
        }
    }

    fn confirm_of(sae: &mut Sae, commit: &[u8]) -> Vec<u8> {
        match sae.receive(1, 0, commit) {
            Ok(SaeStep::Send {
                transaction: 2,
                body,
            }) => body,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_station_with_the_password_gets_the_key_and_the_proof() {
        let (mut ap, mut sta) = (host(), station(b"right horse", PHONE, 9));
        let mine = sta.commit(None);
        let (1, 0, commit) = sent(ap.receive(PHONE, (1, 0), &mine, &[3; 64], 0)) else {
            panic!("the access point's commit")
        };
        // the same commit once more (the answer was lost): the same answer, nothing new
        let again = sent(ap.receive(PHONE, (1, 0), &mine, &[4; 64], 100));
        assert_eq!(again, (1, 0, commit.clone()));
        let proof = confirm_of(&mut sta, &commit);
        let HostStep::Accepted { body, pmk, pmkid } =
            ap.receive(PHONE, (2, 0), &proof, &[0; 64], 200)
        else {
            panic!("accepted")
        };
        let Ok(SaeStep::Done {
            pmk: theirs,
            pmkid: name,
        }) = sta.receive(2, 0, &body)
        else {
            panic!("the station believes the access point")
        };
        assert_eq!((&pmk, pmkid), (&theirs, name));
        // the last answer was lost: it is repeated, the key is not
        let again = sent(ap.receive(PHONE, (2, 0), &proof, &[0; 64], 300));
        assert_eq!(again, (2, 0, body));
        assert!(!format!("{ap:?}").contains("horse"));
        ap.forget(&PHONE);
        assert_eq!(
            ap.receive(PHONE, (2, 0), &proof, &[0; 64], 400),
            HostStep::Quiet
        );
    }

    #[test]
    fn another_password_is_refused_and_told_nothing() {
        let (mut ap, mut sta) = (host(), station(b"wrong horse", PHONE, 9));
        let (_, _, commit) = sent(ap.receive(PHONE, (1, 0), &sta.commit(None), &[3; 64], 0));
        let proof = confirm_of(&mut sta, &commit);
        let (2, 15, body) = sent(ap.receive(PHONE, (2, 0), &proof, &[0; 64], 1)) else {
            panic!("refused")
        };
        assert!(
            body.is_empty(),
            "not even the own proof: it could be tried offline"
        );
        assert_eq!(
            ap.receive(PHONE, (2, 0), &proof, &[0; 64], 2),
            HostStep::Quiet
        );
    }

    #[test]
    fn made_up_addresses_have_to_show_a_token() {
        let mut ap = host();
        let from = |n: u8| [2, 0, 0, 0, 1, n];
        for n in 0..BUSY as u8 {
            let commit = station(b"right horse", from(n), 20 + n).commit(None);
            assert_eq!(
                sent(ap.receive(from(n), (1, 0), &commit, &[30 + n; 64], 0)).1,
                0
            );
        }
        let mut sta = station(b"right horse", PHONE, 9);
        let asked = ap.receive(PHONE, (1, 0), &sta.commit(None), &[3; 64], 1);
        let (1, STATUS_TOKEN_REQUIRED, body) = sent(asked) else {
            panic!("a token is asked for")
        };
        assert_eq!(ap.all.len(), BUSY, "nothing is kept of it");
        // the station does as it is told
        let Ok(SaeStep::Send { body: again, .. }) = sta.receive(1, STATUS_TOKEN_REQUIRED, &body)
        else {
            panic!("with the token")
        };
        let mut forged = again.clone();
        forged[5] ^= 1;
        let refused = sent(ap.receive(PHONE, (1, 0), &forged, &[3; 64], 2));
        assert_eq!(refused.1, STATUS_TOKEN_REQUIRED);
        assert_eq!(
            sent(ap.receive(from(9), (1, 0), &again, &[3; 64], 2)).1,
            STATUS_TOKEN_REQUIRED
        );
        let (1, 0, commit) = sent(ap.receive(PHONE, (1, 0), &again, &[3; 64], 3)) else {
            panic!("the access point's commit")
        };
        let proof = confirm_of(&mut sta, &commit);
        let accepted = ap.receive(PHONE, (2, 0), &proof, &[0; 64], 4);
        assert!(matches!(accepted, HostStep::Accepted { .. }));
        // what was never finished ends by itself
        ap.receive(PHONE, (1, 0), &[], &[0; 64], LASTS + 1);
        assert_eq!(ap.all.len(), 1);
    }

    #[test]
    fn hostile_frames_are_refused() {
        let mut ap = host();
        let good = station(b"right horse", PHONE, 9).commit(None);
        let mut other = good.clone();
        other[0] = 20;
        let refused = sent(ap.receive(PHONE, (1, 0), &other, &[3; 64], 0));
        assert_eq!(refused, (1, STATUS_GROUP, vec![20, 0]));
        let mut off = good.clone();
        off[97] ^= 1;
        assert_eq!(
            sent(ap.receive(PHONE, (1, 0), &off, &[3; 64], 0)).1,
            STATUS_FAILURE
        );
        for quiet in [&good[..97], &good[..1], &[]] {
            assert_eq!(
                ap.receive(PHONE, (1, 0), quiet, &[3; 64], 0),
                HostStep::Quiet
            );
        }
        for fields in [(1, 126), (3, 0), (2, 0), (1, STATUS_TOKEN_REQUIRED)] {
            assert_eq!(
                ap.receive(PHONE, fields, &good, &[3; 64], 0),
                HostStep::Quiet
            );
        }
        // the access point's own commit sent back proves nothing
        let (_, _, commit) = sent(ap.receive(PHONE, (1, 0), &good, &[3; 64], 0));
        let back = sent(ap.receive(PHONE, (1, 0), &commit, &[3; 64], 1));
        assert_eq!(back.1, STATUS_FAILURE);
        assert!(ap.all.is_empty());
    }
}
