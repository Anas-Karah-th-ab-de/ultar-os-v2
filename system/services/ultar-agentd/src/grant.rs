//! A confirmation counts for one action only: the system dialog answers with a grant bound to
//! the digest of exactly the action it showed ([`ActionSubject`]); before that action runs the
//! helper checks the digest of what it is about to do against it, spends the grant's nonce
//! (once) and refuses a grant that is older than the question or older than a minute.

use std::sync::Mutex;
use ultar_bus::messages::sysdialog::{ActionSubject, Grant, GRANT_LIFETIME_MS};

/// How far the dialog's clock and the helper's may differ (one device, one clock; a little
/// room for the time between two readings).
pub const CLOCK_SLACK_MS: u64 = 2_000;
/// Most nonces kept at once; older ones are refused by their time anyway.
const MAX_KEPT: usize = 1024;

/// Why a grant does not let an action run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The answer carried no grant.
    NoGrant,
    /// The grant is for another action (another tool, another argument).
    OtherAction,
    /// The grant was made before the question was asked, or lies in the future.
    Stale,
    /// The grant is older than [`GRANT_LIFETIME_MS`].
    Expired,
    /// The grant was used already.
    Used,
}

/// The nonces spent, each with the time its grant was issued.
#[derive(Debug, Default)]
pub struct Ledger {
    used: Mutex<Vec<([u8; 16], u64)>>,
}

impl Ledger {
    /// An empty ledger.
    pub const fn new() -> Self {
        Self {
            used: Mutex::new(Vec::new()),
        }
    }

    /// Lets `action` run on `grant` once: the digest must be the action's, the grant must have
    /// been issued after the question (`asked_ms`) and not more than a minute before `now_ms`,
    /// and its nonce unused. Spends the nonce only when everything fits.
    pub fn spend(
        &self,
        grant: Option<&Grant>,
        action: &ActionSubject,
        asked_ms: u64,
        now_ms: u64,
    ) -> Result<(), Refusal> {
        let grant = grant.ok_or(Refusal::NoGrant)?;
        if !same(&grant.digest, &action.digest()) {
            return Err(Refusal::OtherAction);
        }
        let issued = grant.issued_ms;
        if issued.saturating_add(CLOCK_SLACK_MS) < asked_ms
            || issued > now_ms.saturating_add(CLOCK_SLACK_MS)
        {
            return Err(Refusal::Stale);
        }
        if now_ms > issued.saturating_add(GRANT_LIFETIME_MS) {
            return Err(Refusal::Expired);
        }
        let mut used = self.used.lock().unwrap_or_else(|e| e.into_inner());
        // what is older than a grant may live can never be spent again: forget it
        let oldest = now_ms.saturating_sub(GRANT_LIFETIME_MS + CLOCK_SLACK_MS);
        used.retain(|(_, at)| *at >= oldest);
        if used.iter().any(|(nonce, _)| *nonce == grant.nonce) {
            return Err(Refusal::Used);
        }
        if used.len() >= MAX_KEPT {
            used.remove(0);
        }
        used.push((grant.nonce, issued));
        Ok(())
    }
}

/// Compares two digests without stopping at the first difference.
fn same(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The helper's ledger (one per process: a grant is spent once, whichever request holds it).
pub fn ledger() -> &'static Ledger {
    static LEDGER: Ledger = Ledger::new();
    &LEDGER
}

/// Now, in milliseconds since the Unix epoch (the clock the dialog stamps its grants with).
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_800_000_000_000;

    fn send(text: &str) -> ActionSubject {
        ActionSubject::new("send_text", &[("number", "+966 50 1"), ("text", text)])
    }

    fn grant(subject: &ActionSubject, nonce: u8, issued_ms: u64) -> Grant {
        Grant::new(subject, [nonce; 16], issued_ms)
    }

    #[test]
    fn the_confirmed_action_runs_once() {
        let l = Ledger::new();
        let s = send("مرحبا");
        let g = grant(&s, 1, T0 + 10);
        assert_eq!(l.spend(Some(&g), &s, T0, T0 + 20), Ok(()));
        assert_eq!(l.spend(Some(&g), &s, T0, T0 + 30), Err(Refusal::Used));
        assert_eq!(l.spend(None, &s, T0, T0 + 30), Err(Refusal::NoGrant));
    }

    #[test]
    fn a_changed_argument_is_another_action() {
        let l = Ledger::new();
        let shown = send("سأتأخر");
        let g = grant(&shown, 2, T0 + 10);
        let changed = send("سأتأخر!");
        assert_eq!(
            l.spend(Some(&g), &changed, T0, T0 + 20),
            Err(Refusal::OtherAction)
        );
        let other_tool = ActionSubject::new("power_off", &[]);
        assert_eq!(
            l.spend(Some(&g), &other_tool, T0, T0 + 20),
            Err(Refusal::OtherAction)
        );
        // the refused tries did not spend it
        assert_eq!(l.spend(Some(&g), &shown, T0, T0 + 20), Ok(()));
    }

    #[test]
    fn a_grant_lives_one_minute_and_never_before_its_question() {
        let l = Ledger::new();
        let s = ActionSubject::new("power_off", &[]);
        let g = grant(&s, 3, T0);
        assert_eq!(
            l.spend(Some(&g), &s, T0, T0 + GRANT_LIFETIME_MS + 1),
            Err(Refusal::Expired)
        );
        // a grant from before this question (an old answer) does not count
        assert_eq!(
            l.spend(Some(&g), &s, T0 + CLOCK_SLACK_MS + 1, T0 + 5_000),
            Err(Refusal::Stale)
        );
        // nor one from the future
        assert_eq!(
            l.spend(Some(&g), &s, T0 - 10_000, T0 - CLOCK_SLACK_MS - 1),
            Err(Refusal::Stale)
        );
        assert_eq!(l.spend(Some(&g), &s, T0, T0 + GRANT_LIFETIME_MS), Ok(()));
    }

    #[test]
    fn spent_nonces_are_kept_while_they_could_still_be_valid() {
        let l = Ledger::new();
        let s = ActionSubject::new("restart", &[]);
        for n in 0..=255u8 {
            let g = grant(&s, n, T0);
            assert_eq!(l.spend(Some(&g), &s, T0, T0 + 1), Ok(()));
        }
        let again = grant(&s, 7, T0);
        assert_eq!(
            l.spend(Some(&again), &s, T0, T0 + 59_000),
            Err(Refusal::Used)
        );
    }
}
