//! The real `ultar-agentd` on a bus with stand-ins for the services it uses: where it
//! thinks on a device without a model, with a lender in the mesh and with its own model,
//! and that nothing dangerous happens without the person's confirmation.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::agent::{
    Activity, AgentState, Answer, Area, Ask, AskMode, Brain, Cancel, Card, CardState, Reach, Step,
    StepOutcome, ACT_KEY, INCOGNITO_KEY,
};
use ultar_bus::messages::audio::{AudioOutcome, AudioReply, SetMute};
use ultar_bus::messages::launcher::{InstanceState, Start, StartReply};
use ultar_bus::messages::llm::{Complete, Completion, LlmState, ModelClass};
use ultar_bus::messages::mesh_model::{Lender, ModelList, Models, Think, Thought};
use ultar_bus::messages::mesh_remote::{Act, Acted};
use ultar_bus::messages::power::{ActionOutcome, ActionReply, PowerOff};
use ultar_bus::messages::settings::{Changed, Get, GetReply, SettingValue};
use ultar_bus::messages::sysdialog::{AuthResult, Authenticate};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.agentd"
register = ["agent"]
publish = ["agent.state", "agent.reach", "agent.activity", "agent.progress", "agent.card"]
subscribe = ["llm.state", "mesh.state", "llmcloud.state", "settings.changed"]
call = ["launcher.list", "launcher.start", "audio.set_volume", "audio.set_mute", "net.set_wifi",
        "mesh.models", "mesh.think", "mesh.handoff_send", "mesh.send_file", "mesh.act",
        "llm.complete", "llmcloud.complete",
        "sysdialog.authenticate", "power.restart", "power.off", "settings.get", "settings.set"]

[[rule]]
identity = "system.stand_in"
register = ["launcher", "audio", "mesh", "llm", "llmcloud", "sysdialog", "power", "settings"]
publish = ["llm.state", "llmcloud.state", "settings.changed"]

[[rule]]
identity = "system.shell"
call = ["agent.ask", "agent.ask_voice", "agent.cancel"]
subscribe = ["agent.state", "agent.reach", "agent.card", "agent.activity"]
"#;

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(30));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

/// What the stand-ins saw and how they answer.
#[derive(Default)]
struct Seen {
    muted: Mutex<Vec<bool>>,
    started: Mutex<Vec<String>>,
    powered_off: AtomicBool,
    /// What the model says next (the same script for a local and a lent model).
    script: Mutex<Vec<&'static str>>,
    asked_mesh: AtomicBool,
    /// What the helper of another device was asked to do.
    asked_there: Mutex<Vec<String>>,
    asked_local: AtomicBool,
    confirm: AtomicBool,
    /// The system dialog stays open (the person has not answered yet).
    hold: AtomicBool,
}

struct Bench {
    world: World,
    _daemon: Daemon,
    shell: Client,
    seen: Arc<Seen>,
    stand_in: Client,
}

fn next(seen: &Seen) -> String {
    let mut script = seen.script.lock().unwrap();
    if script.is_empty() {
        String::new()
    } else {
        script.remove(0).to_owned()
    }
}

/// The settings: the person switched acting on.
fn serve_settings(world: &World) {
    world.serve("system.stand_in", "settings", move |request| {
        let acts = request.decode::<Get>().is_ok_and(|get| get.key == ACT_KEY);
        let value = acts.then_some(SettingValue::Flag(true));
        let _ = request.reply(&GetReply { value });
    });
}

