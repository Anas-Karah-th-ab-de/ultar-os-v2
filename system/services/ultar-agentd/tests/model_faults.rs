//! OFFEN-PLAN 5.1e with the real `ultar-agentd` and the shipped bus policy: the model of the
//! device is missing, damaged, too large for the memory, slow or crashed – the person reads
//! which, quickly, and the next request works; a stopped request also stops the model.

mod log_sink;
mod office_bench;

use office_bench::{call, latest, serve_dialog, serve_settings, Seen};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{AgentState, Answer, Ask, Brain, Cancel, Reach};
use ultar_bus::messages::launcher::{AppStatus, List, ListReply};
use ultar_bus::messages::llm::{
    AnswersCancelled, CancelAnswers, Completion, LlmState, ModelClass, Trouble,
};
use ultar_bus::messages::net::NetState;
use ultar_bus::{Call, Client, IncomingRequest};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");
const STAND_IN: &str = r#"
[[rule]]
identity = "system.stand_in"
register = ["llm", "settings", "sysdialog"]
publish = ["llm.state"]
"#;

/// What the model does with the next request.
#[derive(Clone)]
enum Next {
    Says(&'static str),
    Fails(Trouble),
    /// It thinks until it is stopped.
    Thinks,
}

struct Bench {
    world: World,
    _daemon: Daemon,
    shell: Client,
    next: Arc<Mutex<Next>>,
    stopped: Arc<AtomicUsize>,
    /// How many requests the model is thinking about.
    thinking: Arc<AtomicUsize>,
}

fn bench(tag: &str) -> Bench {
    let ids = [
        "system.agentd",
        "system.stand_in",
        "system.shell",
        "app.settings",
    ];
    let world = World::new(tag, &format!("{SHIPPED}{STAND_IN}"), &ids);
    let seen = Arc::new(Seen::default());
    serve_settings(&world);
    serve_dialog(&world, &seen);
    let next = Arc::new(Mutex::new(Next::Says("{\"say\":\"ok\"}")));
    let stopped = Arc::new(AtomicUsize::new(0));
    let thinking = Arc::new(AtomicUsize::new(0));
    let (n, s, t) = (next.clone(), stopped.clone(), thinking.clone());
    let mut held: Vec<IncomingRequest> = Vec::new();
    world.serve("system.stand_in", "llm", move |request| {
        if request.method() == CancelAnswers::METHOD {
            s.fetch_add(held.len(), Ordering::SeqCst);
            for waiting in held.drain(..) {
                let _ = waiting.reply(&Completion::of(Err(Trouble::Stopped)));
            }
            let _ = request.reply(&AnswersCancelled { stopped: 1 });
        } else if ultar_svckit::testkit::completion_asked(&request).is_ok() {
            match n.lock().unwrap().clone() {
                Next::Says(text) => {
                    let _ = request.reply(&Completion::of(Ok(text.to_owned())));
                }
                Next::Fails(trouble) => {
                    let _ = request.reply(&Completion::of(Err(trouble)));
                }
                Next::Thinks => {
                    held.push(request);
                    t.fetch_add(1, Ordering::SeqCst);
                }
            }
        }
    });
    let state = LlmState {
        ready: true,
        model: "own".into(),
        class: ModelClass::Small,
    };
    world.client("system.stand_in").publish(&state).unwrap();
    let log = log_sink::LogSink::new(&world.dir);
    let args = ["--log-socket", &log.arg()];
    world.person_in_front(Some("amal"));
    let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-agentd"), "system.agentd", &args);
    latest::<Reach>(&world.client("app.settings"), |r| r.acts);
    let shell = world.client("system.shell");
    latest::<AgentState>(&shell, |s| s.brain == Brain::Local);
    Bench {
        shell,
        world,
        _daemon: daemon,
        next,
        stopped,
        thinking,
    }
}

fn ask(b: &Bench, next: Next) -> Answer {
    *b.next.lock().unwrap() = next;
    call(&b.shell, &Ask::new("tell me a story")).unwrap()
}

#[test]
fn the_person_reads_why_the_model_did_not_answer_and_the_next_request_works() {
    let b = bench("model-faults");
    for (trouble, key) in [
        (Trouble::Missing, "agent.model.missing"),
        (Trouble::Damaged, "agent.model.damaged"),
        (Trouble::Memory, "agent.model.memory"),
        (Trouble::Resting, "agent.model.resting"),
        (Trouble::TooLong, "agent.model.too_long"),
        (Trouble::Slow, "agent.model.slow"),
        (Trouble::Gone, "agent.model.gone"),
        (Trouble::Limit, "agent.model.limit"),
    ] {
        let begun = Instant::now();
        assert_eq!(ask(&b, Next::Fails(trouble)).text.key, key);
        assert!(begun.elapsed() < Duration::from_secs(5), "{key}");
        let after = ask(&b, Next::Says("{\"say\":\"ok\"}"));
        assert_eq!(
            (after.text.key.as_str(), after.brain),
            ("agent.says", Brain::Local)
        );
    }
}

#[test]
fn stop_ends_the_request_and_the_model_behind_it() {
    let b = bench("model-stop");
    *b.next.lock().unwrap() = Next::Thinks;
    let shell = b.world.client("system.shell");
    let waiting = std::thread::spawn(move || call(&shell, &Ask::new("a long story")).unwrap());
    assert!(wait_until(WAIT, || b.thinking.load(Ordering::SeqCst) == 1));
    assert_eq!(call(&b.shell, &Cancel {}).unwrap().stopped, 1);
    assert_eq!(waiting.join().unwrap().text.key, "agent.stopped");
    // the model was told: it no longer computes an answer nobody waits for
    assert!(wait_until(WAIT, || b.stopped.load(Ordering::SeqCst) == 1));
    let after = ask(&b, Next::Says("{\"say\":\"ok\"}"));
    assert_eq!(after.text.key, "agent.says");
}

const OFFER: &str = r#"
[[rule]]
identity = "system.stand_in"
register = ["llm", "settings", "launcher"]
publish = ["llm.state", "net.state"]
"#;

/// Two apps are installed: the document reader and the store.
fn serve_apps(world: &World) {
    world.serve("system.stand_in", "launcher", |request| {
        let app = |id: &str| AppStatus {
            app: id.to_owned(),
            uid: 0,
            profile: String::new(),
            version: String::new(),
            instances: Vec::new(),
            size_bytes: None,
        };
        if request.method() == List::METHOD {
            let apps = vec![app("pdf"), app("store")];
            let _ = request.reply(&ListReply { apps });
        }
    });
}

/// A model that says "ok" and keeps the rules it got.
fn serve_rules(world: &World) -> Arc<Mutex<String>> {
    let rules = Arc::new(Mutex::new(String::new()));
    let kept = rules.clone();
    world.serve("system.stand_in", "llm", move |request| {
        if let Ok(ask) = ultar_svckit::testkit::completion_asked(&request) {
            *kept.lock().unwrap() = ask.system;
            let _ = request.reply(&Completion::of(Ok("{\"say\":\"ok\"}".to_owned())));
        }
    });
    rules
}

/// Only what can work here is offered to the model: the rules it gets hold no tool of a missing
/// app, of a radio the device does not have, or of paired devices when there are none.
#[test]
fn the_model_is_told_only_of_tools_that_can_work_here() {
    let ids = [
        "system.agentd",
        "system.stand_in",
        "system.shell",
        "app.settings",
    ];
    let world = World::new("model-offer", &format!("{SHIPPED}{OFFER}"), &ids);
    serve_settings(&world);
    serve_apps(&world);
    let rules = serve_rules(&world);
    let stand_in = world.client("system.stand_in");
    let state = LlmState {
        ready: true,
        model: "own".into(),
        class: ModelClass::Small,
    };
    stand_in.publish(&state).unwrap();
    // a computer with a cable and no Wi-Fi radio
    stand_in.publish(&NetState::default()).unwrap();
    world.person_in_front(Some("amal"));
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-agentd"), "system.agentd", &[]);
    latest::<Reach>(&world.client("app.settings"), |r| r.acts);
    let shell = world.client("system.shell");
    latest::<AgentState>(&shell, |s| s.brain == Brain::Local);
    assert_eq!(
        call(&shell, &Ask::new("hello")).unwrap().text.key,
        "agent.says"
    );
    let rules = rules.lock().unwrap().clone();
    let has = |tool: &str| rules.contains(&format!("- {tool}("));
    for there in [
        "file_read",
        "file_search",
        "store_show",
        "bluetooth",
        "power_off",
    ] {
        assert!(has(there), "{there}: nobody said it is missing");
    }
    for gone in [
        "wifi",
        "office_read",
        "app_start",
        "sheet_write",
        "ask_device",
        "remember",
    ] {
        assert!(!has(gone), "{gone}");
    }
}
