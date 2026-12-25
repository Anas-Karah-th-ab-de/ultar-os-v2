//! What became of the gate's connections, site by site, for the browser's window: a tunnel
//! (HTTPS) that is not made cannot carry a page that says why, and WebKit shows an empty one
//! then. The window looks here when a page has finished loading, and says it itself.

use super::Refusal;
use crate::engine::certificate::Flaw;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

/// Most sites kept in mind; beyond it those without a connection go.
const MAX_SITES: usize = 64;

/// Why a site was not reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Its address lies on this device or in the home network.
    Local,
    /// It does not answer, or nobody knows its name.
    Unreachable,
    /// It is this device itself, which no page is ever opened from.
    Device,
    /// A page of the home network led out of it: its gate goes to that one address alone.
    Outside,
    /// The engine does not take its certificate, for this reason. (No gate says that: what goes
    /// through it is sealed.)
    Certificate(Flaw),
}

/// What is known of one site.
#[derive(Debug, Default)]
struct Site {
    /// Its connections that run now.
    running: u32,
    /// When it was reached last.
    reached: Option<Instant>,
    /// When it was not, last, and why.
    refused: Option<(Instant, Why)>,
}

/// The sites of a gate: the gate writes, the window reads (clones are the same list).
#[derive(Clone, Debug, Default)]
pub struct Sites(Arc<Mutex<HashMap<String, Site>>>);

/// A connection to a site that runs until this is dropped.
pub struct Running(Sites, String);

impl Drop for Running {
    fn drop(&mut self) {
        self.0
            .with(&self.1, |s| s.running = s.running.saturating_sub(1));
    }
}

impl Sites {
    fn with(&self, host: &str, change: impl FnOnce(&mut Site)) {
        let mut sites = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if sites.len() >= MAX_SITES && !sites.contains_key(host) {
            sites.retain(|_, s| s.running > 0);
        }
        change(sites.entry(host.to_owned()).or_default());
    }

    /// `host` was reached: its connection runs until what this returns is dropped.
    pub fn reached(&self, host: &str) -> Running {
        self.with(host, |s| {
            s.running += 1;
            s.reached = Some(Instant::now());
        });
        Running(self.clone(), host.to_owned())
    }

    /// The gate answered a request for `host` with `refusal`.
    pub(super) fn note(&self, host: &str, refusal: &Refusal) {
        match refusal {
            Refusal::Forbidden => self.refused(host, Why::Local),
            Refusal::Unreachable => self.refused(host, Why::Unreachable),
            Refusal::BadRequest | Refusal::TooLarge => {}
        }
    }

    /// `host` was not reached.
    pub fn refused(&self, host: &str, why: Why) {
        self.with(host, |s| s.refused = Some((Instant::now(), why)));
    }

    /// Why nothing of `host` came since `since`; `None` when something may have: it was reached
    /// since, a connection to it runs, or nobody asked for it.
    pub fn why(&self, host: &str, since: Instant) -> Option<Why> {
        let sites = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let site = sites.get(host.trim_matches(['[', ']']))?;
        let came = site.running > 0 || site.reached.is_some_and(|at| at >= since);
        let (at, why) = site.refused?;
        (at >= since && !came).then_some(why)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_site_that_did_not_come_at_all_has_a_reason() {
        let sites = Sites::default();
        let begin = Instant::now();
        assert_eq!(sites.why("a.example", begin), None, "nobody asked");
        sites.refused("a.example", Why::Unreachable);
        assert_eq!(sites.why("a.example", begin), Some(Why::Unreachable));
        assert_eq!(sites.why("b.example", begin), None);
        // of an earlier page
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(sites.why("a.example", Instant::now()), None);
        // reached meanwhile, and by a connection of before that still runs
        let running = sites.reached("a.example");
        assert_eq!(sites.why("a.example", begin), None);
        let next = Instant::now();
        sites.refused("a.example", Why::Unreachable);
        assert_eq!(sites.why("a.example", next), None, "one still runs");
        drop(running);
        assert_eq!(sites.why("a.example", next), Some(Why::Unreachable));
        sites.refused("2001:db8::1", Why::Local);
        assert_eq!(sites.why("[2001:db8::1]", begin), Some(Why::Local));
    }

    #[test]
    fn it_does_not_grow() {
        let sites = Sites::default();
        let _runs = sites.reached("stays.example");
        for i in 0..1000 {
            sites.refused(&format!("{i}.example"), Why::Local);
        }
        let kept = sites.0.lock().unwrap();
        assert!(kept.len() <= MAX_SITES && kept.contains_key("stays.example"));
    }
}
