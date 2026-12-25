//! The access point's side of the 4-way handshake (IEEE 802.11-2016 12.7.6) and of the group-key
//! handshake (12.7.7), WPA2- and WPA3-Personal with CCMP (OFFEN-PLAN 8.1): one [`Authenticator`]
//! per station of a hotspot. The other side is [`super::handshake`].
//!
//! * What the station does not answer is sent again with a new counter ([`Authenticator::poll`]);
//!   after [`COPIES`] of one message it is given up.
//! * An answer counts when its counter is one of the copies that are out, and only once.
//! * Message 2 must carry the RSN element of the association request (a downgrade is seen here). A
//!   wrong password shows as a wrong MIC in message 2.
//! * The pairwise key is handed out once, when message 4 has proven that the station has it.

use super::eapol::{info, received_mic_ok, KeyFrame};
use super::handshake::{GroupKey, GTK_LEN};
use super::keys::{Pmk, Ptk};
use super::{KeyMgmt, WpaError};
use crate::ie;
use crate::Mac;
use aes_kw::{KeyInit, KwAes128};
use zeroize::Zeroizing;

/// How often one message is sent.
pub const COPIES: usize = 4;
/// How long the first copy waits for its answer, and the others (ms).
const FIRST_WAIT: u64 = 100;
const WAIT: u64 = 1_000;

/// The keys of what the access point sends to all of its stations.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GroupKeys {
    /// The group key (index 1 or 2).
    pub gtk: GroupKey,
    /// The integrity key of its management frames (index 4 or 5; a station gets it when it
    /// protects them).
    pub igtk: GroupKey,
}

impl GroupKeys {
    /// The first ones, of 32 fresh random bytes.
    pub fn new(random: &[u8; 32]) -> GroupKeys {
        let key = |index, part: &[u8]| GroupKey {
            index,
            key: Zeroizing::new(part.to_vec()),
            rsc: [0; 8],
        };
        let (gtk, igtk) = random.split_at(GTK_LEN);
        GroupKeys {
            gtk: key(1, gtk),
            igtk: key(4, igtk),
        }
    }

    /// The ones after them: the other index, so that both can be used while the stations change.
    pub fn next(&self, random: &[u8; 32]) -> GroupKeys {
        let mut next = GroupKeys::new(random);
        next.gtk.index = 3 - self.gtk.index;
        next.igtk.index = 9 - self.igtk.index;
        next
    }
}

/// A station that has associated.
#[derive(Clone, Debug)]
pub struct Station {
    /// This access point.
    pub aa: Mac,
    /// The station.
    pub spa: Mac,
    /// How its keys are managed ([`KeyMgmt::Psk`] or [`KeyMgmt::Sae`]).
    pub mgmt: KeyMgmt,
    /// The master key: of the password, or of the SAE exchange with this station.
    pub pmk: Pmk,
    /// Its name (SAE): message 1 carries it.
    pub pmkid: Option<[u8; 16]>,
    /// The RSN element of the access point's beacons.
    pub ap_rsn: Vec<u8>,
    /// The RSN element of the station's association request.
    pub rsn: Vec<u8>,
    /// Its management frames are protected.
    pub protects: bool,
}

/// What follows from a station's frame.
#[derive(Debug, PartialEq, Eq)]
pub enum ApStep {
    /// Send it this frame.
    Send(Vec<u8>),
    /// It has the keys: install the pairwise key, then let its data through.
    Open {
        /// Temporal key (CCMP).
        tk: Zeroizing<Vec<u8>>,
    },
    /// It has the new group keys.
    Grouped,
}

/// What is due.
#[derive(Debug, PartialEq, Eq)]
pub enum Due {
    /// Nothing before this time (`None`: nothing at all).
    Nothing(Option<u64>),
    /// Send this copy.
    Send(Vec<u8>),
    /// The station does not answer: send it away.
    GiveUp,
}

/// The message that waits for its answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Out {
    One,
    Three,
    Group,
}

/// The handshakes with one station.
pub struct Authenticator {
    station: Station,
    anonce: [u8; 32],
    ptk: Option<Ptk>,
    counter: u64,
    out: Option<Out>,
    /// The counters of the copies of that message, each with the index of the group key it
    /// carries, and when the next one is due.
    copies: Vec<(u64, u8)>,
    due: u64,
    open: bool,
    /// Index of the group key it has: that of the copy it answered.
    gtk: u8,
}

impl std::fmt::Debug for Authenticator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Authenticator {{ out: {:?}, open: {}, .. }}",
            self.out, self.open
        )
    }
}

