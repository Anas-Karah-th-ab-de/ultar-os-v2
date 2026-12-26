//! "A call wakes the service": a permitted call to a service nobody offers is kept for a
//! moment while the broker asks the service manager (`init.wake`) to start whoever is woken
//! by that call. When the service registers, the kept calls go to it; when the service
//! manager knows nobody for the name, or the service does not come in time, callers are told
//! "unknown service" as before. When it cannot start the service now (it rests after crashes),
//! they are told that at once ([`ErrorCode::ServiceDown`]).
//!
//! "A topic wakes the service": after a permitted publication the service manager is asked
//! the same way whether a service is woken by that topic (`topic:<name>` in the place of the
//! service name) – at most once per [`TOPIC_PAUSE`] and topic, whatever the answer, as long
//! as no service has left since: the one that is gone may be the one the topic is for. A
//! retained topic that says the same as before asks nothing (a service that was woken itself
//! publishes its state again). Nothing is kept for it: the woken service gets the value of a
//! retained topic when it subscribes. Before the service manager is on the bus nobody is
//! asked: whoever must know what is said that early starts with the system.
//!
//! * Only permitted calls wake: the right to call is checked before anything is kept.
//! * The broker asks with its own identity ([`BROKER_IDENTITY`]) – no connection has it.
//! * Bounded: at most `max_held.calls` calls and `max_held.bytes` wait; the service manager is
//!   asked about one name at most once per [`ASK_PAUSE`]; a name nobody is woken by is
//!   remembered for [`NOBODY_FOR`] so that a caller of an absent service is answered at once.

use super::route::{forward, Rules};
use super::state::{ConnId, Pending, Queued, State};
use crate::error::ErrorCode;
use crate::fds::Fds;
use crate::message::{decode, encode, Message};
use crate::messages::init::{
    Wake, WakeOutcome, WakeReply, BROKER_IDENTITY, SERVICE as INIT, WAKE_METHOD, WAKE_TOPIC_PREFIX,
};
use crate::wire::{Envelope, Kind};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The broker as the caller of its own requests (no connection has this id).
pub(crate) const BROKER: ConnId = ConnId::MAX;
/// The service manager is asked about one name at most this often.
const ASK_PAUSE: Duration = Duration::from_secs(2);
/// How long "nobody is woken by this name" is remembered.
const NOBODY_FOR: Duration = Duration::from_secs(30);

/// The service manager is asked about one topic at most this often.
const TOPIC_PAUSE: Duration = Duration::from_secs(30);
/// Topics remembered at most (beyond it the ones whose pause is over are forgotten).
const MAX_TOPICS: usize = 1024;
/// Open descriptors all waiting calls together may hold.
const MAX_HELD_FDS: usize = 32;

/// A call that waits for its service.
struct Held {
    caller: ConnId,
    origin: String,
    envelope: Envelope,
    /// Descriptors that came with the call; closed with it when it is dropped.
    fds: Fds,
    expires: Instant,
}

/// The calls that wait and what the service manager was asked.
#[derive(Default)]
pub(crate) struct Waking {
    held: Vec<Held>,
    bytes: usize,
    /// When the service manager was last asked about a name.
    asked: HashMap<String, Instant>,
    /// The broker's open questions: request id to name.
    questions: HashMap<u64, String>,
    /// Names nobody is woken by, and since when that is known.
    nobody: HashMap<String, Instant>,
    /// Names whose service cannot be started now, and since when that is known.
    down: HashMap<String, Instant>,
    /// Topics the service manager was asked about, and when.
    topics: HashMap<String, Instant>,
}

impl Waking {
    /// Calls waiting right now.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.held.len()
    }

    /// A connection is gone: its waiting calls are dropped.
    pub(crate) fn forget_caller(&mut self, conn: ConnId) {
        let before = self.bytes;
        let mut freed = 0;
        self.held.retain(|h| {
            if h.caller == conn {
                freed += h.envelope.payload.len();
            }
            h.caller != conn
        });
        self.bytes = before.saturating_sub(freed);
    }

    /// A service gave its name back or is gone: it no longer hears the topics itself, so the
    /// service manager is asked again about the next publication of each.
    pub(crate) fn service_left(&mut self) {
        self.topics.clear();
    }

    /// Takes the calls for `service` out (all of them, or only the expired ones of every
    /// service when `service` is `None`).
    fn take(&mut self, service: Option<&str>, now: Instant) -> Vec<Held> {
        let (out, keep): (Vec<Held>, Vec<Held>) =
            self.held.drain(..).partition(|h| match service {
                Some(name) => h.envelope.target == name,
                None => h.expires <= now,
            });
        self.held = keep;
        self.bytes = self.held.iter().map(|h| h.envelope.payload.len()).sum();
        out
    }
}

/// Tells the callers of `held` why their call reached nobody.
fn fail(state: &mut State, held: Vec<Held>, code: ErrorCode) {
    for h in held {
        state.reply_error(h.caller, h.envelope.id, code);
    }
}

