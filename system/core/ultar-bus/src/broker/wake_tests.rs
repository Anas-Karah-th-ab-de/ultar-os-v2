//! "A call wakes the service": the routing step with a stand-in service manager.

use super::route::{handle, Rules};
use super::state::testing::{add_conn, Probe};
use super::state::State;
use super::BrokerConfig;
use crate::error::ErrorCode;
use crate::message::{decode, encode};
use crate::messages::init::{Wake, WakeOutcome, WakeReply, BROKER_IDENTITY, WAKE_METHOD};
use crate::policy::{Policy, Rule};
use crate::wire::{Envelope, Kind, FLAG_RETAIN};
use std::time::Duration;

const APP: u64 = 1;
const INIT: u64 = 2;
const OCR: u64 = 3;

struct Bench {
    state: State,
    policy: Policy,
    config: BrokerConfig,
    app: Probe,
    init: Probe,
}

impl Bench {
    fn new(policy: Policy) -> Self {
        let mut state = State::new();
        let app = add_conn(&mut state, APP, "system.captured", 16);
        let init = add_conn(&mut state, INIT, "system.init", 16);
        let mut bench = Self {
            state,
            policy,
            config: BrokerConfig::default(),
            app,
            init,
        };
        bench
            .feed(INIT, Envelope::new(Kind::Register, 1).with_target("init"))
            .unwrap();
        assert_eq!(bench.init.next().unwrap().kind, Kind::Response);
        bench
    }

    fn feed(&mut self, conn: u64, envelope: Envelope) -> Result<(), ErrorCode> {
        let rules = Rules {
            policy: &self.policy,
            config: &self.config,
        };
        handle(&mut self.state, &rules, conn, envelope)
    }

    fn call(&mut self, id: u64, service: &str) {
        let mut request = Envelope::new(Kind::Request, id)
            .with_target(service)
            .with_payload(1, vec![7; 10]);
        request.method = "read".into();
        self.feed(APP, request).unwrap();
    }

    /// The broker's question to the service manager.
    fn question(&self) -> Envelope {
        let asked = self.init.next().expect("the service manager is asked");
        assert_eq!(
            (asked.kind, asked.method.as_str()),
            (Kind::Request, WAKE_METHOD)
        );
        assert_eq!(asked.origin, BROKER_IDENTITY);
        asked
    }

    fn answer(&mut self, question: &Envelope, outcome: WakeOutcome) {
        let reply = Envelope::new(Kind::Response, question.id)
            .with_payload(1, encode(&WakeReply { outcome }).unwrap());
        self.feed(INIT, reply).unwrap();
    }

    fn arrive(&mut self) -> Probe {
        let ocr = add_conn(&mut self.state, OCR, "system.ocrd", 16);
        self.feed(OCR, Envelope::new(Kind::Register, 1).with_target("ocr"))
            .unwrap();
        assert_eq!(ocr.next().unwrap().kind, Kind::Response);
        ocr
    }
}

fn error_of(reply: Option<Envelope>) -> Option<(u64, ErrorCode)> {
    let reply = reply?;
    (reply.kind == Kind::Error).then(|| (reply.id, reply.error_code()))
}

#[test]
fn a_call_waits_while_its_service_is_started_and_reaches_it_in_order() {
    let mut bench = Bench::new(Policy::allow_all());
    bench.call(11, "ocr");
    let asked = bench.question();
    let wake: Wake = decode(&asked.payload).unwrap();
    assert_eq!(
        (wake.service.as_str(), wake.caller.as_str()),
        ("ocr", "system.captured")
    );
    bench.answer(&asked, WakeOutcome::Coming);
    // a second call in the same moment waits too, and the service manager is not asked again
    bench.call(12, "ocr");
    assert!(bench.init.next().is_none());
    assert!(bench.app.next().is_none(), "nobody is answered yet");
    assert_eq!(bench.state.wake.waiting(), 2);

    let ocr = bench.arrive();
    let first = ocr.next().unwrap();
    let second = ocr.next().unwrap();
    assert_eq!(
        (first.kind, first.origin.as_str()),
        (Kind::Request, "system.captured")
    );
    assert_eq!((first.payload.len(), first.method.as_str()), (10, "read"));
    assert_eq!(bench.state.wake.waiting(), 0);
    // answers find their callers by the caller's own ids, in order
    for (request, id) in [(first, 11), (second, 12)] {
        bench
            .feed(OCR, Envelope::new(Kind::Response, request.id))
            .unwrap();
        let reply = bench.app.next().unwrap();
        assert_eq!((reply.kind, reply.id), (Kind::Response, id));
    }
}

