//! The routing step of the broker driven by fuzzer bytes (feature `fuzzing`, OFFEN-PLAN 7.30 (b)).
//!
//! Only `tools/fuzz` turns the feature on; no program of the system is built with it. It runs the
//! broker's own code without sockets or threads: [`super::route::handle`] on a [`State`] with four
//! connections and a policy like the system's (a system service, a service manager, two apps),
//! fed with frames the way `conn::read_loop` reads them from a client.
//!
//! A script is `[control u8][length u16 LE][frame body]…`; the low two bits of `control` choose the
//! sending connection, bit 7 first drops and re-admits it (a client that went away and came back).
//!
//! Besides "no panic", every step checks what leaves the broker, the properties the bus relies on:
//!
//! * every queued frame is a readable envelope;
//! * a forwarded request carries the caller's identity as `origin`, never one a client wrote,
//!   and that identity may make the call by the policy (the broker's own questions go only to the
//!   service manager);
//! * an event carries no `origin`, and its receiver may subscribe to the topic;
//! * nothing reaches a connection that is not admitted.

// A broken property is a panic here: that is how the fuzzer reports a finding.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use super::route::{handle, Rules};
use super::state::testing::{add_conn, Probe};
use super::state::State;
use super::BrokerConfig;
use crate::identity::Identity;
use crate::messages::init::{BROKER_IDENTITY, SERVICE as INIT};
use crate::policy::{Policy, Rule};
use crate::topic::Pattern;
use crate::wire::{read_frame, Envelope, Kind};

/// The identities of the four connections (index = low two bits of the control byte).
pub const IDENTITIES: [&str; 4] = ["system.settings", "system.init", "app.notes", "app.evil"];

/// Largest frame body taken from a script (the broker's default is 1 MiB; smaller keeps runs fast).
const MAX_FRAME: u32 = 64 << 10;
/// Most frames of one script.
const MAX_STEPS: usize = 64;
/// Control bit: drop the connection and admit it again before its frame.
pub const RECONNECT: u8 = 0x80;

/// The policy of the bench: narrow grants as the system's policy files make them.
pub fn policy() -> Policy {
    let rule = |identity: &str| Rule::new(identity).expect("valid identity pattern");
    let settings = rule("system.settings")
        .register("settings")
        .and_then(|r| r.register("settings.*"))
        .and_then(|r| r.publish("settings.*"))
        .and_then(|r| r.subscribe("*"))
        .and_then(|r| r.call(INIT_CALL))
        .expect("valid patterns");
    let init = rule("system.init")
        .register(INIT)
        .and_then(|r| r.publish("init.*"))
        .and_then(|r| r.subscribe("settings.*"))
        .expect("valid patterns");
    let apps = rule("app.*")
        .call("settings.get")
        .and_then(|r| r.call("settings.open"))
        .and_then(|r| r.pass_fd("settings.open"))
        .and_then(|r| r.subscribe("settings.public.*"))
        .and_then(|r| r.publish("app.notes.changed"))
        .expect("valid patterns");
    Policy::deny_all()
        .with_rule(settings)
        .with_rule(init)
        .with_rule(apps)
}

const INIT_CALL: &str = "init.*";

/// What a script reached: requests forwarded to services, events delivered, answers delivered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reached {
    /// Requests a service received.
    pub requests: usize,
    /// Events a subscriber received.
    pub events: usize,
    /// Responses and errors a client received.
    pub answers: usize,
}

