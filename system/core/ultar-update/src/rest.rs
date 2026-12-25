//! The service between two runs: it ends by itself when nobody needs it and is started again
//! by a call, its timer or a drive (`wake` and `idle_stop` of its service file, OFFEN-PLAN 3.6).
//!
//! What it must still know then is kept in [`crate::runstate`]; here is when it may end, how
//! it ends without losing a call or cutting an operation, and what makes its timer look again
//! at once while it runs.

use crate::bootctl::BootControl;
use crate::contract::SERVICE;
use crate::policy::Policy;
use crate::service::{lock, Core};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};
use ultar_bus::{Client, IncomingRequest, ServiceEndpoint};
use ultar_svckit::quiet::{give_back, Quiet};

/// The longest the service sleeps, in seconds: the timer of its service file (`timer:1h`) and
/// a margin for the start.
pub const SLEEPS_AT_MOST: u64 = 60 * 60 + 5 * 60;

/// Makes the timer look again before its time: the network became usable, or the person's
/// settings are known.
#[derive(Default)]
pub struct Alarm {
    rung: Mutex<bool>,
    bell: Condvar,
    settled: AtomicBool,
}

impl Alarm {
    /// Ends the wait that runs now (or the next one).
    pub fn ring(&self) {
        *lock(&self.rung) = true;
        self.bell.notify_all();
    }

    /// Waits for a ring, at most `most`.
    pub fn wait(&self, most: Duration) {
        let rung = lock(&self.rung);
        let waited = self.bell.wait_timeout_while(rung, most, |rung| !*rung);
        *waited.unwrap_or_else(PoisonError::into_inner).0 = false;
    }

    /// The person's settings were read and applied.
    pub(crate) fn settle(&self) {
        self.settled.store(true, Ordering::SeqCst);
        self.ring();
    }

    /// Waits until the settings are known, at most `most` (the stored policy counts then).
    pub(crate) fn wait_settled(&self, most: Duration) {
        let end = Instant::now() + most;
        while !self.settled.load(Ordering::SeqCst) {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            self.wait(left);
        }
    }
}

impl<B: BootControl> Core<B> {
    /// Whether the automatic run could miss its window while the service sleeps: the window (or
    /// what is left of it) is shorter than the sleep and begins before the next look.
    pub fn window_would_pass(&self) -> bool {
        let policy = Policy::load(&self.state_dir.join("policy")).0;
        let now = self.clock.now_unix();
        let due = self.automatic_due_at(lock(&self.guard).interval);
        policy.automatic
            && due <= now + SLEEPS_AT_MOST
            && policy.passes_within(now.max(due), now + SLEEPS_AT_MOST, SLEEPS_AT_MOST)
    }

    /// Takes the operation slot for good: from here on no operation begins. `false` when one
    /// runs. A policy that is just being stored is finished first.
    fn close(&self) -> bool {
        let taken = self.take_slot();
        if taken {
            drop(lock(&self.engine));
        }
        taken
    }
}

/// How the service ends for quiet.
pub struct Rest {
    client: Client,
    /// Since when nobody needed it.
    pub(crate) quiet: Quiet,
}

impl Rest {
    /// With the quiet the service manager gave (`idle_stop`; without one it never ends).
    pub fn new(client: Client, quiet: Quiet) -> Self {
        Self { client, quiet }
    }

    /// Gives the name back, answers with `late` what was still on its way, and closes the
    /// service: `None`. When a late call began an operation (or the timer did meanwhile), the
    /// name is taken back and the service goes on with the endpoint returned.
    pub(crate) fn leave<B: BootControl>(
        &self,
        core: &Core<B>,
        endpoint: ServiceEndpoint,
        late: impl FnMut(IncomingRequest),
    ) -> Option<ServiceEndpoint> {
        if give_back(&self.client, &endpoint, SERVICE, late).is_none() {
            return Some(endpoint);
        }
        if core.close() {
            return None;
        }
        // (the bus is gone: the caller's loop ends with the old endpoint)
        Some(self.client.register(SERVICE).unwrap_or(endpoint))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_ring_ends_the_wait_and_is_not_lost_before_it() {
        let alarm = Arc::new(Alarm::default());
        let started = Instant::now();
        alarm.ring();
        alarm.wait(Duration::from_secs(20));
        let other = alarm.clone();
        let ringer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            other.ring();
        });
        alarm.wait(Duration::from_secs(20));
        assert!(started.elapsed() < Duration::from_secs(10));
        ringer.join().unwrap();
        // without a ring it lasts its time, and a used ring does not count twice
        let started = Instant::now();
        alarm.wait(Duration::from_millis(60));
        assert!(started.elapsed() >= Duration::from_millis(60));
    }

    #[test]
    fn the_first_run_waits_for_the_settings_but_not_for_ever() {
        let alarm = Alarm::default();
        let started = Instant::now();
        // the network rings first: that is not what it waits for
        alarm.ring();
        alarm.wait_settled(Duration::from_millis(80));
        assert!(started.elapsed() >= Duration::from_millis(80));
        alarm.settle();
        let started = Instant::now();
        alarm.wait_settled(Duration::from_secs(20));
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
