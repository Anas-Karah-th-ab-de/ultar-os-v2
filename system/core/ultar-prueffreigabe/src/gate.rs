//! The decisions: may this request go out now, and to which address?
//!
//! ```text
//! place = Place::of_url(url)            where it should go
//! addrs = look-up of place.host         by the caller, for every request again
//! permit = gate.ask(&place, &addrs, now)?     connect to permit.addr, nowhere else
//! … a redirect as the answer: gate.redirect(&place, location, now)? → the next place, from the top
//! ```
//!
//! `now` is a clock that never goes back (milliseconds since any start): the time of a grant
//! cannot be stretched by setting the date.

use crate::grant::Grant;
use crate::place::{never, plain_addr, plain_host, Place};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Most redirects in a row.
pub const MAX_REDIRECTS: u32 = 5;

/// Why a request may not go out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denied {
    /// Nothing was approved: only source text and local files.
    NoGrant,
    /// The test was stopped.
    Stopped,
    /// The approved time is over.
    Over,
    /// The approved number of requests is used up.
    UsedUp,
    /// Too fast; ask again after this many milliseconds.
    Wait(u64),
    /// No address that is read one way only.
    Unreadable,
    /// This host was not approved.
    Host,
    /// This port was not approved.
    Port,
    /// The name leads to no address, or to one that was not approved.
    Address,
    /// Too many redirects in a row.
    Redirects,
    /// The decision could not be written down.
    Journal,
}

/// How a request was decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// It may go to this address.
    Allowed(SocketAddr),
    /// It may not.
    Refused(Denied),
    /// A redirect to an approved host; its request is asked for on its own.
    Redirected,
    /// The person or the caller stopped the test.
    Stopped,
}

/// One line of the journal. It names places, never paths, contents or credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Milliseconds since the gate was opened.
    pub at_ms: u64,
    /// Host and port asked for, as far as they were readable.
    pub place: String,
    /// The decision.
    pub verdict: Verdict,
}

/// Where the decisions are written. `false`: it could not be written, and nothing goes out.
pub trait Journal {
    /// Writes one decision.
    fn write(&mut self, entry: &Entry) -> bool;
}

