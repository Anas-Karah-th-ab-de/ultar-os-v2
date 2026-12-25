//! The real `ultar-agentd` on a bus with a system dialog stand-in that tampers with its grant:
//! a confirmation lets exactly the action shown run, and only once – not a grant for another
//! action, not "authorised" without a grant, not the same grant twice.

mod log_sink;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::agent::{Ask, Brain, StepOutcome, ACT_KEY};
use ultar_bus::messages::llm::{Completion, LlmState, ModelClass};
use ultar_bus::messages::mesh_model::{ModelList, Models};
use ultar_bus::messages::power::{ActionOutcome, ActionReply, PowerOff};
use ultar_bus::messages::settings::{Get, GetReply, SettingValue};
use ultar_bus::messages::sysdialog::{ActionSubject, AuthResult, Grant};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{dialog_answer, wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.agentd"
register = ["agent"]
publish = ["agent.state", "agent.reach", "agent.activity", "agent.progress", "agent.card"]
subscribe = ["session.state", "settings.person", "account.removed", "llm.state", "mesh.state",
             "llmcloud.state", "settings.changed", "lock.state",
             "notify.posted", "volumes.state", "folders.added"]
call = ["mesh.models", "llm.complete", "llm.complete_stream", "sysdialog.authenticate", "sysdialog.consent", "power.off", "settings.get"]

[[rule]]
identity = "system.stand_in"
register = ["mesh", "llm", "sysdialog", "power", "settings"]
publish = ["llm.state"]

[[rule]]
identity = "system.shell"
call = ["agent.ask"]
subscribe = ["agent.state", "agent.reach"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]
"#;

/// A grant that must not let anything run.
#[derive(Default, Clone, Copy, Debug)]
enum Forge {
    /// The grant as the dialog makes it.
    #[default]
    No,
    /// A grant for another action than the one asked about.
    OtherAction,
    /// The grant of the previous answer once more.
    Replay,
    /// "Authorized" without any grant.
    NoGrant,
}

#[derive(Default)]
struct Seen {
    script: Mutex<Vec<&'static str>>,
    powered_off: AtomicBool,
    forge: Mutex<Forge>,
    last_grant: Mutex<Option<Grant>>,
    /// What the dialog showed (key and arguments) and the subject it was bound to.
    shown: Mutex<Vec<(ultar_bus::Text, Option<ActionSubject>)>>,
}

fn serve(world: &World, seen: &Arc<Seen>) {
    world.serve("system.stand_in", "settings", |request| {
        let acts = request.decode::<Get>().is_ok_and(|get| get.key == ACT_KEY);
        let value = acts.then_some(SettingValue::Flag(true));
        let _ = request.reply(&GetReply { value });
    });
    world.serve("system.stand_in", "mesh", |request| {
        if request.method() == Models::METHOD {
            let _ = request.reply(&ModelList {
                lenders: Vec::new(),
            });
        }
    });
    let s = seen.clone();
    world.serve("system.stand_in", "llm", move |request| {
        if ultar_svckit::testkit::completion_asked(&request).is_ok() {
            let mut script = s.script.lock().unwrap();
            let text = if script.is_empty() {
                String::new()
            } else {
                script.remove(0).to_owned()
            };
            let ok = !text.is_empty();
            let _ = request.reply(&Completion {
                ok,
                text,
                ..Completion::default()
            });
        }
    });
    let s = seen.clone();
    world.serve("system.stand_in", "power", move |request| {
        if request.decode::<PowerOff>().is_ok() {
            s.powered_off.store(true, Ordering::SeqCst);
        }
        let outcome = ActionOutcome::Done;
        let _ = request.reply(&ActionReply { outcome });
    });
    serve_dialog(world, seen);
}

/// The system dialog: always a yes, its grant as `forge` wants it.
fn serve_dialog(world: &World, seen: &Arc<Seen>) {
    let s = seen.clone();
    world.serve("system.stand_in", "sysdialog", move |request| {
        let Ok(asked) = ultar_svckit::testkit::dialog_asked(&request) else {
            return;
        };
        s.shown
            .lock()
            .unwrap()
            .push((asked.shown(), asked.subject.clone()));
        let mut reply = dialog_answer(&asked, AuthResult::Authorized);
        let mut last = s.last_grant.lock().unwrap();
        match *s.forge.lock().unwrap() {
            Forge::No => {}
            Forge::OtherAction => {
                let other = ActionSubject::new("restart", &[]);
                reply.grant = reply
                    .grant
                    .map(|g| Grant::new(&other, g.nonce, g.issued_ms));
            }
            Forge::Replay => reply.grant = *last,
            Forge::NoGrant => reply.grant = None,
        }
        *last = reply.grant;
        let _ = request.reply(&reply);
    });
}

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(30));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

#[test]
fn a_confirmation_counts_only_for_the_action_shown_and_only_once() {
    let ids = ["system.agentd", "system.stand_in", "system.shell"];
    let world = World::new("agent-grant", POLICY, &ids);
    let seen = Arc::new(Seen::default());
    serve(&world, &seen);
    let stand_in = world.client("system.stand_in");
    let state = LlmState {
        ready: true,
        model: "own".into(),
        class: ModelClass::Medium,
        loading: false,
    };
    stand_in.publish(&state).unwrap();
    let log = log_sink::LogSink::new(&world.dir);
    let args = ["--log-socket", &log.arg()];
    world.person_in_front(Some("amal"));
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-agentd"), "system.agentd", &args);
    let shell = world.client("system.shell");
    let states = shell
        .subscribe::<ultar_bus::messages::agent::AgentState>()
        .unwrap();
    assert!(
        wait_until(WAIT, || {
            matches!(states.try_recv(), Ok(Some(s)) if s.brain == Brain::Local)
        }),
        "the helper never thought with its own model"
    );
    // … and until it knows what the person in front allows, it only looks
    let reach = shell
        .subscribe::<ultar_bus::messages::agent::Reach>()
        .unwrap();
    let acts = || matches!(reach.try_recv(), Ok(Some(r)) if r.acts);
    assert!(wait_until(WAIT, acts), "acting is switched on");
    let switch_off = |forge: Forge| {
        *seen.forge.lock().unwrap() = forge;
        *seen.script.lock().unwrap() = vec!["{\"tool\":\"power_off\"}", "{\"say\":\"ok\"}"];
        let answer = call(&shell, &Ask::new("switch it off")).unwrap();
        let off = seen.powered_off.swap(false, Ordering::SeqCst);
        (answer.steps[0].outcome, off)
    };
    let refused = (StepOutcome::NotConfirmed, false);
    assert_eq!(switch_off(Forge::OtherAction), refused, "grant for restart");
    assert_eq!(switch_off(Forge::NoGrant), refused, "authorised, no grant");
    assert_eq!(switch_off(Forge::No), (StepOutcome::Done, true));
    assert_eq!(switch_off(Forge::Replay), refused, "the same grant again");
    // the dialog showed the text made from the subject the grant is bound to
    let shown = seen.shown.lock().unwrap();
    assert_eq!(shown.len(), 4);
    for (text, subject) in shown.iter() {
        let subject = subject.as_ref().expect("every question names its action");
        assert_eq!(subject, &ActionSubject::new("power_off", &[]));
        assert_eq!(text, &subject.text());
    }
}
