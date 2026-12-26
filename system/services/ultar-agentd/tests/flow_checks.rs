//! OFFEN-PLAN 5.10 with the real `ultar-agentd`: what was seen on the device on 25.12.2026. A
//! flow for a setting there is not ("ui_theme") was agreed to with the password, came to a stand
//! at every run, and nobody was told. Now nobody is asked before every step can work, the question
//! holds the steps as they are, and a flow that stands is told once and shown on its page.

mod agent_bench;
mod log_sink;

use agent_bench::*;
use std::sync::atomic::Ordering;
use ultar_agentd::flows::{parse_steps, Consent, Flow, Store, Trigger};
use ultar_bus::messages::agent::{Activity, Brain, Card, CardState, StepOutcome};
use ultar_bus::messages::agent_flows::{FlowInfo, FlowPut, FlowPutOutcome, FlowTrigger, Flows};
use ultar_bus::messages::llm::ModelClass;
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::sysdialog::ActionSubject;
use ultar_bus::{Client, TextArg, TypedSubscription};
use ultar_svckit::testkit::{wait_until, WAIT};

const MADE_UP: &str = "{\"tool\":\"flow_save\",\"args\":{\"name\":\"Hell\",\"when\":\"every 5m\",\
     \"steps\":\"setting_set key=ui_theme value=light\"}}";
const RIGHT: &str = "{\"tool\":\"flow_save\",\"args\":{\"name\":\"Hell\",\"when\":\"every 5m\",\
     \"steps\":\"setting_set key=appearance.theme value=light\"}}";
const SAID: &str = "{\"say\":\"Der Ablauf ist angelegt.\"}";

/// What the person agrees to: the theme by its key, its value and its panel.
fn light() -> ActionSubject {
    let args = [
        ("key", "appearance.theme"),
        ("value", "light"),
        ("panel", "appearance"),
    ];
    ActionSubject::new("setting_set", &args)
}

/// The session is open: flows may start by themselves.
fn open_session(b: &Bench) {
    let lock = b.world.client("system.lock");
    lock.publish(&LockStatus { locked: false }).unwrap();
}

fn page(settings: &Client) -> Vec<FlowInfo> {
    call(settings, &Flows {}).unwrap().flows
}

#[test]
fn a_flow_whose_step_cannot_work_goes_back_to_the_model_and_nobody_is_asked() {
    let b = bench_in("agent-flow-check", None, Some(ModelClass::Small), true);
    brain(&b, &Brain::Local);
    b.seen.confirm.store(true, Ordering::SeqCst);
    *b.seen.script.lock().unwrap() = vec![MADE_UP, RIGHT, SAID];
    let answer = ask(
        &b,
        "Leg einen Ablauf Hell an: alle 5 Minuten das helle Design",
    );
    let went: Vec<StepOutcome> = answer.steps.iter().map(|s| s.outcome).collect();
    assert_eq!(went, [StepOutcome::Failed, StepOutcome::Done]);
    // the model was told which one is near and what it takes
    let prompts = b.seen.prompts.lock().unwrap().join("\n");
    assert!(prompts.contains("no such setting"), "{prompts}");
    assert!(prompts.contains("appearance.theme [dark|light|auto]"));
    // one question, for the flow that can work, with its trigger and its step as they are
    let asked = b.seen.subjects.lock().unwrap().clone();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let when: FlowTrigger = serde_json::from_str(&asked[0].args[1].1).unwrap();
    assert_eq!(when, FlowTrigger::Every { minutes: 5 });
    let steps: Vec<ActionSubject> = serde_json::from_str(&asked[0].args[2].1).unwrap();
    assert_eq!(steps, [light()]);
    // kept with what was agreed to; its page names the same
    let kept = page(&b.world.client("app.settings"));
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].steps, [light()]);
    assert!(kept[0].agreed && kept[0].stuck.is_none());
}

/// The person's own page looks at the steps the same way and names the one that cannot work.
#[test]
fn the_page_keeps_no_flow_that_cannot_work() {
    let b = bench_in("agent-flow-page", None, None, true);
    brain(&b, &Brain::Minimal);
    open_session(&b);
    let settings = b.world.client("app.settings");
    b.seen.confirm.store(true, Ordering::SeqCst);
    let put = |trigger: FlowTrigger, words: &str| FlowPut {
        name: "Hell".into(),
        trigger,
        words: words.into(),
    };
    for trigger in [FlowTrigger::Manual, FlowTrigger::Every { minutes: 5 }] {
        for words in [
            "setting_set key=ui_theme value=light",
            "setting_set key=appearance.theme value=pink",
            "open_app app=nowhere",
            "settings_list panel=appearance",
        ] {
            let reply = call(&settings, &put(trigger.clone(), words)).unwrap();
            assert!(matches!(reply.outcome, FlowPutOutcome::Refused(_)));
            assert_eq!(reply.not_understood.as_deref(), Some(words));
        }
    }
    assert!(b.seen.dialogs.lock().unwrap().is_empty(), "asked in vain");
    assert!(page(&settings).is_empty());
    // counter-check: the same with the right key is kept, by hand without a question
    let right = put(
        FlowTrigger::Manual,
        "setting_set key=appearance.theme value=light\nmute on=true",
    );
    let reply = call(&settings, &right).unwrap();
    assert_eq!(reply.outcome, FlowPutOutcome::Kept);
    assert!(b.seen.dialogs.lock().unwrap().is_empty());
    assert_eq!(page(&settings)[0].steps[0], light());
}

