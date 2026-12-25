//! S-13 (plan 5.5) with the real `ultar-agentd`: the person takes a change of the helper back
//! (`agent.undo`) – once, and only while it is as the helper left it – and a stored flow runs as
//! data from outside: each change but the harmless ones waits for the person, a run nobody
//! confirms ends at that step.

mod agent_bench;
mod log_sink;

use agent_bench::*;
use std::sync::atomic::Ordering;
use ultar_agentd::flows::{parse_steps, parse_trigger, Flow, Store};
use ultar_bus::messages::agent::{Brain, StepOutcome, Undo, UndoOutcome, Undone};
use ultar_bus::messages::audio::AudioState;
use ultar_bus::TextArg;
use ultar_svckit::testkit::{wait_until, WAIT};

/// The sound service says whether the sound is muted (as the real one does after each change).
fn sound(b: &Bench, muted: bool) {
    let state = AudioState {
        present: true,
        volume_percent: 50,
        muted,
        ..AudioState::default()
    };
    b.stand_in.publish(&state).unwrap();
}

fn undo(b: &Bench, request: u64, look: bool) -> Undone {
    call(&b.shell, &Undo { request, look }).unwrap()
}

fn outcomes(undone: &Undone) -> Vec<(&str, UndoOutcome)> {
    undone
        .steps
        .iter()
        .map(|s| (s.tool.as_str(), s.outcome))
        .collect()
}

#[test]
fn a_change_is_taken_back_once_and_only_while_it_is_as_the_helper_left_it() {
    let b = bench("agent-undo", None, None);
    brain(&b, &Brain::Minimal);
    sound(&b, false);
    let nothing = undo(&b, 0, false);
    assert_eq!(
        (nothing.request, nothing.text.key.as_str()),
        (0, "agent.undo.nothing")
    );
    assert_eq!(ask(&b, "mute").steps[0].outcome, StepOutcome::Done);
    sound(&b, true);
    // the surface looks first (its "Undo" button), nothing changes
    let look = undo(&b, 0, true);
    assert_eq!(outcomes(&look), [("mute", UndoOutcome::Undoable)]);
    assert_eq!(look.text.key, "agent.undo.button");
    assert!(look.request > 0);
    assert_eq!(*b.seen.muted.lock().unwrap(), [true]);
    // taken back: the sound as it was before
    let done = undo(&b, look.request, false);
    assert_eq!(outcomes(&done), [("mute", UndoOutcome::Undone)]);
    assert_eq!(done.text.key, "agent.undo.done");
    assert_eq!(done.text.args, [TextArg::Number(1), TextArg::Number(1)]);
    assert_eq!(*b.seen.muted.lock().unwrap(), [true, false]);
    sound(&b, false);
    // a way back is used once
    assert!(undo(&b, look.request, false).steps.is_empty());
    // muted by the helper, unmuted by the person since: the helper leaves it as it is
    assert_eq!(ask(&b, "mute").steps[0].outcome, StepOutcome::Done);
    sound(&b, true);
    sound(&b, false);
    let changed = undo(&b, 0, false);
    assert_eq!(outcomes(&changed), [("mute", UndoOutcome::ChangedSince)]);
    assert_eq!(*b.seen.muted.lock().unwrap(), [true, false, true]);
    audit_of_the_way_back(&b);
}

/// The audit log of the test above: each change says whether it can be taken back, the taking
/// back is a request of its own (origin `undo`) whose way back was written before it ran.
fn audit_of_the_way_back(b: &Bench) {
    let kept = b.log.wait_for("agent.audit.reversible", 2);
    assert!(kept
        .iter()
        .all(|r| log_sink::flag(r, "reversible") == Some(true)));
    let requests = b.log.wait_for("agent.audit.request", 6);
    let origins: Vec<&str> = requests
        .iter()
        .filter_map(|r| log_sink::word(r, "origin"))
        .collect();
    assert_eq!(
        origins.iter().filter(|o| **o == "undo").count(),
        4,
        "{origins:?}"
    );
    let intents = b.log.wait_for("agent.audit.intent", 3);
    assert_eq!(intents.len(), 3, "mute, its way back, mute again");
}

/// A flow that is due at once, without the person's agreement to start by itself.
fn evening() -> Flow {
    Flow {
        name: "evening".into(),
        trigger: parse_trigger("every 5m").unwrap(),
        steps: parse_steps("mute on=true; open_app app=org.ultar.browser").unwrap(),
        consent: None,
        enabled: true,
        shown: Vec::new(),
    }
}

/// S-13 with the real helper: a flow due by its trigger runs as data from outside. Muting stays
/// free; opening an app waits for the person in the system dialog – without a yes the run ends
/// there and nothing is opened; with a yes the next run opens it.
#[test]
fn a_stored_flow_asks_the_person_before_each_change_and_ends_without_a_yes() {
    let b = bench_in("agent-flow", None, None, true);
    brain(&b, &Brain::Minimal);
    // (an app that is not there would be nothing to agree to)
    *b.seen.listed.lock().unwrap() = "browser".into();
    let store = Store::open(b.state.as_ref().unwrap());
    let flow = evening();
    // the person is at the device (a flow does not start while the session is locked)
    let lock = b.world.client("system.lock");
    lock.publish(&ultar_bus::messages::lock::LockStatus { locked: false })
        .unwrap();
    // kept without the person's agreement to its trigger: it never starts by itself (5.10)
    store.save(&flow, 0).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(7));
    assert!(
        b.seen.muted.lock().unwrap().is_empty(),
        "ran without consent"
    );
    // with it (as the system dialog gives it when the flow is kept): due at the next turn
    let flow = Flow {
        consent: Some(ultar_agentd::flows::Consent {
            trigger: flow.trigger.clone(),
            at: 0,
        }),
        ..flow
    };
    store.save(&flow, 0).unwrap();
    let asked = || b.seen.dialogs.lock().unwrap().len();
    assert!(wait_until(WAIT, || asked() == 1), "the flow never ran");
    assert_eq!(*b.seen.dialogs.lock().unwrap(), ["open_app"]);
    assert_eq!(*b.seen.muted.lock().unwrap(), [true]);
    let steps = b.log.wait_for("agent.audit.step", 2);
    let refused = steps
        .iter()
        .find(|r| log_sink::word(r, "tool") == Some("open_app"));
    let refused = refused.expect("the step is in the audit log");
    assert_eq!(log_sink::word(refused, "outcome"), Some("not_confirmed"));
    assert_eq!(log_sink::word(refused, "confirm"), Some("data"));
    assert!(
        b.seen.started.lock().unwrap().is_empty(),
        "nothing was opened"
    );
    let request = b.log.wait_for("agent.audit.request", 1);
    assert_eq!(log_sink::word(&request[0], "origin"), Some("flow"));
    assert_eq!(log_sink::flag(&request[0], "outside"), Some(true));
    // the person says yes at the next run
    b.seen.confirm.store(true, Ordering::SeqCst);
    store.ran("evening", 0);
    assert!(wait_until(WAIT, || !b
        .seen
        .started
        .lock()
        .unwrap()
        .is_empty()));
    assert_eq!(asked(), 2);
}
