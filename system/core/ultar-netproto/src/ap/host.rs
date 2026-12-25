//! The stations of an access point (IEEE 802.11-2016 11.3, 12.6): who has authenticated, who has
//! associated, who has the keys, and what the access point does next. One [`Host`] per network.
//!
//! * A station is let in step by step: authentication (open for WPA2, SAE for WPA3), association,
//!   the 4-way handshake. Only then its data goes through ([`Act::Open`]).
//! * What is sent without a key can be forged. A station whose management frames are protected is
//!   not thrown out by such a frame: a "good-bye" without the key is not heard, and before a new
//!   association takes the place of the old one the station is asked under its key whether it is
//!   still there (SA Query, 11.13).
//! * The keys for all change once an hour, and after a station has left.

use super::frame::{Network, Said, Wish, EVERYBODY};
use crate::wpa::authenticator::{ApStep, Due, Station};
use crate::wpa::rsn::Offer;
use crate::wpa::sae::ALGORITHM as SAE;
use crate::wpa::sae_host::HostStep;
use crate::wpa::{Authenticator, GroupKeys, KeyMgmt, Pmk, SaeHost, WpaError};
use crate::Mac;
use std::collections::BTreeMap;
use zeroize::Zeroizing;

/// How long a station that has authenticated may take to associate (ms).
const PATIENCE: u64 = 5_000;
/// How long the keys for all last, and how soon they change after somebody left (ms).
const GROUP_LASTS: u64 = 3_600_000;
const GROUP_AFTER: u64 = 10_000;
/// How long a station has to say that it is still there, and how often it is asked (ms).
const QUERY: u64 = 1_024;
const QUERY_EVERY: u64 = 200;

/// Status codes (9.4.1.9).
mod status {
    pub const FAILURE: u16 = 1;
    pub const ALGORITHM: u16 = 13;
    pub const FULL: u16 = 17;
    pub const LATER: u16 = 30;
}

/// Reason codes (9.4.1.7).
pub mod reason {
    /// The access point goes away.
    pub const LEAVING: u16 = 3;
    /// Nothing came from the station for a long time.
    pub const SILENT: u16 = 4;
    /// It has not authenticated.
    pub const UNAUTHENTICATED: u16 = 6;
    /// It has not associated.
    pub const UNASSOCIATED: u16 = 7;
    /// It does not answer in the handshake (most often: another password).
    pub const HANDSHAKE: u16 = 15;
    /// The same for the keys for all.
    pub const GROUP: u16 = 16;
    /// It asked for something else in the handshake than when it associated.
    pub const DIFFERS: u16 = 17;
}

/// An associated station as the driver needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// Its address.
    pub mac: Mac,
    /// Its number in the traffic map.
    pub aid: u16,
    /// What it asked for.
    pub wish: Wish,
    /// Its management frames are protected.
    pub protects: bool,
}

/// What the caller does, in this order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Send this management frame.
    Frame {
        /// Whole, from the frame control on.
        frame: Vec<u8>,
        /// Under the key of the station it goes to.
        protected: bool,
    },
    /// Send this EAPOL frame.
    Eapol {
        /// To this station.
        to: Mac,
        /// The frame.
        frame: Vec<u8>,
        /// Under its key (it has one already).
        protected: bool,
    },
    /// A station has associated: the driver makes room for it. No data goes through yet.
    Join(Box<Member>),
    /// Its key; then its data goes through.
    Open {
        /// The station.
        station: Mac,
        /// The temporal key (CCMP).
        tk: Zeroizing<Vec<u8>>,
    },
    /// The keys for all, used from now on.
    Group(GroupKeys),
    /// The station is gone: its room and its key, too.
    Gone(Mac),
}

/// What a network needs beside its frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    /// How stations sign in.
    pub offer: Offer,
    /// The password.
    pub password: Zeroizing<String>,
    /// Most stations at once.
    pub most: usize,
}

/// The key of an SAE exchange and its name (PMKID).
type SaeKey = (Pmk, [u8; 16]);

