//! The real `ultar-agentd` on a bus with stand-ins for the services it uses: where it
//! thinks on a device without a model, with a lender in the mesh and with its own model,
//! and that nothing dangerous happens without the person's confirmation.

mod agent_bench;
mod log_sink;

use agent_bench::*;

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::agent::{
    Activity, Answer, Ask, AskMode, Brain, Cancel, Card, CardState, StepOutcome, INCOGNITO_KEY,
};
use ultar_bus::messages::llm::{Completion, LlmState, ModelClass};
use ultar_bus::messages::settings::{Changed, SettingValue};
use ultar_svckit::testkit::{wait_until, WAIT};

#[test]
fn a_device_without_a_model_gets_the_smallest_help() {
    let b = bench("agent-min", None, None);
    brain(&b, &Brain::Minimal);
    let done = ask(&b, "mute");
    assert_eq!(
        (done.brain, done.text.key.as_str()),
        (Brain::Minimal, "agent.done")
    );
    assert_eq!(*b.seen.muted.lock().unwrap(), vec![true]);
    let help = ask(&b, "write me a letter");
    assert_eq!(help.text.key, "agent.minimal.help");
    assert!(help.steps.is_empty());
    assert!(
        call(&b.shell, &Ask::new("  ")).is_err(),
        "nothing was asked"
    );
    let _ = &b.world;
}

#[test]
fn a_spoken_request_acts_but_on_a_locked_screen_nothing_is_changed() {
    use ultar_bus::messages::agent::AskVoice;
    let b = bench("agent-voice", None, None);
    brain(&b, &Brain::Minimal);
    let spoken = |text: &str, locked: bool| -> Answer {
        call(
            &b.shell,
            &AskVoice {
                text: text.to_owned(),
                locked,
            },
        )
        .unwrap()
    };
    // the lock screen has not said yet whether the session is locked: as locked (S-05)
    let unknown = spoken("mute", false);
    assert_eq!(unknown.steps[0].outcome, StepOutcome::NotAllowed);
    assert!(b.seen.muted.lock().unwrap().is_empty());
    // an unlocked screen: spoken like typed
    let lock = b.world.client("system.lock");
    let status = |locked| ultar_bus::messages::lock::LockStatus { locked };
    lock.publish(&status(false)).unwrap();
    let done = || spoken("mute", false).steps[0].outcome == StepOutcome::Done;
    assert!(wait_until(WAIT, done), "the helper never heard the unlock");
    assert_eq!(*b.seen.muted.lock().unwrap(), vec![true]);
    // a locked screen: the helper may not change anything, nothing reaches the sound service
    let shut = spoken("mute", true);
    assert!(
        shut.steps.iter().all(|s| s.outcome != StepOutcome::Done),
        "{:?}",
        shut.steps
    );
    assert_eq!(
        *b.seen.muted.lock().unwrap(),
        vec![true],
        "a locked screen changed the sound"
    );
    // the lock screen says locked: also a voice that took it for unlocked changes nothing
    lock.publish(&status(true)).unwrap();
    let shut = || spoken("mute", false).steps[0].outcome == StepOutcome::NotAllowed;
    assert!(wait_until(WAIT, shut), "the helper never heard the lock");
    let before = b.seen.muted.lock().unwrap().len();
    assert_eq!(
        spoken("mute", false).steps[0].outcome,
        StepOutcome::NotAllowed
    );
    assert_eq!(
        b.seen.muted.lock().unwrap().len(),
        before,
        "nothing reached the sound"
    );
    assert!(call(
        &b.shell,
        &AskVoice {
            text: "  ".into(),
            locked: true
        }
    )
    .is_err());
}

#[test]
fn a_weak_device_thinks_with_the_model_a_paired_device_lends() {
    let b = bench("agent-mesh", Some(ModelClass::Large), None);
    let state = brain(&b, &Brain::Mesh("desk".into()));
    assert_eq!(state.lender, "Desk");
    *b.seen.script.lock().unwrap() = vec![
        "{\"tool\":\"open_app\",\"args\":{\"app\":\"org.ultar.browser\"}}",
        "{\"say\":\"The browser is open.\"}",
    ];
    let answer = ask(&b, "I want to read the news");
    assert_eq!(answer.brain, Brain::Mesh("desk".into()));
    assert_eq!(answer.text.key, "agent.says");
    assert_eq!(answer.steps.len(), 1);
    assert_eq!(
        *b.seen.started.lock().unwrap(),
        // the launcher knows the apps of the system by their one-part id
        vec!["browser".to_owned()]
    );
    assert!(b.seen.asked_mesh.load(Ordering::SeqCst));
    assert!(!b.seen.asked_local.load(Ordering::SeqCst));
}