fn serve_actions(world: &World, seen: &Arc<Seen>) {
    let s = seen.clone();
    world.serve("system.stand_in", "audio", move |request| {
        if let Ok(mute) = request.decode::<SetMute>() {
            s.muted.lock().unwrap().push(mute.on);
        }
        let outcome = AudioOutcome::Done;
        let _ = request.reply(&AudioReply { outcome });
    });
    let s = seen.clone();
    world.serve("system.stand_in", "launcher", move |request| {
        if let Ok(start) = request.decode::<Start>() {
            s.started.lock().unwrap().push(start.app);
            let state = InstanceState::Running;
            let _ = request.reply(&StartReply {
                state,
                pid: 1,
                already: false,
                opened: false,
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
    let s = seen.clone();
    world.serve("system.stand_in", "sysdialog", move |request| {
        if let Ok(asked) = request.decode::<Authenticate>() {
            while s.hold.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
            let result = if s.confirm.load(Ordering::SeqCst) {
                AuthResult::Authorized
            } else {
                AuthResult::Cancelled
            };
            let _ = request.reply(&ultar_svckit::testkit::dialog_answer(&asked, result));
        }
    });
}

/// `lender`: the class of the model a paired device lends (`None`: nobody lends).
fn serve_models(world: &World, seen: &Arc<Seen>, lender: Option<ModelClass>) {
    let s = seen.clone();
    world.serve("system.stand_in", "mesh", move |request| {
        if request.method() == Models::METHOD {
            let lenders = lender
                .map(|class| Lender {
                    device: "desk".into(),
                    name: "Desk".into(),
                    class,
                })
                .into_iter()
                .collect();
            let _ = request.reply(&ModelList { lenders });
        } else if let Ok(act) = request.decode::<Act>() {
            // The other device's helper: it does what it was asked, when it is "desk".
            let step = Step::new("mute", StepOutcome::Done, Area::Sound);
            s.asked_there.lock().unwrap().push(act.text);
            let _ = request.reply(&Acted {
                ok: act.device == "desk",
                steps: vec![step],
                by: act.device,
            });
        } else if request.decode::<Think>().is_ok() {
            s.asked_mesh.store(true, Ordering::SeqCst);
            let text = next(&s);
            let _ = request.reply(&Thought {
                ok: !text.is_empty(),
                text,
                by: "desk".into(),
            });
        }
    });
    let s = seen.clone();
    world.serve("system.stand_in", "llm", move |request| {
        if request.decode::<Complete>().is_ok() {
            s.asked_local.store(true, Ordering::SeqCst);
            let text = next(&s);
            let _ = request.reply(&Completion {
                ok: !text.is_empty(),
                text,
            });
        }
    });
}

fn bench(tag: &str, lender: Option<ModelClass>, local: Option<ModelClass>) -> Bench {
    let world = World::new(
        tag,
        POLICY,
        &["system.agentd", "system.stand_in", "system.shell"],
    );
    let seen = Arc::new(Seen::default());
    serve_settings(&world);
    serve_actions(&world, &seen);
    serve_models(&world, &seen, lender);
    let stand_in = world.client("system.stand_in");
    if let Some(class) = local {
        let state = LlmState {
            ready: true,
            model: "own".into(),
            class,
        };
        stand_in.publish(&state).unwrap();
    }
    let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-agentd"), "system.agentd", &[]);
    let shell = world.client("system.shell");
    let reach = shell.subscribe::<Reach>().unwrap();
    let acts = || matches!(reach.try_recv(), Ok(Some(r)) if r.acts);
    assert!(
        wait_until(WAIT, acts),
        "the helper never learned it may act"
    );
    Bench {
        world,
        _daemon: daemon,
        shell,
        seen,
        stand_in,
    }
}

fn brain(b: &Bench, wanted: &Brain) -> AgentState {
    let states = b.shell.subscribe::<AgentState>().unwrap();
    let (tx, rx) = mpsc::channel();
    assert!(
        wait_until(WAIT, || {
            while let Ok(Some(state)) = states.try_recv() {
                if &state.brain == wanted {
                    let _ = tx.send(state);
                    return true;
                }
            }
            false
        }),
        "the helper never thought with {wanted:?}"
    );
    rx.recv().unwrap()
}

fn ask(b: &Bench, text: &str) -> Answer {
    call(&b.shell, &Ask::new(text)).unwrap()
}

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
    // an unlocked screen: spoken like typed
    let done = spoken("mute", false);
    assert_eq!(done.steps[0].outcome, StepOutcome::Done);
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
    let answer = ask(&b, "mute the computer and the television");
    let outcomes: Vec<StepOutcome> = answer.steps.iter().map(|s| s.outcome).collect();
    assert_eq!(outcomes, [StepOutcome::Done, StepOutcome::Failed]);
    assert_eq!(b.seen.asked_there.lock().unwrap().len(), 2);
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
        "agent.action.restart",
        "agent.action.power_off",
        "agent.action.suspend",
        "agent.action.setting_set",
        "agent.action.close_app",
        "agent.action.sign_out",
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
                let _ = request.reply(&Completion { ok: true, text });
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
    // an own model appears: the cloud is not asked any more
    let own = LlmState {
        ready: true,
        model: "own".into(),
        class: ModelClass::Small,
    };
    b.stand_in.publish(&own).unwrap();
    brain(&b, &Brain::Local);
    *b.seen.script.lock().unwrap() = vec!["{\"say\":\"here\"}"];
    assert_eq!(ask(&b, "hello there").brain, Brain::Local);
    assert_eq!(asked.load(Ordering::SeqCst), 2);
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
}