/// Where a station stands.
#[derive(Default)]
struct Guest {
    /// Until when it may associate without authenticating again; the key of its SAE exchange.
    ready: Option<(u64, Option<SaeKey>)>,
    member: Option<Room>,
}

/// An associated station.
struct Room {
    aid: u16,
    protects: bool,
    keys: Authenticator,
    /// It is being asked whether it is there: since when, the number, when next.
    query: Option<(u64, [u8; 2], u64)>,
}

/// Fresh random bytes.
pub type Random<'a> = &'a mut dyn FnMut(&mut [u8]);

fn fresh<const N: usize>(random: Random<'_>) -> [u8; N] {
    let mut b = [0; N];
    random(&mut b);
    b
}

/// The access point.
pub struct Host {
    network: Network,
    rules: Rules,
    pmk: Pmk,
    sae: SaeHost,
    guests: BTreeMap<Mac, Guest>,
    keys: GroupKeys,
    /// The keys that follow, until every station has them.
    next: Option<GroupKeys>,
    change: u64,
}

impl Host {
    /// The access point of `network`, and what the driver does at the start.
    pub fn new(
        network: Network,
        rules: Rules,
        random: Random<'_>,
        now: u64,
    ) -> Result<(Host, Vec<Act>), WpaError> {
        let pmk = Pmk::from_passphrase(&rules.password, &network.ssid)?;
        let sae = SaeHost::new(rules.password.as_bytes(), network.bssid, fresh(random));
        let host = Host {
            pmk,
            sae,
            guests: BTreeMap::new(),
            keys: GroupKeys::new(&fresh(random)),
            next: None,
            change: now + GROUP_LASTS,
            network,
            rules,
        };
        // (whoever believes to be in this network still: from a time before)
        let begin = vec![
            Act::Group(host.keys.clone()),
            host.frame(host.network.deauth(EVERYBODY, reason::LEAVING)),
        ];
        Ok((host, begin))
    }

    /// The network.
    pub fn network(&self) -> &Network {
        &self.network
    }

    /// The stations whose data goes through.
    pub fn open(&self) -> Vec<Mac> {
        let open = |g: &Guest| g.member.as_ref().is_some_and(|m| m.keys.is_open());
        self.guests
            .iter()
            .filter(|(_, g)| open(g))
            .map(|(m, _)| *m)
            .collect()
    }

    fn frame(&self, frame: Vec<u8>) -> Act {
        Act::Frame {
            frame,
            protected: false,
        }
    }

    /// The keys a station gets now.
    fn current(&self) -> &GroupKeys {
        self.next.as_ref().unwrap_or(&self.keys)
    }

    fn members(&self) -> usize {
        self.guests.values().filter(|g| g.member.is_some()).count()
    }

    /// The driver heard this management frame at `now` (ms).
    pub fn heard(&mut self, frame: &[u8], random: Random<'_>, now: u64) -> Vec<Act> {
        let Some(h) = self.network.read(frame) else {
            return Vec::new();
        };
        let mac = h.from;
        match h.said {
            Said::Probe => vec![self.frame(self.network.probe_response(mac))],
            Said::Auth(fields, body) => self.auth(mac, fields, &body, random, now),
            Said::Assoc(wish) => self.associate(mac, *wish, random, now),
            Said::Leave(_) => match self.believes(&mac, h.protected) {
                true => self.gone(mac, now),
                false => Vec::new(),
            },
            Said::Asks(number) if h.protected && self.believes(&mac, true) => {
                let frame = self.network.sa_query_answer(mac, number);
                vec![Act::Frame {
                    frame,
                    protected: true,
                }]
            }
            Said::Answers(number) if h.protected => {
                let room = self.guests.get_mut(&mac).and_then(|g| g.member.as_mut());
                if let Some(r) = room.filter(|r| r.query.is_some_and(|q| q.1 == number)) {
                    r.query = None; // it is there: who asked for its place was somebody else
                }
                Vec::new()
            }
            Said::Asks(_) | Said::Answers(_) => Vec::new(),
        }
    }