/// A key data element (KDE) of the standard's own kind `kind`.
fn kde(kind: u8, body: &[&[u8]]) -> Vec<u8> {
    let len = body.iter().map(|b| b.len()).sum::<usize>();
    let mut e = vec![ie::VENDOR, (4 + len) as u8, 0x00, 0x0f, 0xac, kind];
    body.iter().for_each(|b| e.extend_from_slice(b));
    e
}

/// The key data `plain` under the station's key (RFC 3394, padded as 12.7.2 asks).
fn wrapped(kek: &[u8], mut plain: Zeroizing<Vec<u8>>) -> Result<Vec<u8>, WpaError> {
    let kek: [u8; 16] = kek.try_into().map_err(|_| WpaError::BadKeyData)?;
    if plain.len() < 16 || !plain.len().is_multiple_of(8) {
        plain.push(ie::VENDOR);
        let whole = plain.len().next_multiple_of(8).max(16);
        plain.resize(whole, 0);
    }
    let mut out = vec![0; plain.len() + 8];
    let wrapping = KwAes128::new(&kek.into());
    wrapping
        .wrap_key(&plain, &mut out)
        .map_err(|_| WpaError::BadKeyData)?;
    Ok(out)
}

impl Authenticator {
    /// The handshake with `station`; `anonce`: 32 fresh random bytes.
    pub fn new(station: Station, anonce: [u8; 32]) -> Authenticator {
        Authenticator {
            station,
            anonce,
            ptk: None,
            counter: 0,
            out: None,
            copies: Vec::new(),
            due: 0,
            open: false,
            gtk: 0,
        }
    }

    /// Message 1, to send at `now` (ms).
    pub fn begin(&mut self, now: u64) -> Vec<u8> {
        self.next(Out::One, 0, now);
        self.message_1()
    }

    /// The station has proven its key: its data goes through.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The station's management frames are protected.
    pub fn protects(&self) -> bool {
        self.station.protects
    }

    /// Nothing waits for an answer.
    pub fn is_quiet(&self) -> bool {
        self.out.is_none()
    }

    /// Another message is out now: its first copy, with the group key of index `gtk`.
    fn next(&mut self, out: Out, gtk: u8, now: u64) {
        self.out = Some(out);
        self.copies.clear();
        self.copy(gtk, now);
    }

    /// One more copy, with a counter of its own.
    fn copy(&mut self, gtk: u8, now: u64) {
        self.counter += 1;
        self.due = now
            + if self.copies.is_empty() {
                FIRST_WAIT
            } else {
                WAIT
            };
        self.copies.push((self.counter, gtk));
    }

    fn frame(
        &self,
        bits: u16,
        key_len: u16,
        nonce: [u8; 32],
        rsc: [u8; 8],
        data: Vec<u8>,
    ) -> KeyFrame {
        let version = match self.station.mgmt.newer() {
            true => info::VERSION_AKM,
            false => info::VERSION_2,
        };
        KeyFrame {
            version: 2,
            info: bits | info::ACK | version,
            key_len,
            replay: self.counter,
            nonce,
            rsc,
            mic: [0; 16],
            data,
        }
    }

    fn message_1(&self) -> Vec<u8> {
        let name = self
            .station
            .pmkid
            .map(|id| kde(4, &[&id]))
            .unwrap_or_default();
        self.frame(info::PAIRWISE, GTK_LEN as u16, self.anonce, [0; 8], name)
            .to_bytes()
    }

    /// The keys for all as this station gets them.
    fn group_data(&self, keys: &GroupKeys) -> Vec<u8> {
        let mut data = kde(1, &[&[keys.gtk.index, 0], &keys.gtk.key]);
        if self.station.protects {
            let igtk = &keys.igtk;
            data.extend(kde(9, &[&[igtk.index, 0], &igtk.rsc[..6], &igtk.key]));
        }
        data
    }

    /// A frame under the station's key.
    fn sealed(
        &self,
        bits: u16,
        nonce: [u8; 32],
        keys: &GroupKeys,
        plain: Vec<u8>,
    ) -> Result<Vec<u8>, WpaError> {
        let ptk = self.ptk.as_ref().ok_or(WpaError::Unexpected)?;
        let data = wrapped(ptk.kek(), Zeroizing::new(plain))?;
        let pairwise = bits & info::PAIRWISE != 0;
        let key_len = if pairwise { GTK_LEN as u16 } else { 0 };
        let bits = bits | info::MIC | info::SECURE | info::ENCRYPTED;
        let frame = self.frame(bits, key_len, nonce, keys.gtk.rsc, data);
        Ok(frame.sign_for(self.station.mgmt, ptk.kck()))
    }

