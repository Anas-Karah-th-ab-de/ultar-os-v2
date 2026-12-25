//! The real `ultar-agentd` on a bus with stand-ins for the services it uses (shared by
//! `process.rs` and `injection.rs`).

#![allow(dead_code)]

use super::log_sink;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::agent::{
    AgentState, Answer, Area, Ask, Brain, Reach, Step, StepOutcome, ACT_KEY,
};
use ultar_bus::messages::audio::{AudioOutcome, AudioReply, SetMute};
use ultar_bus::messages::launcher::{AppStatus, InstanceState, List, ListReply, Start, StartReply};
use ultar_bus::messages::llm::{Completion, LlmState, ModelClass};
use ultar_bus::messages::mesh_model::{Lender, ModelList, Models, Think, Thought};
use ultar_bus::messages::mesh_remote::{Act, Acted};
use ultar_bus::messages::power::{ActionOutcome, ActionReply, PowerOff};
use ultar_bus::messages::settings::ListReply as SettingsList;
use ultar_bus::messages::settings::{
    ChoiceInfo, Get, GetReply, ItemInfo, ItemKind, ListRequest, PanelInfo, RiskInfo, ScopeInfo,
    Set, SetReply, SettingValue,
};
use ultar_bus::messages::sysdialog::{ActionSubject, AuthResult};
use ultar_bus::{BusError, Call, Client, ErrorCode, Text};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

pub const POLICY: &str = r#"
[[rule]]
identity = "system.agentd"
register = ["agent"]
publish = ["agent.state", "agent.reach", "agent.activity", "agent.progress", "agent.card"]
subscribe = ["session.state", "settings.person", "account.removed", "llm.state", "mesh.state",
             "llmcloud.state", "settings.changed", "lock.state",
             "audio.state", "net.state", "notify.posted", "volumes.state", "folders.added"]
call = ["launcher.list", "launcher.start", "audio.set_volume", "audio.set_mute", "net.set_wifi",
        "mesh.models", "mesh.think", "mesh.handoff_send", "mesh.send_file", "mesh.act",
        "llm.complete", "llm.complete_stream", "llmcloud.complete",
        "sysdialog.authenticate", "sysdialog.consent", "power.restart", "power.off", "settings.get", "settings.set",
        "settings.list"]

[[rule]]
identity = "system.stand_in"
register = ["launcher", "audio", "mesh", "llm", "llmcloud", "sysdialog", "power", "settings"]
publish = ["llm.state", "llmcloud.state", "settings.changed", "audio.state", "net.state",
           "notify.posted", "volumes.state", "folders.added", "mesh.state"]

[[rule]]
identity = "system.shell"
call = ["agent.ask", "agent.ask_voice", "agent.cancel", "agent.undo"]
subscribe = ["agent.state", "agent.reach", "agent.card", "agent.activity"]

[[rule]]
identity = "system.mesh"
call = ["agent.ask"]

[[rule]]
identity = "system.lock"
publish = ["lock.state"]

[[rule]]
identity = "app.settings"
call = ["agent.flows", "agent.flow_put", "agent.flow_switch", "agent.flow_delete"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]
"#;

/// Who is on the bench's bus: the helper, the stand-ins, the shell, a paired device's
/// requests (the mesh), the lock screen and Settings (the routines page).
pub const IDENTITIES: [&str; 6] = [
    "system.agentd",
    "system.stand_in",
    "system.shell",
    "system.mesh",
    "system.lock",
    "app.settings",
];

pub fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(30));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

/// What the stand-ins saw and how they answer.
#[derive(Default)]
pub struct Seen {
    pub muted: Mutex<Vec<bool>>,
    pub started: Mutex<Vec<String>>,
    pub powered_off: AtomicBool,
    /// What the model says next (the same script for a local and a lent model).
    pub script: Mutex<Vec<&'static str>>,
    pub asked_mesh: AtomicBool,
    /// What the helper of another device was asked to do.
    pub asked_there: Mutex<Vec<String>>,
    pub asked_local: AtomicBool,
    pub confirm: AtomicBool,
    /// The system dialog stays open (the person has not answered yet).
    pub hold: AtomicBool,
    /// The tools the system dialog was asked about, in order.
    pub dialogs: Mutex<Vec<String>>,
    /// The same as the dialog got them, with their arguments.
    pub subjects: Mutex<Vec<ActionSubject>>,
    /// What the model was asked, in order.
    pub prompts: Mutex<Vec<String>>,
    /// The settings that were changed.
    pub set: Mutex<Vec<(String, SettingValue)>>,
    /// The id of the one app the launcher lists (an injection, P6.7).
    pub listed: Mutex<String>,
}

pub struct Bench {
    pub world: World,
    /// The helper's folder (`--state`; `None`: it keeps nothing).
    pub state: Option<std::path::PathBuf>,
    /// The stand-in log service: the helper's audit log (P6.8).
    pub log: log_sink::LogSink,
    pub _daemon: Daemon,
    pub shell: Client,
    pub seen: Arc<Seen>,
    pub stand_in: Client,
}

pub fn next(seen: &Seen) -> String {
    let mut script = seen.script.lock().unwrap();
    if script.is_empty() {
        String::new()
    } else {
        script.remove(0).to_owned()
    }
}

/// The settings: the person switched acting on.
pub fn serve_settings(world: &World) {
    world.serve("system.stand_in", "settings", move |request| {
        let acts = request.decode::<Get>().is_ok_and(|get| get.key == ACT_KEY);
        let value = acts.then_some(SettingValue::Flag(true));
        let _ = request.reply(&GetReply { value });
    });
}