    /// Whether a frame of the station that came `protected` or not counts: of one with protected
    /// management frames only the protected.
    fn believes(&self, mac: &Mac, protected: bool) -> bool {
        let Some(g) = self.guests.get(mac) else {
            return false;
        };
        let guarded = |r: &Room| r.protects && r.keys.is_open();
        protected || !g.member.as_ref().is_some_and(guarded)
    }

    fn auth(
        &mut self,
        mac: Mac,
        [algorithm, transaction, code]: [u16; 3],
        body: &[u8],
        random: Random<'_>,
        now: u64,
    ) -> Vec<Act> {
        let until = now + PATIENCE;
        match algorithm {
            0 if self.rules.offer != Offer::Wpa3 => {
                if transaction != 1 {
                    return Vec::new();
                }
                self.guests.entry(mac).or_default().ready = Some((until, None));
                vec![self.frame(self.network.auth(mac, [0, 2, 0], &[]))]
            }
            SAE if self.rules.offer != Offer::Wpa2 => {
                let step = self
                    .sae
                    .receive(mac, (transaction, code), body, &fresh(random), now);
                let (fields, body) = match step {
                    HostStep::Quiet => return Vec::new(),
                    HostStep::Send {
                        transaction,
                        status,
                        body,
                    } => ([SAE, transaction, status], body),
                    HostStep::Accepted { body, pmk, pmkid } => {
                        let ready = Some((until, Some((pmk, pmkid))));
                        self.guests.entry(mac).or_default().ready = ready;
                        ([SAE, 2, 0], body)
                    }
                };
                vec![self.frame(self.network.auth(mac, fields, &body))]
            }
            other => {
                let fields = [other, transaction.wrapping_add(1), status::ALGORITHM];
                vec![self.frame(self.network.auth(mac, fields, &[]))]
            }
        }
    }

    fn associate(&mut self, mac: Mac, wish: Wish, random: Random<'_>, now: u64) -> Vec<Act> {
        let again = wish.again;
        let answer = |h: &Host, code, wait| {
            vec![h.frame(h.network.assoc_response(mac, (code, 0), again, wait))]
        };
        let Some((_, key)) = self.guests.get_mut(&mac).and_then(|g| g.ready.clone()) else {
            return vec![self.frame(self.network.deauth(mac, reason::UNAUTHENTICATED))];
        };
        if wish.ssid != self.network.ssid {
            return answer(self, status::FAILURE, None);
        }
        let (mgmt, protects) = match self.rules.offer.accept(wish.rsn.as_deref().unwrap_or(&[])) {
            Ok(way) => way,
            Err(code) => return answer(self, code, None),
        };
        // (WPA3 with the key of its exchange, WPA2 with the network's)
        let (pmk, pmkid) = match (mgmt, key) {
            (KeyMgmt::Sae, Some((pmk, pmkid))) => (pmk, Some(pmkid)),
            (KeyMgmt::Psk, None) => (self.pmk.clone(), None),
            _ => return vec![self.frame(self.network.deauth(mac, reason::UNAUTHENTICATED))],
        };
        if let Some(acts) = self.still_there(mac, again, random, now) {
            return acts;
        }
        let known = self.guests.get(&mac).is_some_and(|g| g.member.is_some());
        if !known && self.members() >= self.rules.most {
            return answer(self, status::FULL, None);
        }
        let mut acts = if known {
            self.leave_room(mac)
        } else {
            Vec::new()
        };
        let station = Station {
            aa: self.network.bssid,
            spa: mac,
            mgmt,
            pmk,
            pmkid,
            ap_rsn: self.network.rsn.clone(),
            rsn: wish.rsn.clone().unwrap_or_default(),
            protects,
        };
        let keys = Authenticator::new(station, fresh(random));
        acts.extend(self.settle(mac, wish, keys, now));
        acts
    }