/// Ends the test, from any thread, for good.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    /// Stops the test.
    pub fn now(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Whether it was stopped.
    pub fn stopped(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// The yes to exactly one request.
#[derive(Debug)]
#[must_use = "one permit is one request"]
pub struct Permit {
    /// Connect here, not to the name (it could lead elsewhere a moment later).
    pub addr: SocketAddr,
    stop: Stop,
}

impl Permit {
    /// Whether the request still may run: asked while waiting for the answer.
    pub fn holds(&self) -> bool {
        !self.stop.stopped()
    }
}

/// The gate of one test.
pub struct Gate<J: Journal> {
    grant: Option<Grant>,
    journal: J,
    stop: Stop,
    opened_ms: u64,
    used: u32,
    /// The moments of the last second's requests, oldest first.
    recent: std::collections::VecDeque<u64>,
    redirects: u32,
}

impl<J: Journal> Gate<J> {
    /// The gate for `grant`, which the person confirmed just now.
    pub fn open(grant: Grant, journal: J, now_ms: u64) -> Self {
        Self::new(Some(grant), journal, now_ms)
    }

    /// The gate without an approval: every request is refused.
    pub fn closed(journal: J, now_ms: u64) -> Self {
        Self::new(None, journal, now_ms)
    }

    fn new(grant: Option<Grant>, journal: J, opened_ms: u64) -> Self {
        Self {
            grant,
            journal,
            stop: Stop::default(),
            opened_ms,
            used: 0,
            recent: std::collections::VecDeque::new(),
            redirects: 0,
        }
    }

    /// The handle that stops this test.
    pub fn stop(&self) -> Stop {
        self.stop.clone()
    }

    /// Requests that went out.
    pub fn used(&self) -> u32 {
        self.used
    }

    /// The journal.
    pub fn journal(&self) -> &J {
        &self.journal
    }

    fn write(&mut self, place: &str, verdict: Verdict, now_ms: u64) -> bool {
        self.journal.write(&Entry {
            at_ms: now_ms.saturating_sub(self.opened_ms),
            place: place.to_owned(),
            verdict,
        })
    }

    /// Whether anything may go out now.
    fn running(&self, now_ms: u64) -> Result<&Grant, Denied> {
        let grant = self.grant.as_ref().ok_or(Denied::NoGrant)?;
        if self.stop.stopped() {
            return Err(Denied::Stopped);
        }
        let end = u64::from(grant.draft().minutes) * 60_000;
        match now_ms.checked_sub(self.opened_ms) {
            Some(gone) if gone < end => Ok(grant),
            _ => Err(Denied::Over),
        }
    }

    /// Host and port against the grant.
    fn known(&self, place: &Place, now_ms: u64) -> Result<(), Denied> {
        let grant = self.running(now_ms)?;
        // a `Place` made by hand is held to the same form
        let host = plain_host(&place.host).ok_or(Denied::Unreadable)?;
        let target = grant.target(&host).ok_or(Denied::Host)?;
        let port = target.ports.iter().any(|p| p.contains(&place.port));
        port.then_some(()).ok_or(Denied::Port)
    }

    /// The address to connect to: every address the name leads to must be approved, not only one.
    fn address(&self, place: &Place, addrs: &[IpAddr]) -> Result<SocketAddr, Denied> {
        let host = plain_host(&place.host).ok_or(Denied::Unreadable)?;
        let grant = self.grant.as_ref().ok_or(Denied::NoGrant)?;
        let nets = &grant.target(&host).ok_or(Denied::Host)?.nets;
        let approved = |a: &IpAddr| !never(*a) && nets.iter().any(|n| n.holds(*a));
        let own = host.parse::<IpAddr>().ok();
        let same = |a: &IpAddr| own.is_none_or(|o| plain_addr(o) == plain_addr(*a));
        match addrs.first() {
            Some(first) if addrs.iter().all(|a| approved(a) && same(a)) => {
                Ok(SocketAddr::new(plain_addr(*first), place.port))
            }
            _ => Err(Denied::Address),
        }
    }

    /// Pace and number. The pace counts the last full second, so no burst doubles it.
    fn room(&mut self, now_ms: u64) -> Result<(), Denied> {
        let draft = self.running(now_ms)?.draft();
        let (rate, requests) = (draft.rate as usize, draft.requests);
        if self.used >= requests {
            return Err(Denied::UsedUp);
        }
        while self.recent.front().is_some_and(|t| now_ms >= t + 1000) {
            self.recent.pop_front();
        }
        match self.recent.front() {
            Some(first) if self.recent.len() >= rate => Err(Denied::Wait(first + 1000 - now_ms)),
            _ => Ok(()),
        }
    }

    /// May a request go to `place`, whose name leads to `addrs` now?
    pub fn ask(
        &mut self,
        place: &Place,
        addrs: &[IpAddr],
        now_ms: u64,
    ) -> Result<Permit, Denied> {
        let decided = self
            .known(place, now_ms)
            .and_then(|()| self.address(place, addrs))
            .and_then(|addr| self.room(now_ms).map(|()| addr));
        let name = format!("{}:{}", place.host, place.port);
        let verdict = decided.map_or_else(Verdict::Refused, Verdict::Allowed);
        // written before anything goes out; waiting is no decision and does not fill the journal
        let silent = matches!(decided, Err(Denied::Wait(_)));
        if !silent && !self.write(&name, verdict, now_ms) {
            return Err(Denied::Journal);
        }
        let addr = decided?;
        self.used += 1;
        self.recent.push_back(now_ms);
        Ok(Permit {
            addr,
            stop: self.stop.clone(),
        })
    }

    /// Where the redirect `location` of an answer from `from` leads, when that is approved too.
    /// The request there is looked up and asked for again.
    pub fn redirect(
        &mut self,
        from: &Place,
        location: &str,
        now_ms: u64,
    ) -> Result<Place, Denied> {
        let next = from.follow(location).ok_or(Denied::Unreadable);
        let decided = next.and_then(|to| {
            if self.redirects >= MAX_REDIRECTS {
                return Err(Denied::Redirects);
            }
            self.known(&to, now_ms).map(|()| to)
        });
        let name = match &decided {
            Ok(to) => format!("{}:{}", to.host, to.port),
            // what was refused is named as far as it is a place at all
            Err(_) => from.follow(location).map_or_else(
                || "unreadable".to_owned(),
                |to| format!("{}:{}", to.host, to.port),
            ),
        };
        let verdict = match &decided {
            Ok(_) => Verdict::Redirected,
            Err(why) => Verdict::Refused(*why),
        };
        if !self.write(&name, verdict, now_ms) {
            return Err(Denied::Journal);
        }
        self.redirects += 1;
        decided
    }

    /// An answer that was no redirect: the next redirect is the first of its row.
    pub fn answered(&mut self) {
        self.redirects = 0;
    }

    /// Stops the test and writes it down.
    pub fn end(&mut self, now_ms: u64) {
        self.stop.now();
        let _ = self.write("", Verdict::Stopped, now_ms);
    }
}