/// Asks the service manager to start whoever is woken by a call to `service`.
fn ask(state: &mut State, rules: &Rules<'_>, service: &str, caller: &str) -> bool {
    let Some(init) = state.services.get(INIT).copied() else {
        return false;
    };
    let wake = Wake {
        service: service.to_owned(),
        caller: caller.to_owned(),
    };
    let Ok(payload) = encode(&wake) else {
        return false;
    };
    let id = state.next_request;
    state.next_request = state.next_request.wrapping_add(1).max(1);
    let mut question = Envelope::new(Kind::Request, id)
        .with_target(INIT)
        .with_payload(Wake::VERSION, payload);
    question.method = WAKE_METHOD.to_owned();
    question.origin = BROKER_IDENTITY.to_owned();
    let Ok(frame) = question.to_frame(u32::MAX) else {
        return false;
    };
    if state.try_queue(init, Arc::new(frame)) != Queued::Yes {
        return false;
    }
    let expires = Instant::now() + rules.config.pending_ttl;
    state.remember(
        id,
        Pending {
            caller: BROKER,
            caller_id: 0,
            service: init,
            expires,
            returns_fds: false,
        },
    );
    state.wake.questions.insert(id, service.to_owned());
    true
}

/// A permitted call of `conn` to a service nobody offers: kept while the service is woken,
/// or refused as unknown.
pub(super) fn hold(
    state: &mut State,
    rules: &Rules<'_>,
    conn: ConnId,
    origin: String,
    envelope: Envelope,
    fds: Fds,
) -> Result<(), ErrorCode> {
    let now = Instant::now();
    let expired = state.wake.take(None, now);
    fail(state, expired, ErrorCode::UnknownService);
    // questions the service manager never answered are forgotten with their request
    let open = &state.pending;
    state.wake.questions.retain(|id, _| open.contains_key(id));
    let service = envelope.target.clone();
    let config = rules.config;
    let told = |when: &HashMap<String, Instant>, good_for: Duration| {
        when.get(&service)
            .is_some_and(|since| now.duration_since(*since) < good_for)
    };
    let known_absent = told(&state.wake.nobody, NOBODY_FOR);
    if told(&state.wake.down, ASK_PAUSE) {
        return Err(ErrorCode::ServiceDown);
    }
    let room = state.wake.held.len() < config.max_held.calls
        && state.wake.bytes.saturating_add(envelope.payload.len()) <= config.max_held.bytes
        && state.wake.held.iter().map(|h| h.fds.len()).sum::<usize>() + fds.len() <= MAX_HELD_FDS;
    if config.wake_wait.is_zero() || service == INIT || known_absent || !room {
        return Err(ErrorCode::UnknownService);
    }
    let fresh =
        (state.wake.asked.get(&service)).is_some_and(|at| now.duration_since(*at) < ASK_PAUSE);
    if !fresh {
        if !ask(state, rules, &service, &origin) {
            // no service manager on the bus: nothing can be woken
            return Err(ErrorCode::UnknownService);
        }
        state.wake.asked.insert(service, now);
    }
    state.wake.bytes += envelope.payload.len();
    state.wake.held.push(Held {
        caller: conn,
        origin,
        envelope,
        fds,
        expires: now + config.wake_wait,
    });
    Ok(())
}

/// `origin` published on `topic` (it was allowed to): the service manager learns of it, in
/// case a sleeping service is woken by that topic.
pub(super) fn published(state: &mut State, rules: &Rules<'_>, topic: &str, origin: &str) {
    if rules.config.wake_wait.is_zero() || !state.services.contains_key(INIT) {
        return;
    }
    let now = Instant::now();
    if (state.wake.topics.get(topic)).is_some_and(|at| now.duration_since(*at) < TOPIC_PAUSE) {
        return;
    }
    if state.wake.topics.len() >= MAX_TOPICS {
        (state.wake.topics).retain(|_, at| now.duration_since(*at) < TOPIC_PAUSE);
        if state.wake.topics.len() >= MAX_TOPICS {
            return;
        }
    }
    let open = &state.pending;
    state.wake.questions.retain(|id, _| open.contains_key(id));
    if ask(state, rules, &format!("{WAKE_TOPIC_PREFIX}{topic}"), origin) {
        state.wake.topics.insert(topic.to_owned(), now);
    }
}

/// The service manager answered the broker's question `envelope.id`.
pub(super) fn answered(state: &mut State, envelope: Envelope) {
    let Some(service) = state.wake.questions.remove(&envelope.id) else {
        return;
    };
    // a question about a topic: nobody waits for the answer
    if service.starts_with(WAKE_TOPIC_PREFIX) {
        return;
    }
    let outcome = match envelope.kind {
        Kind::Response => decode::<WakeReply>(&envelope.payload)
            .map(|r| r.outcome)
            .ok(),
        _ => None,
    };
    if outcome == Some(WakeOutcome::Coming) {
        return;
    }
    let now = Instant::now();
    let waiting = state.wake.take(Some(&service), now);
    let code = match outcome {
        Some(WakeOutcome::Unable) => {
            // the next caller asks again: it may be over by then
            state.wake.asked.remove(&service);
            state.wake.down.insert(service, now);
            ErrorCode::ServiceDown
        }
        Some(WakeOutcome::Nobody) => {
            state.wake.nobody.insert(service, now);
            ErrorCode::UnknownService
        }
        _ => ErrorCode::UnknownService,
    };
    fail(state, waiting, code);
}

/// `service` was registered: the calls that waited for it go to it.
pub(super) fn arrived(state: &mut State, rules: &Rules<'_>, service: &str) {
    state.wake.asked.remove(service);
    state.wake.nobody.remove(service);
    state.wake.down.remove(service);
    let Some(owner) = state.services.get(service).copied() else {
        return;
    };
    let now = Instant::now();
    for h in state.wake.take(Some(service), now) {
        let (caller, id) = (h.caller, h.envelope.id);
        let sent = if h.expires <= now {
            Err(ErrorCode::UnknownService)
        } else {
            forward(state, rules, caller, owner, h.origin, h.envelope, h.fds)
        };
        if let Err(code) = sent {
            state.reply_error(caller, id, code);
        }
    }
}