    /// The station gets its room and message 1 of the handshake with `keys`.
    fn settle(&mut self, mac: Mac, wish: Wish, mut keys: Authenticator, now: u64) -> Vec<Act> {
        let (aid, protects) = (self.free_aid(), keys.protects());
        let first = keys.begin(now);
        let response = self.network.assoc_response(mac, (0, aid), wish.again, None);
        let room = Room {
            aid,
            protects,
            keys,
            query: None,
        };
        let guest = self.guests.entry(mac).or_default();
        (guest.ready, guest.member) = (None, Some(room));
        let member = Member {
            mac,
            aid,
            wish,
            protects,
        };
        vec![
            Act::Join(Box::new(member)),
            self.frame(response),
            Act::Eapol {
                to: mac,
                frame: first,
                protected: false,
            },
        ]
    }

    /// Somebody asks for the place of a station whose frames are protected: it is asked itself, and
    /// who asked is told to come again (`None`: nobody there is asked, or it did not answer).
    fn still_there(
        &mut self,
        mac: Mac,
        again: bool,
        random: Random<'_>,
        now: u64,
    ) -> Option<Vec<Act>> {
        let room = self.guests.get_mut(&mac)?.member.as_mut()?;
        if !room.protects || !room.keys.is_open() {
            return None;
        }
        let asked = room.query.map(|q| now.saturating_sub(q.0));
        if asked.is_some_and(|ms| ms >= QUERY) {
            return None;
        }
        let mut acts = Vec::new();
        let left = (QUERY - asked.unwrap_or(0)) as u32;
        let refused = (status::LATER, 0);
        let response = self.network.assoc_response(mac, refused, again, Some(left));
        if asked.is_none() {
            let number = fresh(random);
            room.query = Some((now, number, now + QUERY_EVERY));
            acts.push(Act::Frame {
                frame: self.network.sa_query(mac, number),
                protected: true,
            });
        }
        acts.push(self.frame(response));
        Some(acts)
    }

    fn free_aid(&self) -> u16 {
        let taken = |a: u16| {
            let mut rooms = self.guests.values().filter_map(|g| g.member.as_ref());
            rooms.any(|r| r.aid == a)
        };
        (1..=2007).find(|a| !taken(*a)).unwrap_or(2007)
    }

    /// The station's room is empty; what it authenticated with stays.
    fn leave_room(&mut self, mac: Mac) -> Vec<Act> {
        match self.guests.get_mut(&mac).and_then(|g| g.member.take()) {
            Some(_) => vec![Act::Gone(mac)],
            None => Vec::new(),
        }
    }

    /// The station has left, or the driver does not reach it any more.
    pub fn gone(&mut self, mac: Mac, now: u64) -> Vec<Act> {
        let acts = self.leave_room(mac);
        self.guests.remove(&mac);
        self.sae.forget(&mac);
        if !acts.is_empty() {
            // what it knows of the keys for all is old soon
            self.change = self.change.min(now + GROUP_AFTER);
        }
        acts
    }

    /// The station is sent away, with one of [`reason`].
    pub fn away(&mut self, mac: Mac, reason: u16, now: u64) -> Vec<Act> {
        let guarded = !self.believes(&mac, false);
        let frame = self.network.deauth(mac, reason);
        let mut acts = vec![Act::Frame {
            frame,
            protected: guarded,
        }];
        acts.extend(self.gone(mac, now));
        acts
    }

    /// The driver heard data of a station that has not associated (from a time before).
    pub fn stray(&self, mac: Mac) -> Vec<Act> {
        let known = self.guests.get(&mac).is_some_and(|g| g.member.is_some());
        match known || mac[0] & 1 != 0 {
            true => Vec::new(),
            false => vec![self.frame(self.network.deauth(mac, reason::UNASSOCIATED))],
        }
    }

    /// An EAPOL frame of a station.
    pub fn eapol(&mut self, mac: Mac, frame: &[u8], now: u64) -> Vec<Act> {
        let group = self.current().clone();
        let Some(room) = self.guests.get_mut(&mac).and_then(|g| g.member.as_mut()) else {
            return Vec::new();
        };
        let protected = room.keys.is_open();
        match room.keys.receive(frame, &group, now) {
            Ok(ApStep::Send(frame)) => vec![Act::Eapol {
                to: mac,
                frame,
                protected,
            }],
            Ok(ApStep::Open { tk }) => vec![Act::Open { station: mac, tk }],
            Ok(ApStep::Grouped) => Vec::new(),
            Err(WpaError::RsnMismatch) => self.away(mac, reason::DIFFERS, now),
            // (forged, late, or with another password: the copies run out)
            Err(_) => Vec::new(),
        }
    }