/// A flow of before 25.12.2026, agreed to, as it lies on a device.
fn kept_before(steps: &str) -> Flow {
    let trigger = Trigger::Every(5);
    Flow {
        name: "Hell".into(),
        consent: Some(Consent {
            trigger: trigger.clone(),
            at: 1,
        }),
        trigger,
        steps: parse_steps(steps).unwrap(),
        enabled: true,
        shown: Vec::new(),
    }
}

fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.unwrap().as_secs()
}

/// Lets the flow start by its time and waits for the end of its run: what its card says.
fn run_of(store: &Store, cards: &TypedSubscription<Card>) -> Card {
    // its last run was long ago
    store.ran("Hell", 1);
    let mut last = None;
    assert!(
        wait_until(WAIT, || {
            while let Ok(Some(card)) = cards.try_recv() {
                last = Some(card);
            }
            matches!(&last, Some(card) if card.state == CardState::Done)
        }),
        "the flow never ended"
    );
    last.unwrap()
}

#[test]
fn a_flow_that_stands_is_told_once_and_shown_until_it_goes_well() {
    let b = bench_in("agent-flow-stuck", None, None, true);
    brain(&b, &Brain::Minimal);
    let store = Store::open(b.state.as_ref().unwrap());
    let settings = b.world.client("app.settings");
    let cards = b.shell.subscribe::<Card>().unwrap();
    let made_up = kept_before("setting_set key=ui_theme value=light");
    store.save(&made_up, now()).unwrap();
    open_session(&b);
    // nobody is asked to agree to what cannot work; the person is told once
    let first = run_of(&store, &cards);
    assert_eq!(first.text.key, "agent.flow.stuck");
    assert_eq!(first.text.args[0], TextArg::Verbatim("Hell".into()));
    assert_eq!(
        first.text.args[3],
        TextArg::Key("agent.flow.why.failed".into())
    );
    assert!(b.seen.dialogs.lock().unwrap().is_empty(), "asked in vain");
    let again = run_of(&store, &cards);
    assert_eq!(again.text.key, "", "told at every run");
    let stuck = page(&settings)[0].stuck.clone();
    let stuck = stuck.expect("the page says nothing");
    assert_eq!(
        (stuck.step, stuck.why.key.as_str()),
        (1, "agent.flow.why.failed")
    );
    // kept anew with the right key: it stands again only because nobody agrees to the change
    let right = kept_before("setting_set key=appearance.theme value=light");
    store.save(&right, now()).unwrap();
    assert!(page(&settings)[0].stuck.is_none());
    let unconfirmed = run_of(&store, &cards);
    let why = TextArg::Key("agent.flow.why.unconfirmed".into());
    assert_eq!(unconfirmed.text.args[3], why);
    assert_eq!(*b.seen.subjects.lock().unwrap(), [light()]);
    // agreed: done without a word, and the page is clean again
    b.seen.confirm.store(true, Ordering::SeqCst);
    let well = run_of(&store, &cards);
    assert_eq!(well.text.key, "");
    let lit = SettingValue::Text("light".into());
    let mut set = b.seen.set.lock().unwrap().clone();
    set.retain(|(key, _)| key == "appearance.theme");
    assert_eq!(set, [("appearance.theme".to_owned(), lit)]);
    assert!(page(&settings)[0].stuck.is_none());
    // the list of what he did: each stand once, and what was done, with its step
    let lists = b.shell.subscribe::<Activity>().unwrap();
    let mut list = Activity::default();
    assert!(wait_until(WAIT, || {
        while let Ok(Some(next)) = lists.try_recv() {
            list = next;
        }
        list.entries.len() == 3
    }));
    let said: Vec<&str> = list.entries.iter().map(|e| e.said.key.as_str()).collect();
    assert_eq!(said, ["agent.flow.stuck", "agent.flow.stuck", "agent.done"]);
    assert_eq!(list.entries[2].steps[0].outcome, StepOutcome::Done);
}