/// Runs one script; panics when a property above is broken.
pub fn route(data: &[u8]) -> Reached {
    let mut reached = Reached::default();
    let policy = policy();
    let config = BrokerConfig {
        max_frame: MAX_FRAME,
        ..BrokerConfig::default()
    };
    let mut state = State::new();
    let mut probes: Vec<Option<Probe>> = (0..IDENTITIES.len())
        .map(|n| Some(admit(&mut state, n)))
        .collect();
    let mut rest = data;
    for _ in 0..MAX_STEPS {
        let Some((&control, after)) = rest.split_first() else {
            break;
        };
        let Some((framed, after)) = next_frame(after) else {
            break;
        };
        rest = after;

        let conn = usize::from(control & 3);
        if control & RECONNECT != 0 {
            state.remove_conn(conn as u64);
            probes[conn] = Some(admit(&mut state, conn));
        }
        let envelope = match read_frame(&mut framed.as_slice(), MAX_FRAME)
            .and_then(|body| Envelope::from_body(&body))
        {
            Ok(envelope) => envelope,
            Err(_) => {
                // the reader ends the connection on a malformed frame
                state.remove_conn(conn as u64);
                probes[conn] = None;
                continue;
            }
        };
        if probes[conn].is_none() {
            continue;
        }
        let rules = Rules {
            policy: &policy,
            config: &config,
        };
        if handle(&mut state, &rules, conn as u64, envelope).is_err() {
            state.remove_conn(conn as u64);
            probes[conn] = None;
        }
        for (n, probe) in probes.iter().enumerate() {
            if let Some(probe) = probe {
                check_outbox(&policy, n, probe, &mut reached);
            }
        }
    }
    reached
}

/// The frame at the start of `bytes` as the reader sees it on the socket (length u32 LE, body),
/// from the script's u16 length; and what follows it.
fn next_frame(bytes: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let len = bytes.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]]))?;
    let body_end = (2 + usize::from(len)).min(bytes.len());
    let mut framed = Vec::with_capacity(4 + body_end - 2);
    framed.extend_from_slice(&u32::from(len).to_le_bytes());
    framed.extend_from_slice(&bytes[2..body_end]);
    Some((framed, &bytes[body_end..]))
}

fn admit(state: &mut State, n: usize) -> Probe {
    add_conn(state, n as u64, IDENTITIES[n], 4096)
}

/// What the connection `n` was sent in the last step.
fn check_outbox(policy: &Policy, n: usize, probe: &Probe, reached: &mut Reached) {
    while let Ok(out) = probe.queue.try_recv() {
        let envelope = crate::wire::read_envelope(&mut out.frame.as_slice(), u32::MAX)
            .expect("the broker queued a frame it cannot read itself");
        match envelope.kind {
            Kind::Request => {
                reached.requests += 1;
                if envelope.origin == BROKER_IDENTITY {
                    assert_eq!(envelope.target, INIT, "broker question to {n}");
                    assert_eq!(
                        IDENTITIES[n], "system.init",
                        "broker question delivered to {n}"
                    );
                    continue;
                }
                assert!(
                    IDENTITIES.contains(&envelope.origin.as_str()),
                    "request with forged origin {:?} delivered to {n}",
                    envelope.origin
                );
                let caller = Identity::new(&envelope.origin).expect("identity of a connection");
                assert!(
                    policy.may_call(&caller, &envelope.target, &envelope.method),
                    "{} may not call {}.{} but the call reached {n}",
                    envelope.origin,
                    envelope.target,
                    envelope.method
                );
            }
            Kind::Event => {
                reached.events += 1;
                assert!(
                    envelope.origin.is_empty(),
                    "event with origin {:?}",
                    envelope.origin
                );
                let receiver = Identity::new(IDENTITIES[n]).expect("identity");
                let topic = Pattern::parse(&envelope.target).expect("events carry valid topics");
                assert!(
                    policy.may_subscribe(&receiver, &topic),
                    "event {} reached {n}, which may not subscribe to it",
                    envelope.target
                );
            }
            Kind::Response | Kind::Error => reached.answers += 1,
            _ => {}
        }
    }
}

/// Frames for the start corpus: `(control, envelope)`.
pub fn script(steps: &[(u8, Envelope)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (control, envelope) in steps {
        let frame = envelope.to_frame(MAX_FRAME).expect("seed fits a frame");
        let body = &frame[4..];
        out.push(*control);
        out.extend_from_slice(&(body.len() as u16).to_le_bytes());
        out.extend_from_slice(body);
    }
    out
}
