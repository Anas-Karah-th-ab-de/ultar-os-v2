//! What the rules per network card and per user mean for the cards that are there (OFFEN-PLAN 8.2b,
//! `docs/archiv/integration/netz-ton-mehrfach.md`): asked for every packet, so kept as one bit per card.
//!
//! * **Closed** (`karte <name> zu`, `ultar_firewall::karte`): nothing comes in over the card but the
//!   answers to what went out.
//! * **A user's cards** (`nutzer <uid> nur …|aus`): what a socket of that user sends leaves through
//!   these cards or not at all – also when the way to the internet is another one, and also for a
//!   connection from before the rule ([`crate::socket::rules_changed`]). A socket belongs to the user
//!   its maker acts for ([`acts_for`]).
//! * **Not a way to the internet** (`internet aus` to `/sys/class/net/<if>/ultar_ipv4`): the network of
//!   the machines, a camera's: its own addresses are reached, its router leads nowhere.
//! * **Shared with** (`teilen an|lan`, OFFEN-PLAN 8.1): the devices behind the card are guests that use
//!   this device's way out ([`crate::weiter`]). Such a card is closed and no way to the internet by
//!   itself; what it takes all the same are single ports (`karte <name> nimmt …`).

use crate::isolation::Isolation;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;
use ultar_firewall::karte::Karten;

/// A set of cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cards(u64);

impl Cards {
    /// Every one, also one that comes later: no rule.
    pub const ALL: Cards = Cards(u64::MAX);
    /// None at all.
    pub const NONE: Cards = Cards(0);

    /// Whether card `n` is among them (from the 64th on: only without a rule).
    pub fn has(self, n: usize) -> bool {
        self == Cards::ALL || n < 63 && self.0 >> n & 1 == 1
    }

    /// All the others (up to the 63rd).
    fn but(self) -> Cards {
        Cards(!self.0 & ((1 << 63) - 1))
    }

    fn of(numbers: impl Iterator<Item = usize>) -> Cards {
        Cards(numbers.filter(|n| *n < 63).fold(0, |m, n| m | 1 << n))
    }
}

static CLOSED: Mutex<Cards> = Mutex::new(Cards(0));
static USERS: Mutex<Vec<(u32, Cards)>> = Mutex::new(Vec::new());
/// Ports open on one card only: its number, protocol, port, whose socket.
static TAKES: Mutex<Vec<(usize, u8, u16, u32)>> = Mutex::new(Vec::new());
/// Whether any card is closed, whether any user has a rule: most packets ask only these.
static ANY_CLOSED: AtomicBool = AtomicBool::new(false);
static ANY_USER: AtomicBool = AtomicBool::new(false);
static LOCAL: AtomicU64 = AtomicU64::new(0);
/// The cards guests are behind, and those of them whose guests may also reach the networks around
/// this device.
static GUESTS: AtomicU64 = AtomicU64::new(0);
static GUESTS_LAN: AtomicU64 = AtomicU64::new(0);

/// What the devices behind a card may use of this device's networks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Share {
    /// Nothing: they are no guests.
    No,
    /// The internet.
    Internet,
    /// The internet and the networks this device is in.
    Lan,
}

impl Share {
    /// The word in `ultar_ipv4`.
    pub fn word(self) -> &'static str {
        match self {
            Share::No => "aus",
            Share::Internet => "an",
            Share::Lan => "lan",
        }
    }
}

/// The rules changed, or a card came: `names` in the order of their numbers.
pub fn refresh(names: &[String], rules: &Karten) {
    let number = |name: &str| names.iter().position(|n| n == name);
    let closed = Cards::of(names.iter().enumerate().filter(|(_, n)| rules.zu(n)).map(|(i, _)| i));
    let takes = rules.nimmt().iter().filter_map(|t| Some((number(t.karte.name())?, t.proto, t.port, t.nutzer))).collect();
    let users: Vec<(u32, Cards)> = rules.nutzer().map(|(u, cards)| (u, Cards::of(cards.iter().filter_map(|k| number(k.name()))))).collect();
    ANY_CLOSED.store(closed != Cards(0), Ordering::Relaxed);
    ANY_USER.store(!users.is_empty(), Ordering::Relaxed);
    *CLOSED.lock() = closed;
    *USERS.lock() = users;
    *TAKES.lock() = takes;
}

/// Whether nothing may come in uninvited over card `n`: it is closed, or guests are behind it.
pub fn closed(n: Option<usize>) -> bool {
    n.is_some_and(|n| ANY_CLOSED.load(Ordering::Relaxed) && CLOSED.lock().has(n) || guests(n))
}

/// Whether `port` is open on card `n` alone, for a socket of `user`.
pub fn takes(n: Option<usize>, proto: u8, port: u16, user: u32) -> bool {
    n.is_some_and(|n| TAKES.lock().contains(&(n, proto, port, user)))
}

/// Whether the devices behind card `n` are guests that share this device's way out.
pub fn guests(n: usize) -> bool {
    n < 64 && GUESTS.load(Ordering::Relaxed) >> n & 1 == 1
}

/// What they may use.
pub fn share(n: usize) -> Share {
    match guests(n) {
        true if GUESTS_LAN.load(Ordering::Relaxed) >> n & 1 == 1 => Share::Lan,
        true => Share::Internet,
        false => Share::No,
    }
}

/// Sets it (`false`: a card with a number no rule can name).
pub fn set_share(n: usize, share: Share) -> bool {
    let bit = 1u64 << (n & 63);
    let set = |m: &AtomicU64, on: bool| if on { m.fetch_or(bit, Ordering::Relaxed) } else { m.fetch_and(!bit, Ordering::Relaxed) };
    if n < 63 {
        set(&GUESTS_LAN, share == Share::Lan);
        set(&GUESTS, share != Share::No);
    }
    n < 63
}

/// The cards with guests.
pub fn inside() -> Cards {
    Cards(GUESTS.load(Ordering::Relaxed))
}

/// The cards without guests: the ways out of theirs.
pub fn outside() -> Cards {
    inside().but()
}

/// The cards what user `uid` sends may leave through.
pub fn of(uid: u32) -> Cards {
    if !ANY_USER.load(Ordering::Relaxed) {
        return Cards::ALL;
    }
    USERS.lock().iter().find(|u| u.0 == uid).map_or(Cards::ALL, |u| u.1)
}

/// The user a process acts for: who made the outermost user namespace it is in – every id in there
/// is that user's –, else its own effective id.
pub fn acts_for(iso: &Isolation) -> u32 {
    iso.userns.as_ref().map_or(iso.cred.euid(), |n| n.outermost_owner())
}

/// Whether the router behind card `n` is no way out (behind one with guests there is none).
pub fn local(n: usize) -> bool {
    n < 64 && (LOCAL.load(Ordering::Relaxed) | GUESTS.load(Ordering::Relaxed)) >> n & 1 == 1
}

/// Sets it.
pub fn set_local(n: usize, on: bool) {
    if n < 64 && on {
        LOCAL.fetch_or(1 << n, Ordering::Relaxed);
    } else if n < 64 {
        LOCAL.fetch_and(!(1 << n), Ordering::Relaxed);
    }
}