#[test]
fn a_service_nobody_is_woken_by_is_unknown_at_once_and_remembered() {
    let mut bench = Bench::new(Policy::allow_all());
    bench.call(1, "nothing");
    let asked = bench.question();
    bench.answer(&asked, WakeOutcome::Nobody);
    assert_eq!(
        error_of(bench.app.next()),
        Some((1, ErrorCode::UnknownService))
    );
    // the next caller is told without asking again
    let mut again = Envelope::new(Kind::Request, 2).with_target("nothing");
    again.method = "read".into();
    assert_eq!(bench.feed(APP, again), Ok(()));
    assert_eq!(
        error_of(bench.app.next()),
        Some((2, ErrorCode::UnknownService))
    );
    assert!(bench.init.next().is_none());
    // ... until somebody offers the name after all
    let late = add_conn(&mut bench.state, 9, "system.late", 4);
    bench
        .feed(9, Envelope::new(Kind::Register, 1).with_target("nothing"))
        .unwrap();
    bench.call(3, "nothing");
    assert_eq!(late.next().unwrap().kind, Kind::Response);
    assert_eq!(late.next().unwrap().kind, Kind::Request);
}

#[test]
fn a_service_that_cannot_be_started_fails_its_callers_without_being_forgotten() {
    let mut bench = Bench::new(Policy::allow_all());
    bench.call(1, "ocr");
    let asked = bench.question();
    bench.answer(&asked, WakeOutcome::Unable);
    // not "unknown": the caller can tell a service that rests from one this device has not
    assert_eq!(
        error_of(bench.app.next()),
        Some((1, ErrorCode::ServiceDown))
    );
    // somebody who calls right afterwards does not wait for an answer nobody gives
    bench.call(2, "ocr");
    assert_eq!(
        error_of(bench.app.next()),
        Some((2, ErrorCode::ServiceDown))
    );
    assert!(bench.init.next().is_none());
    assert_eq!(bench.state.wake.waiting(), 0);
    // … until it is there after all
    let ocr = bench.arrive();
    bench.call(3, "ocr");
    assert_eq!(ocr.next().unwrap().kind, Kind::Request);
}

#[test]
fn only_a_permitted_call_wakes_and_only_the_service_manager_answers() {
    let rule = |who: &str| Rule::new(who).unwrap();
    let policy = Policy::deny_all()
        .with_rule(rule("system.init").register("init").unwrap())
        .with_rule(rule("system.ocrd").register("ocr").unwrap())
        .with_rule(rule("system.captured").call("ocr.*").unwrap());
    let mut bench = Bench::new(policy);
    // not permitted: refused before anything is kept or asked
    let mut other = Envelope::new(Kind::Request, 1).with_target("llm");
    other.method = "read".into();
    bench.feed(APP, other).unwrap();
    assert_eq!(
        error_of(bench.app.next()),
        Some((1, ErrorCode::PermissionDenied))
    );
    assert!(bench.init.next().is_none());
    // permitted although nobody may call `init.wake`: the broker asks by itself
    bench.call(2, "ocr");
    let asked = bench.question();
    // somebody else pretending to be the answer changes nothing
    let fake = Envelope::new(Kind::Response, asked.id).with_payload(
        1,
        encode(&WakeReply {
            outcome: WakeOutcome::Nobody,
        })
        .unwrap(),
    );
    bench.feed(APP, fake).unwrap();
    assert!(bench.app.next().is_none());
    assert_eq!(bench.state.wake.waiting(), 1);
}

#[test]
fn waiting_is_bounded_in_number_time_and_by_the_caller_staying() {
    let mut bench = Bench::new(Policy::allow_all());
    bench.config.max_held.calls = 2;
    bench.config.wake_wait = Duration::from_millis(30);
    bench.call(1, "ocr");
    bench.call(2, "ocr");
    bench.call(3, "ocr");
    assert_eq!(
        error_of(bench.app.next()),
        Some((3, ErrorCode::UnknownService))
    );
    // the time is over: the next call clears the old ones out
    std::thread::sleep(Duration::from_millis(40));
    bench.call(4, "ocr");
    assert_eq!(
        error_of(bench.app.next()),
        Some((1, ErrorCode::UnknownService))
    );
    assert_eq!(
        error_of(bench.app.next()),
        Some((2, ErrorCode::UnknownService))
    );
    assert_eq!(bench.state.wake.waiting(), 1);
    // the caller left: its call is dropped, the service gets nothing
    bench.state.remove_conn(APP);
    assert_eq!(bench.state.wake.waiting(), 0);
    let ocr = bench.arrive();
    assert!(ocr.next().is_none());
}

