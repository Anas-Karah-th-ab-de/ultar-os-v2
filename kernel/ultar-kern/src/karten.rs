//! What the rules per network card and per user mean for the cards that are there (OFFEN-PLAN 8.2b,
//! `docs/integration/netz-ton-mehrfach.md`): asked for every packet, so kept as one bit per card.
//!
//! * **Closed** (`karte <name> zu`, `ultar_firewall::karte`): nothing comes in over the card but the
//!   answers to what went out.
//! * **A user's cards** (`nutzer <uid> nur …|aus`): what a socket of that user sends leaves through
//!   these cards or not at all – also when the way to the internet is another one, and also for a
//!   connection from before the rule ([`crate::socket::rules_changed`]). A socket belongs to the user
//!   its maker acts for ([`acts_for`]).
//! * **Not a way to the internet** (`internet aus` to `/sys/class/net/<if>/ultar_ipv4`): the network of
//!   the machines, a camera's: its own addresses are reached, its router leads nowhere.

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

    fn of(numbers: impl Iterator<Item = usize>) -> Cards {
        Cards(numbers.filter(|n| *n < 63).fold(0, |m, n| m | 1 << n))
    }
}

static CLOSED: Mutex<Cards> = Mutex::new(Cards(0));
static USERS: Mutex<Vec<(u32, Cards)>> = Mutex::new(Vec::new());
/// Whether any card is closed, whether any user has a rule: most packets ask only these.
static ANY_CLOSED: AtomicBool = AtomicBool::new(false);
static ANY_USER: AtomicBool = AtomicBool::new(false);
static LOCAL: AtomicU64 = AtomicU64::new(0);

/// The rules changed, or a card came: `names` in the order of their numbers.
pub fn refresh(names: &[String], rules: &Karten) {
    let number = |name: &str| names.iter().position(|n| n == name);
    let closed = Cards::of(names.iter().enumerate().filter(|(_, n)| rules.zu(n)).map(|(i, _)| i));
    let users: Vec<(u32, Cards)> = rules.nutzer().map(|(u, cards)| (u, Cards::of(cards.iter().filter_map(|k| number(k.name()))))).collect();
    ANY_CLOSED.store(closed != Cards(0), Ordering::Relaxed);
    ANY_USER.store(!users.is_empty(), Ordering::Relaxed);
    *CLOSED.lock() = closed;
    *USERS.lock() = users;
}

/// Whether nothing may come in uninvited over card `n`.
pub fn closed(n: Option<usize>) -> bool {
    ANY_CLOSED.load(Ordering::Relaxed) && n.is_some_and(|n| CLOSED.lock().has(n))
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

/// Whether the router behind card `n` is no way out.
pub fn local(n: usize) -> bool {
    n < 64 && LOCAL.load(Ordering::Relaxed) >> n & 1 == 1
}

/// Sets it.
pub fn set_local(n: usize, on: bool) {
    if n < 64 && on {
        LOCAL.fetch_or(1 << n, Ordering::Relaxed);
    } else if n < 64 {
        LOCAL.fetch_and(!(1 << n), Ordering::Relaxed);
    }
}