#[test]
fn the_helper_lets_the_helper_of_another_device_act_there() {
    let b = bench("agent-remote", None, Some(ModelClass::Medium));
    brain(&b, &Brain::Local);
    *b.seen.script.lock().unwrap() = vec![
        "{\"tool\":\"ask_device\",\"args\":{\"device\":\"desk\",\"request\":\"mute the sound\"}}",
        "{\"tool\":\"ask_device\",\"args\":{\"device\":\"tv\",\"request\":\"mute the sound\"}}",
        "{\"say\":\"The computer is muted, the television did not take it.\"}",
    ];
    // what the first device answered is data from outside (P6.7): the second request to a
    // device is confirmed by the person first
    b.seen.confirm.store(true, Ordering::SeqCst);
    let answer = ask(&b, "mute the computer and the television");
    let outcomes: Vec<StepOutcome> = answer.steps.iter().map(|s| s.outcome).collect();
    assert_eq!(outcomes, [StepOutcome::Done, StepOutcome::Failed]);
    assert_eq!(b.seen.asked_there.lock().unwrap().len(), 2);
    assert_eq!(*b.seen.dialogs.lock().unwrap(), ["ask_device"]);
    // Nothing was muted here.
    assert!(b.seen.muted.lock().unwrap().is_empty());
}

#[test]
fn an_own_model_is_used_unless_the_mesh_has_a_better_one() {
    let b = bench(
        "agent-local",
        Some(ModelClass::Small),
        Some(ModelClass::Medium),
    );
    brain(&b, &Brain::Local);
    *b.seen.script.lock().unwrap() = vec!["{\"say\":\"Hello.\"}"];
    assert_eq!(ask(&b, "hello").brain, Brain::Local);
    assert!(b.seen.asked_local.load(Ordering::SeqCst));
    // The own model becomes unusable (battery, heat): the lender takes over.
    let gone = LlmState {
        ready: false,
        model: "own".into(),
        class: ModelClass::Medium,
        loading: false,
    };
    b.stand_in.publish(&gone).unwrap();
    brain(&b, &Brain::Mesh("desk".into()));
}

#[test]
fn nothing_dangerous_happens_without_the_persons_confirmation() {
    let b = bench("agent-danger", None, Some(ModelClass::Medium));
    brain(&b, &Brain::Local);
    let script = || vec!["{\"tool\":\"power_off\"}", "{\"say\":\"ok\"}"];
    *b.seen.script.lock().unwrap() = script();
    let refused = ask(&b, "switch it off");
    assert_eq!(refused.steps[0].outcome, StepOutcome::NotConfirmed);
    assert!(!b.seen.powered_off.load(Ordering::SeqCst));
    b.seen.confirm.store(true, Ordering::SeqCst);
    *b.seen.script.lock().unwrap() = script();
    let done = ask(&b, "switch it off");
    assert_eq!(done.steps[0].outcome, StepOutcome::Done);
    assert!(b.seen.powered_off.load(Ordering::SeqCst));
}

#[test]
fn every_text_the_helper_can_say_exists_in_all_three_languages() {
    let keys = [
        "agent.done",
        "agent.failed",
        "agent.not_confirmed",
        "agent.not_allowed",
        "agent.says",
        "agent.too_many_steps",
        "agent.act_off",
        "agent.stopped",
        "agent.minimal.help",
        "agent.model_silent",
        "agent.action.restart",
        "agent.action.power_off",
        "agent.action.suspend",
        "agent.action.setting_set",
        "agent.action.close_app",
        "agent.action.sign_out",
        "agent.audit_down",
        "agent.action.open_app",
        "agent.action.ask_device",
    ];
    for (lang, catalogue) in ultar_bus::messages::agent::LOCALES {
        for key in keys {
            assert!(catalogue.contains(&format!("\n{key} = ")), "{lang}: {key}");
        }
    }
}