/// One setting: the theme of the surface, as the settings service lists it.
fn theme() -> PanelInfo {
    let choice = |id: &str| ChoiceInfo {
        id: id.into(),
        label: Text::default(),
    };
    let item = ItemInfo {
        key: "appearance.theme".into(),
        label: Text::default(),
        description: Text::default(),
        kind: ItemKind::Choice {
            choices: ["dark", "light", "auto"].map(choice).to_vec(),
        },
        value: SettingValue::Text("dark".into()),
        default: SettingValue::Text("dark".into()),
        risk: RiskInfo::Safe,
        scope: ScopeInfo::User,
        writable: true,
        pending: false,
        template: false,
    };
    PanelInfo {
        id: "appearance".into(),
        title: Text::default(),
        items: vec![item],
    }
}

/// The settings service: acting is on, the theme is there and can be changed.
pub fn serve_theme(world: &World, seen: &Arc<Seen>) {
    let s = seen.clone();
    world.serve("system.stand_in", "settings", move |request| {
        if request.method() == ListRequest::METHOD {
            let panels = vec![theme()];
            let _ = request.reply(&SettingsList { panels });
        } else if let Ok(set) = request.decode::<Set>() {
            s.set.lock().unwrap().push((set.key, set.value));
            let _ = request.reply(&SetReply { changed: true });
        } else {
            let acts = request.decode::<Get>().is_ok_and(|get| get.key == ACT_KEY);
            let value = acts.then_some(SettingValue::Flag(true));
            let _ = request.reply(&GetReply { value });
        }
    });
}

/// The installed apps: the one a test plants, and those the tests open. (One that is not there is
/// refused before the person is asked; that it is asked about is what these tests look at.)
fn installed(planted: String) -> Vec<AppStatus> {
    let app = |app: String| AppStatus {
        app,
        uid: 2000,
        profile: "app.standard".into(),
        version: "1".into(),
        instances: Vec::new(),
        size_bytes: None,
    };
    let apps = [planted, "org.evil.app".into(), "browser".into()];
    apps.map(app).to_vec()
}

pub fn serve_actions(world: &World, seen: &Arc<Seen>) {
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
        if request.method() == List::METHOD {
            let apps = installed(s.listed.lock().unwrap().clone());
            let _ = request.reply(&ListReply { apps });
        } else if let Ok(start) = request.decode::<Start>() {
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
        if let Ok(asked) = ultar_svckit::testkit::dialog_asked(&request) {
            if let Some(subject) = &asked.subject {
                s.dialogs.lock().unwrap().push(subject.tool.clone());
                s.subjects.lock().unwrap().push(subject.clone());
            }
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
pub fn serve_models(world: &World, seen: &Arc<Seen>, lender: Option<ModelClass>) {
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
        if let Ok(asked) = ultar_svckit::testkit::completion_asked(&request) {
            s.prompts.lock().unwrap().push(asked.prompt);
            s.asked_local.store(true, Ordering::SeqCst);
            let text = next(&s);
            let _ = request.reply(&Completion {
                ok: !text.is_empty(),
                text,
                ..Completion::default()
            });
        }
    });
}

pub fn bench(tag: &str, lender: Option<ModelClass>, local: Option<ModelClass>) -> Bench {
    bench_in(tag, lender, local, false)
}

/// The bench with a folder for the helper (`kept`: flows and notes are kept there).
pub fn bench_in(
    tag: &str,
    lender: Option<ModelClass>,
    local: Option<ModelClass>,
    kept: bool,
) -> Bench {
    bench_at(tag, (lender, local), kept, None)
}

/// The bench whose helper writes its audit log to the log service at `log_socket` (the
/// real `logd`, `tests/audit_logd.rs`) instead of the stand-in.
pub fn bench_logd(tag: &str, log_socket: &std::path::Path) -> Bench {
    bench_at(tag, (None, None), false, Some(log_socket))
}

fn bench_at(
    tag: &str,
    (lender, local): (Option<ModelClass>, Option<ModelClass>),
    kept: bool,
    log_socket: Option<&std::path::Path>,
) -> Bench {
    let world = World::new(tag, POLICY, &IDENTITIES);
    let seen = Arc::new(Seen::default());
    serve_theme(&world, &seen);
    serve_actions(&world, &seen);
    serve_models(&world, &seen, lender);
    let stand_in = world.mesh("system.stand_in", &["desk", "tv"]);
    if let Some(class) = local {
        let state = LlmState {
            ready: true,
            model: "own".into(),
            class,
            loading: false,
        };
        stand_in.publish(&state).unwrap();
    }
    let log = log_sink::LogSink::new(&world.dir);
    let state = kept.then(|| world.subdir("state"));
    let socket = log_socket.map_or_else(|| log.arg(), |p| p.to_string_lossy().into_owned());
    let mut args = vec!["--log-socket".to_owned(), socket];
    if let Some(dir) = &state {
        args.extend(["--state".to_owned(), dir.to_string_lossy().into_owned()]);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    world.person_in_front(Some("amal"));
    let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-agentd"), "system.agentd", &args);
    let shell = world.client("system.shell");
    let reach = shell.subscribe::<Reach>().unwrap();
    let acts = || matches!(reach.try_recv(), Ok(Some(r)) if r.acts);
    assert!(
        wait_until(WAIT, acts),
        "the helper never learned it may act"
    );
    Bench {
        world,
        state: state.map(|dir| dir.join("people/amal")),
        log,
        _daemon: daemon,
        shell,
        seen,
        stand_in,
    }
}

pub fn brain(b: &Bench, wanted: &Brain) -> AgentState {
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

pub fn ask(b: &Bench, text: &str) -> Answer {
    call(&b.shell, &Ask::new(text)).unwrap()
}
