//! The neighbour table of one interface: which Ethernet address an IPv6 address on the link has
//! (RFC 4861 §7.2 and §7.3, with fewer states).
//!
//! Learned only from answers to our own questions and from questions to us, as with ARP. An entry is
//! trusted for 30 s after its last answer; then it is still used, but asked for again – after three
//! questions without an answer it is forgotten, so a router that went away is noticed.

use crate::addr::V6;
use alloc::vec::Vec;

/// Most entries (the one unused for longest makes room).
pub(crate) const MAX: usize = 256;
/// How long an answer counts, in ms.
const FRESH: u64 = 30_000;
/// Time between two questions, in ms.
const ASK: u64 = 1_000;
/// Questions without an answer until the neighbour counts as gone.
const TRIES: u8 = 3;
/// How long it then stays gone before it is asked for again.
const GONE: u64 = 4_000;

struct Entry {
    ip: V6,
    mac: Option<[u8; 6]>,
    /// last answer
    seen: u64,
    /// last question
    asked: u64,
    tries: u8,
}

/// What to do with a packet for a neighbour.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Look {
    /// Send it to `mac`; `ask`: and ask whether it is still there.
    Send { mac: [u8; 6], ask: bool },
    /// Not known yet; `ask`: a question is due.
    Wait { ask: bool },
    /// Nobody answers.
    Gone,
}

#[derive(Default)]
pub(crate) struct Table(Vec<Entry>);

impl Table {
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    fn add(&mut self, e: Entry) {
        if self.0.len() >= MAX {
            let oldest = self.0.iter().enumerate().min_by_key(|(_, e)| e.seen.max(e.asked));
            if let Some(i) = oldest.map(|(i, _)| i) {
                self.0.swap_remove(i);
            }
        }
        self.0.push(e);
    }

    /// A packet is to go to `ip` now.
    pub(crate) fn look(&mut self, ip: V6, now: u64) -> Look {
        let Some(e) = self.0.iter_mut().find(|e| e.ip == ip) else {
            self.add(Entry { ip, mac: None, seen: 0, asked: now, tries: 1 });
            return Look::Wait { ask: true };
        };
        let waited = now.saturating_sub(e.asked);
        match e.mac {
            Some(mac) if now < e.seen.saturating_add(FRESH) || waited < ASK && e.tries > 0 => {
                Look::Send { mac, ask: false }
            }
            Some(mac) if e.tries < TRIES => {
                e.tries += 1;
                e.asked = now;
                Look::Send { mac, ask: true }
            }
            Some(_) => {
                (e.mac, e.asked, e.tries) = (None, now, 1);
                Look::Wait { ask: true }
            }
            None if waited < ASK => Look::Wait { ask: false },
            None if e.tries < TRIES || waited >= GONE => {
                e.tries = if waited >= GONE { 1 } else { e.tries + 1 };
                e.asked = now;
                Look::Wait { ask: true }
            }
            None => Look::Gone,
        }
    }

    /// A neighbour asked for one of our addresses and said where it is: known, but not confirmed.
    pub(crate) fn asked_us(&mut self, ip: V6, mac: [u8; 6]) {
        match self.0.iter_mut().find(|e| e.ip == ip) {
            Some(e) if e.mac == Some(mac) => {}
            Some(e) => (e.mac, e.seen, e.tries) = (Some(mac), 0, 0),
            None => self.add(Entry { ip, mac: Some(mac), seen: 0, asked: 0, tries: 0 }),
        }
    }

    /// An advertisement for `ip`. One nobody asked for never changes an address by itself: the
    /// entry is asked for again.
    pub(crate) fn answer(&mut self, ip: V6, mac: Option<[u8; 6]>, solicited: bool, replace: bool, now: u64) {
        let Some(e) = self.0.iter_mut().find(|e| e.ip == ip) else { return };
        let other = mac.is_some() && e.mac.is_some() && mac != e.mac;
        if !solicited || e.tries == 0 {
            if other {
                e.seen = 0;
            }
            return;
        }
        if other && !replace || mac.or(e.mac).is_none() {
            return;
        }
        (e.mac, e.seen, e.tries) = (mac.or(e.mac), now, 0);
    }

    /// Whether `ip` answered lately or has not been asked in vain.
    #[cfg(test)]
    pub(crate) fn mac(&self, ip: V6) -> Option<[u8; 6]> {
        self.0.iter().find(|e| e.ip == ip).and_then(|e| e.mac)
    }
}
