//! "Quiet ends the service": a service started for a call (`wake` in its service file)
//! stops by itself once nobody has needed it for a while, and is started again by the next
//! call. The service manager gives the time (`idle_stop` in the service file) in
//! [`IDLE_ENV`]; without it a service runs until it is stopped.
//!
//! Needed means: a call, work on a helper thread, or the service saying so itself
//! ([`Service::in_use`] – an open stream, a connection kept for an app). Events of
//! subscriptions do not count: a chatty topic must not keep a service awake.
//!
//! Leaving loses no call: the name is given back first and the broker confirms it
//! (`Client::release`), every call that was already on its way is answered, and only then
//! the program ends with success. A call that comes after the name is gone wakes the
//! service again (broker and service manager see to that).
//!
//! A program with a loop of its own (the updater, the system dialogs) uses [`Quiet`] and
//! [`give_back`] for the same.

use crate::serve::{feed, Bus, Input, Service};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use ultar_bus::{Client, IncomingRequest, ServiceEndpoint};
use ultar_service::log::{Level, Record};

/// Environment variable with the seconds of quiet after which the service leaves.
pub const IDLE_ENV: &str = "ULTAR_IDLE_STOP";
/// Shortest and longest quiet accepted.
pub const IDLE_RANGE: std::ops::RangeInclusive<u64> = 5..=86_400;
/// How long calls still on their way are waited for after the name is given back.
const DRAIN: Duration = Duration::from_millis(150);

/// When the service was last needed and how much quiet it may have.
#[derive(Debug)]
pub struct Quiet {
    after: Option<Duration>,
    last: Instant,
}

impl Quiet {
    /// From [`IDLE_ENV`] (absent or out of range: never leaves).
    pub fn from_env() -> Self {
        let seconds = std::env::var(IDLE_ENV).ok().and_then(|v| v.parse().ok());
        Self::new(seconds)
    }

    /// `seconds` of quiet, from now on (`None` or out of range: never leaves).
    pub fn new(seconds: Option<u64>) -> Self {
        Self {
            after: seconds
                .filter(|s| IDLE_RANGE.contains(s))
                .map(Duration::from_secs),
            last: Instant::now(),
        }
    }

    /// The service was needed just now. Whoever finds it in use when the quiet is over says so
    /// too: the wait below is nothing from then on, and its loop would run without a pause.
    pub fn used(&mut self, now: Instant) {
        self.last = now;
    }

    /// The loop's wait, shortened to the moment the quiet is over.
    pub fn wait(&self, wait: Duration, now: Instant) -> Duration {
        match self.after {
            Some(after) => wait.min((self.last + after).saturating_duration_since(now)),
            None => wait,
        }
    }

    /// Whether the quiet is over.
    pub fn due(&self, now: Instant) -> bool {
        self.after
            .is_some_and(|after| now.saturating_duration_since(self.last) >= after)
    }
}

/// Gives the name `service` back and hands every call that was still on its way to `late`; how
/// many those were. `None`: the broker did not confirm, the name is still held.
pub fn give_back(
    client: &Client,
    endpoint: &ServiceEndpoint,
    service: &str,
    mut late: impl FnMut(IncomingRequest),
) -> Option<usize> {
    client.release(service).ok()?;
    let mut calls = 0;
    while let Ok(request) = endpoint.recv_timeout(DRAIN) {
        calls += 1;
        late(request);
    }
    Some(calls)
}

/// Tries to leave: `true` when the service gave its name back and nothing is left to do;
/// `false` when it is still needed (it keeps or takes its name again and goes on).
pub(crate) fn leave<S: Service>(
    service: &mut S,
    bus: &Bus<'_, S>,
    rx: &Receiver<Input<S>>,
) -> bool {
    if service.in_use() || bus.busy.load(Ordering::SeqCst) > 0 {
        return false;
    }
    let name = service.name();
    if bus.session.client().release(name).is_err() {
        return false;
    }
    let mut late = false;
    loop {
        match rx.recv_timeout(DRAIN) {
            Ok(Input::Request(r)) => {
                late = true;
                service.request(*r, bus);
            }
            Ok(Input::Done(done)) => done(service, bus),
            Ok(Input::Event(e)) => service.event(*e, bus),
            Ok(Input::Gone(topic)) => service.gone(&topic, bus),
            Ok(Input::Stop) => return true,
            Err(_) if bus.busy.load(Ordering::SeqCst) > 0 => {}
            Err(_) => break,
        }
    }
    if !service.in_use() {
        service.leaving();
        let word = if late { "after_late_calls" } else { "quiet" };
        bus.logger.emit(
            Record::new(Level::Info, "svc.leave")
                .word("service", name)
                .word("why", word),
        );
        return true;
    }
    // a late call made it needed again: take the name back and go on
    match bus.session.register(name) {
        Ok(endpoint) => {
            let fed = feed(
                bus.tx.clone(),
                move || endpoint.recv(),
                |r| Input::Request(Box::new(r)),
            );
            fed.is_err()
        }
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_is_due_only_after_its_time_and_only_when_asked_for() {
        let start = Instant::now();
        let mut quiet = Quiet::new(Some(10));
        assert!(!quiet.due(start + Duration::from_secs(9)));
        quiet.used(start + Duration::from_secs(9));
        assert!(!quiet.due(start + Duration::from_secs(15)));
        assert!(quiet.due(start + Duration::from_secs(20)));
        let wait = quiet.wait(Duration::from_secs(3600), start + Duration::from_secs(12));
        assert!(wait <= Duration::from_secs(7));
        // no time, or a silly one: the service stays
        for never in [None, Some(0), Some(1), Some(1_000_000)] {
            let quiet = Quiet::new(never);
            assert!(!quiet.due(start + Duration::from_secs(900_000)));
            assert_eq!(
                quiet.wait(Duration::from_secs(60), start),
                Duration::from_secs(60)
            );
        }
    }
}