#[test]
fn the_cloud_model_is_used_only_while_no_model_is_on_the_persons_devices() {
    use std::sync::atomic::AtomicUsize;
    use ultar_bus::messages::llm_cloud::{CloudComplete, CloudState};
    let b = bench("agent-cloud", None, None);
    brain(&b, &Brain::Minimal);
    let asked = Arc::new(AtomicUsize::new(0));
    let (count, seen) = (asked.clone(), b.seen.clone());
    b.world
        .serve("system.stand_in", "llmcloud", move |request| {
            if request.decode::<CloudComplete>().is_ok() {
                count.fetch_add(1, Ordering::SeqCst);
                let text = seen.script.lock().unwrap().remove(0).to_owned();
                // an empty line of the script: the provider could not be reached
                let ok = !text.is_empty();
                let _ = request.reply(&Completion {
                    ok,
                    text,
                    ..Completion::default()
                });
            }
        });
    // the person entered a key: the provider's model is the last way
    let cloud = CloudState {
        configured: true,
        provider: "claude".into(),
        ..CloudState::default()
    };
    b.stand_in.publish(&cloud).unwrap();
    brain(&b, &Brain::Cloud);
    *b.seen.script.lock().unwrap() = vec![
        "{\"tool\":\"mute\",\"args\":{\"on\":\"true\"}}",
        "{\"say\":\"quiet\"}",
    ];
    let answer = ask(&b, "please make it quiet");
    assert_eq!(answer.brain, Brain::Cloud);
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    assert_eq!(*b.seen.muted.lock().unwrap(), vec![true]);
    // no network: the cloud service answers without a text – the smallest help answers
    // the same request, and the answer says where it really thought
    *b.seen.script.lock().unwrap() = vec![""];
    let offline = ask(&b, "please make it quiet");
    assert_eq!(offline.brain, Brain::Minimal);
    assert_eq!(asked.load(Ordering::SeqCst), 3);
    // an own model appears: the cloud is not asked any more
    let own = LlmState {
        ready: true,
        model: "own".into(),
        class: ModelClass::Small,
        loading: false,
    };
    b.stand_in.publish(&own).unwrap();
    brain(&b, &Brain::Local);
    *b.seen.script.lock().unwrap() = vec!["{\"say\":\"here\"}"];
    assert_eq!(ask(&b, "hello there").brain, Brain::Local);
    assert_eq!(asked.load(Ordering::SeqCst), 3);
}

/// Collects the cards that arrive within `ms`.
fn cards(sub: &ultar_bus::TypedSubscription<Card>, into: &mut Vec<Card>) {
    while let Ok(Some(card)) = sub.try_recv() {
        into.push(card);
    }
}

#[test]
fn stop_ends_a_waiting_request_at_once_and_nothing_more_is_done() {
    let b = bench("agent-stop", None, Some(ModelClass::Medium));
    brain(&b, &Brain::Local);
    let sub = b.shell.subscribe::<Card>().unwrap();
    // the helper wants to switch off; the system dialog stays open
    b.seen.hold.store(true, Ordering::SeqCst);
    b.seen.confirm.store(true, Ordering::SeqCst);
    *b.seen.script.lock().unwrap() = vec![
        "{\"tool\":\"power_off\"}",
        "{\"tool\":\"mute\",\"args\":{\"on\":true}}",
    ];
    let asker = b.world.client("system.shell");
    let waiting = std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let answer = asker.call(&Ask::new("switch it off"), Duration::from_secs(30));
        (answer, started.elapsed())
    });
    let mut seen = Vec::new();
    assert!(
        wait_until(WAIT, || {
            cards(&sub, &mut seen);
            seen.iter().any(|c| c.state == CardState::NeedsYou)
        }),
        "the card never said that the helper waits: {seen:?}"
    );
    assert_eq!(seen[0].state, CardState::Working);
    assert_eq!(seen[0].request, "switch it off");
    let asked = std::time::Instant::now();
    let stopped = call(&b.shell, &Cancel {}).unwrap();
    let (answer, _) = waiting.join().unwrap();
    assert!(
        asked.elapsed() < Duration::from_millis(200),
        "stop took {:?}",
        asked.elapsed()
    );
    assert_eq!(stopped.stopped, 1);
    let answer = answer.unwrap();
    assert_eq!(answer.text.key, "agent.stopped");
    assert!(wait_until(WAIT, || {
        cards(&sub, &mut seen);
        seen.last().is_some_and(|c| c.state == CardState::Stopped)
    }));
    // the dialog closes after the stop: even confirmed, nothing further happens
    b.seen.hold.store(false, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        b.seen.muted.lock().unwrap().is_empty(),
        "no tool after the stop"
    );
    assert!(
        !b.seen.powered_off.load(Ordering::SeqCst),
        "a late confirmation counts for nothing"
    );
    // nothing to stop: zero
    assert_eq!(call(&b.shell, &Cancel {}).unwrap().stopped, 0);
}