    /// What is due at `now` (ms), and when to ask again.
    pub fn poll(&mut self, random: Random<'_>, now: u64) -> (Vec<Act>, u64) {
        let mut acts = Vec::new();
        for g in self.guests.values_mut() {
            g.ready.take_if(|r| r.0 <= now);
        }
        self.guests
            .retain(|_, g| g.ready.is_some() || g.member.is_some());
        if now >= self.change && self.next.is_none() {
            acts.extend(self.change_keys(random, now));
        }
        let mut due = self.change;
        for mac in self.guests.keys().copied().collect::<Vec<_>>() {
            let (more, at) = self.poll_one(mac, now);
            acts.extend(more);
            due = due.min(at);
        }
        if let Some(keys) = self.next.take() {
            // every station has the new ones, or is gone
            if self.waits_for_group() {
                self.next = Some(keys);
            } else {
                self.keys = keys.clone();
                self.change = now + GROUP_LASTS;
                due = due.min(self.change);
                acts.push(Act::Group(keys));
            }
        }
        (acts, due.max(now + 1))
    }

    /// New keys for all: every open station gets them first.
    fn change_keys(&mut self, random: Random<'_>, now: u64) -> Vec<Act> {
        let keys = self.keys.next(&fresh(random));
        let mut acts = Vec::new();
        for (mac, g) in &mut self.guests {
            let first = g.member.as_mut().and_then(|r| r.keys.regroup(&keys, now));
            acts.extend(first.map(|frame| Act::Eapol {
                to: *mac,
                frame,
                protected: true,
            }));
        }
        self.next = Some(keys);
        acts
    }

    fn waits_for_group(&self) -> bool {
        let mut rooms = self.guests.values().filter_map(|g| g.member.as_ref());
        rooms.any(|r| r.keys.is_open() && !r.keys.is_quiet())
    }

    fn poll_one(&mut self, mac: Mac, now: u64) -> (Vec<Act>, u64) {
        let group = self.current().clone();
        let Some(g) = self.guests.get_mut(&mac) else {
            return (Vec::new(), u64::MAX);
        };
        let ready = g.ready.as_ref().map_or(u64::MAX, |r| r.0);
        let Some(room) = g.member.as_mut() else {
            return (Vec::new(), ready);
        };
        let mut acts = Vec::new();
        let mut at = ready;
        if let Some((since, number, next)) = &mut room.query {
            if now >= *next && now < *since + QUERY {
                *next = now + QUERY_EVERY;
                acts.push(Act::Frame {
                    frame: self.network.sa_query(mac, *number),
                    protected: true,
                });
            }
            at = at.min(if *next > now { *next } else { u64::MAX });
        }
        let open = room.keys.is_open();
        match room.keys.poll(&group, now) {
            Due::Nothing(next) => at = at.min(next.unwrap_or(u64::MAX)),
            Due::Send(frame) => {
                acts.push(Act::Eapol {
                    to: mac,
                    frame,
                    protected: open,
                });
                at = now + 1;
            }
            Due::GiveUp => {
                let reason = if open {
                    reason::GROUP
                } else {
                    reason::HANDSHAKE
                };
                return (self.away(mac, reason, now), now + 1);
            }
        }
        (acts, at)
    }

    /// The end: everybody is told – a station with protected management frames under its own key,
    /// as it does not listen to anybody without.
    pub fn end(&self) -> Vec<Act> {
        let guarded = self.guests.keys().filter(|m| !self.believes(m, false));
        let mut acts: Vec<Act> = guarded
            .map(|m| Act::Frame {
                frame: self.network.deauth(*m, reason::LEAVING),
                protected: true,
            })
            .collect();
        acts.push(self.frame(self.network.deauth(EVERYBODY, reason::LEAVING)));
        acts
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