    fn message_3(&self, keys: &GroupKeys) -> Result<Vec<u8>, WpaError> {
        let plain = [&self.station.ap_rsn[..], &self.group_data(keys)].concat();
        self.sealed(info::PAIRWISE | info::INSTALL, self.anonce, keys, plain)
    }

    fn group_1(&self, keys: &GroupKeys) -> Result<Vec<u8>, WpaError> {
        self.sealed(0, [0; 32], keys, self.group_data(keys))
    }

    /// The station gets new keys for all (`None`: it is not open yet and gets them with message 3).
    pub fn regroup(&mut self, keys: &GroupKeys, now: u64) -> Option<Vec<u8>> {
        if !self.open {
            return None;
        }
        self.next(Out::Group, keys.gtk.index, now);
        self.group_1(keys).ok()
    }

    /// Handles one EAPOL frame of the station at `now` (ms); `keys`: those of the group now. An
    /// error means: drop the frame ([`WpaError::BadMic`] in message 2: most likely a wrong
    /// password); [`WpaError::RsnMismatch`]: send the station away.
    pub fn receive(
        &mut self,
        bytes: &[u8],
        keys: &GroupKeys,
        now: u64,
    ) -> Result<ApStep, WpaError> {
        let f = KeyFrame::parse(bytes)?;
        let expected = self.frame(0, 0, [0; 32], [0; 8], Vec::new()).info & info::VERSION;
        let wrong = f.has(info::ACK) || f.has(info::REQUEST) || !f.has(info::MIC);
        if f.info & info::VERSION != expected || wrong {
            return Err(WpaError::Unexpected);
        }
        let out = self.out.ok_or(WpaError::Unexpected)?;
        if f.has(info::PAIRWISE) == (out == Out::Group) {
            return Err(WpaError::Unexpected);
        }
        let copy = self.copies.iter().find(|c| c.0 == f.replay);
        let gtk = copy.ok_or(WpaError::Replay)?.1;
        if out == Out::One {
            return self.message_2(&f, bytes, keys, now);
        }
        let ptk = self.ptk.as_ref().ok_or(WpaError::Unexpected)?;
        if !received_mic_ok(self.station.mgmt, ptk.kck(), bytes) {
            return Err(WpaError::BadMic);
        }
        // (message 2 once more, an answer to a copy of message 1: it never says "secure")
        if !f.has(info::SECURE) {
            return Err(WpaError::Unexpected);
        }
        let tk = Zeroizing::new(ptk.tk().to_vec());
        (self.out, self.gtk) = (None, gtk);
        self.copies.clear();
        if out == Out::Group {
            return Ok(ApStep::Grouped);
        }
        self.open = true;
        Ok(ApStep::Open { tk })
    }

    fn message_2(
        &mut self,
        f: &KeyFrame,
        bytes: &[u8],
        keys: &GroupKeys,
        now: u64,
    ) -> Result<ApStep, WpaError> {
        let s = &self.station;
        let ptk = Ptk::derive_for(s.mgmt, &s.pmk, &s.aa, &s.spa, &self.anonce, &f.nonce);
        if !received_mic_ok(s.mgmt, ptk.kck(), bytes) {
            return Err(WpaError::BadMic);
        }
        if ie::find_raw(&f.data, ie::RSN).as_ref() != Some(&s.rsn) {
            return Err(WpaError::RsnMismatch);
        }
        self.ptk = Some(ptk);
        self.next(Out::Three, keys.gtk.index, now);
        self.message_3(keys).map(ApStep::Send)
    }

    /// What is due at `now` (ms); `keys`: those of the group now. A station that is open and has
    /// others gets them – also one whose message 3 was on the way when they changed.
    pub fn poll(&mut self, keys: &GroupKeys, now: u64) -> Due {
        let Some(out) = self.out else {
            if !self.open || self.gtk == keys.gtk.index {
                return Due::Nothing(None);
            }
            return self.regroup(keys, now).map_or(Due::GiveUp, Due::Send);
        };
        if now < self.due {
            return Due::Nothing(Some(self.due));
        }
        if self.copies.len() >= COPIES {
            return Due::GiveUp;
        }
        self.copy(keys.gtk.index, now);
        let again = match out {
            Out::One => Ok(self.message_1()),
            Out::Three => self.message_3(keys),
            Out::Group => self.group_1(keys),
        };
        again.map_or(Due::GiveUp, Due::Send)
    }
}

#[cfg(test)]
#[path = "authenticator_tests.rs"]
mod tests;
