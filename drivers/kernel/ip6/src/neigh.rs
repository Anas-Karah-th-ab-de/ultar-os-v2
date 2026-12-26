//! A neighbour table: which Ethernet address an address on the link has (RFC 4861 §7.2 and §7.3, with
//! fewer states). An IPv6 interface has one of its own, the kernel one for IPv4 (ARP).
//!
//! Learned only from answers to our own questions and from questions to us. An entry is trusted for
//! 30 s after its last answer; then it is still used, but asked for again – after the last question
//! without an answer it is forgotten, so a router that went away or was replaced is noticed.

use alloc::vec::Vec;

/// Most entries (one that never answered makes room, else the one unused for longest).
pub(crate) const MAX: usize = 256;
/// How long an answer counts, in ms.
const FRESH: u64 = 30_000;

/// How often is asked.
#[derive(Clone, Copy)]
pub struct Pace {
    /// Time between two questions, in ms.
    pub ask: u64,
    /// Questions without an answer until the neighbour counts as gone.
    pub tries: u8,
    /// How long it then stays gone before it is asked for again, in ms.
    pub gone: u64,
}

/// As RFC 4861 §10 has it; how long a neighbour stays gone is not in there.
const ND: Pace = Pace { ask: 1_000, tries: 3, gone: 4_000 };

struct Entry<A> {
    ip: A,
    mac: Option<[u8; 6]>,
    /// last answer
    seen: u64,
    /// last question
    asked: u64,
    tries: u8,
}

/// What to do with a packet for a neighbour.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    /// Send it to `mac`; `ask`: and ask whether it is still there.
    Send {
        /// The Ethernet address.
        mac: [u8; 6],
        /// A question is due.
        ask: bool,
    },
    /// Not known yet.
    Wait {
        /// A question is due.
        ask: bool,
    },
    /// Nobody answers.
    Gone,
}

/// The table; `A`: what a neighbour is known by.
pub struct Table<A> {
    all: Vec<Entry<A>>,
    pace: Pace,
}

impl<A: Copy + PartialEq> Default for Table<A> {
    fn default() -> Self {
        Table::new(ND)
    }
}

impl<A: Copy + PartialEq> Table<A> {
    /// An empty one.
    pub const fn new(pace: Pace) -> Self {
        Table { all: Vec::new(), pace }
    }

    /// Only the neighbours `keep` names stay.
    pub fn retain(&mut self, keep: impl Fn(A) -> bool) {
        self.all.retain(|e| keep(e.ip));
    }

    pub(crate) fn len(&self) -> usize {
        self.all.len()
    }

    fn add(&mut self, e: Entry<A>) {
        if self.all.len() >= MAX {
            let first = self.all.iter().enumerate().min_by_key(|(_, e)| (e.mac.is_some(), e.seen.max(e.asked)));
            if let Some(i) = first.map(|(i, _)| i) {
                self.all.swap_remove(i);
            }
        }
        self.all.push(e);
    }

    /// A packet is to go to `ip` now.
    pub fn look(&mut self, ip: A, now: u64) -> Look {
        let Pace { ask: pause, tries, gone } = self.pace;
        let Some(e) = self.all.iter_mut().find(|e| e.ip == ip) else {
            self.add(Entry { ip, mac: None, seen: 0, asked: now, tries: 1 });
            return Look::Wait { ask: true };
        };
        let waited = now.saturating_sub(e.asked);
        match e.mac {
            Some(mac) if now < e.seen.saturating_add(FRESH) || waited < pause && e.tries > 0 => {
                Look::Send { mac, ask: false }
            }
            Some(mac) if e.tries < tries => {
                e.tries += 1;
                e.asked = now;
                Look::Send { mac, ask: true }
            }
            Some(_) => {
                (e.mac, e.asked, e.tries) = (None, now, 1);
                Look::Wait { ask: true }
            }
            None if waited < pause => Look::Wait { ask: false },
            None if e.tries < tries || waited >= gone => {
                e.tries = if waited >= gone { 1 } else { e.tries + 1 };
                e.asked = now;
                Look::Wait { ask: true }
            }
            None => Look::Gone,
        }
    }

    /// A neighbour asked for one of our addresses and said where it is: known, but not confirmed.
    pub fn asked_us(&mut self, ip: A, mac: [u8; 6]) {
        match self.all.iter_mut().find(|e| e.ip == ip) {
            Some(e) if e.mac == Some(mac) => {}
            Some(e) => (e.mac, e.seen, e.tries) = (Some(mac), 0, 0),
            None => self.add(Entry { ip, mac: Some(mac), seen: 0, asked: 0, tries: 0 }),
        }
    }

    /// An advertisement for `ip`. One nobody asked for never changes an address by itself: the
    /// entry is asked for again. `true`: it answered a question.
    pub fn answer(&mut self, ip: A, mac: Option<[u8; 6]>, solicited: bool, replace: bool, now: u64) -> bool {
        let Some(e) = self.all.iter_mut().find(|e| e.ip == ip) else { return false };
        let other = mac.is_some() && e.mac.is_some() && mac != e.mac;
        if !solicited || e.tries == 0 {
            if other {
                e.seen = 0;
            }
            return false;
        }
        if other && !replace || mac.or(e.mac).is_none() {
            return false;
        }
        (e.mac, e.seen, e.tries) = (mac.or(e.mac), now, 0);
        true
    }

    /// Whether `ip` answered lately or has not been asked in vain.
    #[cfg(test)]
    pub(crate) fn mac(&self, ip: A) -> Option<[u8; 6]> {
        self.all.iter().find(|e| e.ip == ip).and_then(|e| e.mac)
    }
}