#[test]
fn answer_only_changes_nothing_and_incognito_writes_nothing_down() {
    let b = bench("agent-modes", None, Some(ModelClass::Medium));
    brain(&b, &Brain::Local);
    let script = || {
        vec![
            "{\"tool\":\"mute\",\"args\":{\"on\":true}}",
            "{\"say\":\"ok\"}",
        ]
    };
    // the tab "General": the helper only looks and explains
    *b.seen.script.lock().unwrap() = script();
    let mut general = Ask::new("mute it");
    general.mode = AskMode::General;
    let a = call(&b.shell, &general).unwrap();
    assert_eq!(a.steps[0].outcome, StepOutcome::NotAllowed);
    assert!(b.seen.muted.lock().unwrap().is_empty());
    // the tab "Act" does it
    *b.seen.script.lock().unwrap() = script();
    let mut act = Ask::new("mute it");
    act.mode = AskMode::Act;
    assert_eq!(
        call(&b.shell, &act).unwrap().steps[0].outcome,
        StepOutcome::Done
    );
    incognito_writes_nothing_down(&b);
}

/// What was done is written down - until incognito is on.
fn incognito_writes_nothing_down(b: &Bench) {
    // what was done is written down - until incognito
    let activity = b.shell.subscribe::<Activity>().unwrap();
    let mut entries = 0;
    assert!(wait_until(WAIT, || {
        while let Ok(Some(a)) = activity.try_recv() {
            entries = a.entries.len();
        }
        entries == 2
    }));
    let on = Changed {
        key: INCOGNITO_KEY.to_owned(),
        value: SettingValue::Flag(true),
    };
    b.stand_in.publish(&on).unwrap();
    let sub = b.shell.subscribe::<Card>().unwrap();
    let mut seen = Vec::new();
    // the switch arrives a moment later: ask until a card comes without the request's words
    assert!(wait_until(WAIT, || {
        *b.seen.script.lock().unwrap() = vec!["{\"say\":\"ok\"}"];
        let _ = call(&b.shell, &Ask::new("a secret question"));
        cards(&sub, &mut seen);
        seen.iter()
            .any(|c| c.state == CardState::Done && c.request.is_empty())
    }));
    let before = {
        while let Ok(Some(a)) = activity.try_recv() {
            entries = a.entries.len();
        }
        entries
    };
    *b.seen.script.lock().unwrap() = vec!["{\"say\":\"ok\"}"];
    let _ = call(&b.shell, &Ask::new("another secret")).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    while let Ok(Some(a)) = activity.try_recv() {
        entries = a.entries.len();
        assert!(a.entries.iter().all(|e| e.request != "another secret"));
    }
    assert_eq!(entries, before, "incognito adds nothing to the list");
    incognito_keeps_the_audit_log(b);
}

/// ... but the audit log in the log service gets every step, also while incognito (P6.8).
fn incognito_keeps_the_audit_log(b: &Bench) {
    *b.seen.script.lock().unwrap() = vec![
        "{\"tool\":\"mute\",\"args\":{\"on\":\"true\"}}",
        "{\"say\":\"ok\"}",
    ];
    let quiet = call(&b.shell, &Ask::new("a secret mute")).unwrap();
    assert_eq!(quiet.steps[0].outcome, StepOutcome::Done);
    let requests = b.log.wait_for("agent.audit.request", 1);
    assert!(
        requests
            .iter()
            .any(|r| log_sink::flag(r, "incognito") == Some(true)),
        "{requests:?}"
    );
    let mutes = || {
        b.log
            .wait_for("agent.audit.step", 1)
            .into_iter()
            .filter(|r| log_sink::word(r, "tool") == Some("mute"))
            .count()
    };
    assert!(
        wait_until(WAIT, || mutes() >= 3),
        "every mute is in the audit log"
    );
    let words = format!("{:?}", b.log.records());
    assert!(
        !words.contains("secret"),
        "no words of the person in the log"
    );
}