#[test]
fn without_a_service_manager_or_with_waiting_switched_off_nothing_changes() {
    let mut bench = Bench::new(Policy::allow_all());
    bench.config.wake_wait = Duration::ZERO;
    bench.call(1, "ocr");
    assert_eq!(
        error_of(bench.app.next()),
        Some((1, ErrorCode::UnknownService))
    );
    bench.config.wake_wait = Duration::from_secs(5);
    bench.state.remove_conn(INIT);
    bench.call(2, "ocr");
    assert_eq!(
        error_of(bench.app.next()),
        Some((2, ErrorCode::UnknownService))
    );
    assert_eq!(bench.state.wake.waiting(), 0);
}

#[test]
fn a_publication_asks_the_service_manager_about_its_topic_once_in_a_while() {
    let mut bench = Bench::new(Policy::allow_all());
    let publish = |bench: &mut Bench| {
        let event = Envelope::new(Kind::Event, 0)
            .with_target("mesh.peer")
            .with_payload(1, vec![1; 4]);
        bench.feed(APP, event).unwrap();
    };
    publish(&mut bench);
    let asked = bench.question();
    let wake: Wake = decode(&asked.payload).unwrap();
    assert_eq!(
        (wake.service.as_str(), wake.caller.as_str()),
        ("topic:mesh.peer", "system.captured")
    );
    bench.answer(&asked, WakeOutcome::Nobody);
    // the answer changes nothing for anybody; the next publications of the topic ask nothing
    publish(&mut bench);
    publish(&mut bench);
    assert!(bench.init.next().is_none());
    assert!(bench.app.next().is_none());
    // "nobody" for the topic is not "nobody" for a service of that name
    bench.call(21, "mesh.peer");
    let asked = bench.question();
    let wake: Wake = decode(&asked.payload).unwrap();
    assert_eq!(wake.service, "mesh.peer");
}

/// A service that has left does not hear its topics any more: the publication right after it
/// asks at once, not only when the pause of the topic is over.
#[test]
fn a_publication_after_a_service_left_asks_again() {
    let mut bench = Bench::new(Policy::allow_all());
    let publish = |bench: &mut Bench| {
        let event = Envelope::new(Kind::Event, 0).with_target("mesh.peer");
        bench.feed(APP, event).unwrap();
    };
    publish(&mut bench);
    let asked = bench.question();
    bench.answer(&asked, WakeOutcome::Coming);
    let _ocr = bench.arrive();
    publish(&mut bench);
    assert!(
        bench.init.next().is_none(),
        "it runs and hears the topic itself"
    );
    // it gives its name back …
    bench
        .feed(OCR, Envelope::new(Kind::Unregister, 2).with_target("ocr"))
        .unwrap();
    publish(&mut bench);
    bench.question();
    publish(&mut bench);
    assert!(bench.init.next().is_none(), "once, not for every one");
    // … or just goes away
    bench
        .feed(OCR, Envelope::new(Kind::Register, 3).with_target("ocr"))
        .unwrap();
    bench.state.remove_conn(OCR);
    publish(&mut bench);
    bench.question();
    // a connection that offers nothing changes nothing
    let _other = add_conn(&mut bench.state, 9, "system.other", 4);
    bench.state.remove_conn(9);
    publish(&mut bench);
    assert!(bench.init.next().is_none());
}

/// A service that was woken publishes its state again: the same as before is no news.
#[test]
fn a_retained_topic_that_says_the_same_wakes_nobody() {
    let mut bench = Bench::new(Policy::allow_all());
    let publish = |bench: &mut Bench, value: u8| {
        let mut event = Envelope::new(Kind::Event, 0)
            .with_target("mesh.state")
            .with_payload(1, vec![value; 4]);
        event.flags = FLAG_RETAIN;
        bench.feed(APP, event).unwrap();
        // (whoever left since would be asked for: only the value decides here)
        bench.state.wake.service_left();
    };
    publish(&mut bench, 1);
    bench.question();
    publish(&mut bench, 1);
    assert!(bench.init.next().is_none());
    publish(&mut bench, 2);
    bench.question();
}

#[test]
fn a_publication_that_was_refused_asks_nothing() {
    let init = Rule::new("system.init").unwrap().register("init").unwrap();
    let mut bench = Bench::new(Policy::deny_all().with_rule(init));
    let event = Envelope::new(Kind::Event, 0).with_target("mesh.peer");
    bench.feed(APP, event).unwrap();
    assert!(bench.init.next().is_none());
}
