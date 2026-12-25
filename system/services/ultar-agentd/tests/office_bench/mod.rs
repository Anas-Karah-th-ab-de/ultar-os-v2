//! The bench of the office tests: a real bus, the real helper, the real office service,
//! stand-ins for the model, the settings, the system dialog, the launcher and the office program.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::agent::{Answer, Ask, Reach, ACT_KEY};
use ultar_bus::messages::launcher::{InstanceState, Role, Start, StartReply};
use ultar_bus::messages::llm::{Completion, LlmState, ModelClass};
use ultar_bus::messages::settings::{Get, GetReply, SettingValue};
use ultar_bus::messages::sysdialog::AuthResult;
use ultar_bus::{BusError, Call, Client, ErrorCode, TextArg, Topic};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

pub const POLICY: &str = r#"
[[rule]]
identity = "system.agentd"
register = ["agent"]
publish = ["agent.state", "agent.reach", "agent.activity", "agent.progress", "agent.card",
           "agent.operating"]
subscribe = ["session.state", "settings.person", "account.removed", "llm.state", "mesh.state",
             "llmcloud.state", "settings.changed", "lock.state",
             "notify.posted", "volumes.state", "folders.added"]
call = ["llm.complete", "llm.complete_stream", "settings.get", "sysdialog.authenticate", "sysdialog.consent", "launcher.start",
        "office.tools", "office.describe", "office.read", "office.change"]

[[rule]]
identity = "app.office-suite"
register = ["office"]

[[rule]]
identity = "system.stand_in"
register = ["llm", "settings", "sysdialog", "launcher"]
publish = ["llm.state", "settings.changed"]

[[rule]]
identity = "system.shell"
call = ["agent.ask", "office.read", "office.change", "office.tools"]
subscribe = ["agent.operating"]

[[rule]]
identity = "app.settings"
subscribe = ["agent.reach"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]
"#;

pub const PLACE: &str = "files://documents/a.docx";
pub const TEXT: &str = "Dear Amal, the price is 10.";

/// The office service and the stand-in program, built next to this crate's own binary.
pub fn programs() -> (PathBuf, PathBuf) {
    static BUILT: std::sync::OnceLock<(PathBuf, PathBuf)> = std::sync::OnceLock::new();
    BUILT.get_or_init(build).clone()
}

pub fn build() -> (PathBuf, PathBuf) {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let built = Command::new(env!("CARGO"))
        .args([
            "build",
            "--quiet",
            "--locked",
            "--bins",
            "-p",
            "ultar-office-suite",
        ])
        .current_dir(repo)
        .status()
        .unwrap();
    assert!(built.success(), "ultar-office-suite must build");
    let dir = Path::new(env!("CARGO_BIN_EXE_ultar-agentd"))
        .parent()
        .unwrap();
    (
        dir.join("ultar-office-agent"),
        dir.join("ultar-office-fake"),
    )
}

#[derive(Default)]
pub struct Seen {
    pub script: Mutex<Vec<String>>,
    /// What the model was told (its prompts).
    pub prompts: Mutex<Vec<String>>,
    pub confirm: AtomicBool,
    pub asked_to_confirm: Mutex<Vec<(String, Vec<TextArg>)>>,
    /// The office suite is installed (the launcher can start its service).
    pub installed: AtomicBool,
    pub starts: AtomicUsize,
    pub office: Mutex<Vec<Daemon>>,
}

pub struct Bench {
    pub world: World,
    pub _daemon: Daemon,
    pub shell: Client,
    pub settings: Client,
    pub stand_in: Client,
    pub seen: Arc<Seen>,
}

/// Starts the real office service as the launcher would in the app's cell.
pub fn start_office(dir: &Path, socket: &Path, idle_s: u64, time_ms: u64) -> Daemon {
    let (agent, fake) = programs();
    let token = dir.join("app.office-suite.token");
    std::fs::write(&token, "app.office-suite").unwrap();
    let mut command = Command::new(agent);
    command
        .arg("--bus")
        .arg(socket)
        .arg("--token-file")
        .arg(&token)
        .env("ULTAR_OFFICE_PROGRAM", fake)
        .env("ULTAR_AREAS", dir.join("areas"))
        .env("ULTAR_OFFICE_DATA", dir.join("office-data"))
        .env("ULTAR_OFFICE_IDLE_S", idle_s.to_string())
        .env("ULTAR_OFFICE_TIME_MS", time_ms.to_string())
        .env("FAKE_OFFICE_LOG", dir.join("runs.log"))
        .stdin(Stdio::null());
    Daemon(command.spawn().unwrap())
}

pub fn serve_model(world: &World, seen: &Arc<Seen>) {
    let s = seen.clone();
    world.serve("system.stand_in", "llm", move |request| {
        if let Ok(ask) = ultar_svckit::testkit::completion_asked(&request) {
            s.prompts.lock().unwrap().push(ask.prompt);
            let mut script = s.script.lock().unwrap();
            let text = if script.is_empty() {
                String::new()
            } else {
                script.remove(0)
            };
            let ok = !text.is_empty();
            let _ = request.reply(&Completion {
                ok,
                text,
                ..Completion::default()
            });
        }
    });
}

pub fn serve_settings(world: &World) {
    world.serve("system.stand_in", "settings", move |request| {
        if request.method() == Get::METHOD {
            // the person switched acting on; nothing else is set
            let acts = request.decode::<Get>().is_ok_and(|get| get.key == ACT_KEY);
            let value = acts.then_some(SettingValue::Flag(true));
            let _ = request.reply(&GetReply { value });
        } else {
            let _ = request.fail(ErrorCode::UnknownMethod);
        }
    });
}

pub fn serve_dialog(world: &World, seen: &Arc<Seen>) {
    let s = seen.clone();
    world.serve("system.stand_in", "sysdialog", move |request| {
        if let Ok(ask) = ultar_svckit::testkit::dialog_asked(&request) {
            let shown = ask.clone();
            let mut asked = s.asked_to_confirm.lock().unwrap();
            asked.push((ask.action.key, ask.action.args));
            let result = if s.confirm.load(Ordering::SeqCst) {
                AuthResult::Authorized
            } else {
                AuthResult::Cancelled
            };
            let _ = request.reply(&ultar_svckit::testkit::dialog_answer(&shown, result));
        }
    });
}

/// The launcher: starts the office suite's service on request, if the app is installed.
pub fn serve_launcher(world: &World, seen: &Arc<Seen>, idle_s: u64, time_ms: u64) {
    let s = seen.clone();
    let (dir, socket) = (world.dir.clone(), world.socket.clone());
    world.serve("system.stand_in", "launcher", move |request| {
        let Ok(start) = request.decode::<Start>() else {
            let _ = request.fail(ErrorCode::UnknownMethod);
            return;
        };
        let office = start.app == "office-suite" && start.role == Role::Service;
        if !office || !s.installed.load(Ordering::SeqCst) {
            // "unknown app" of the launcher's contract
            let _ = request.fail(ErrorCode::Service(1));
            return;
        }
        s.starts.fetch_add(1, Ordering::SeqCst);
        let daemon = start_office(&dir, &socket, idle_s, time_ms);
        let pid = daemon.0.id();
        s.office.lock().unwrap().push(daemon);
        let _ = request.reply(&StartReply {
            state: InstanceState::Running,
            pid,
            already: false,
            opened: false,
        });
    });
}

pub fn bench(tag: &str, installed: bool, idle_s: u64, time_ms: u64) -> Bench {
    programs();
    let ids = [
        "system.agentd",
        "system.stand_in",
        "system.shell",
        "app.settings",
        "app.office-suite",
    ];
    let world = World::new(tag, POLICY, &ids);
    std::fs::create_dir_all(world.dir.join("areas/documents")).unwrap();
    std::fs::create_dir_all(world.dir.join("outside")).unwrap();
    std::fs::write(world.dir.join("areas/documents/a.docx"), TEXT).unwrap();
    std::fs::write(world.dir.join("outside/secret.docx"), "secret").unwrap();
    let seen = Arc::new(Seen::default());
    seen.installed.store(installed, Ordering::SeqCst);
    serve_model(&world, &seen);
    serve_settings(&world);
    serve_dialog(&world, &seen);
    serve_launcher(&world, &seen, idle_s, time_ms);
    let stand_in = world.client("system.stand_in");
    let state = LlmState {
        ready: true,
        model: "own".into(),
        class: ModelClass::Small,
        loading: false,
    };
    stand_in.publish(&state).unwrap();
    let state_dir = world.subdir("agent-state");
    let log = super::log_sink::LogSink::new(&world.dir);
    let args = [
        "--log-socket",
        &log.arg(),
        "--state",
        state_dir.to_str().unwrap(),
    ];
    world.person_in_front(Some("amal"));
    let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-agentd"), "system.agentd", &args);
    let b = Bench {
        shell: world.client("system.shell"),
        settings: world.client("app.settings"),
        world,
        _daemon: daemon,
        stand_in,
        seen,
    };
    latest::<Reach>(&b.settings, |r| r.acts);
    b
}

impl Drop for Bench {
    fn drop(&mut self) {
        // ends the office services the stand-in launcher started
        self.seen.office.lock().unwrap().clear();
    }
}

pub fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(90));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

pub fn latest<T: Topic>(client: &Client, wanted: impl Fn(&T) -> bool) -> T {
    let events = client.subscribe::<T>().unwrap();
    let mut found = None;
    assert!(wait_until(WAIT, || {
        while let Ok(Some(event)) = events.try_recv() {
            if wanted(&event) {
                found = Some(event);
            }
        }
        found.is_some()
    }));
    found.unwrap()
}

/// One use of a documents tool as a model writes it.
pub fn use_tool(helper_tool: &str, tool: &str, place: &str, args: &str) -> String {
    format!(
        "{{\"tool\":\"{helper_tool}\",\"args\":{{\"tool\":\"{tool}\",\"place\":\"{place}\",\"args\":{args}}}}}"
    )
}

/// Asks with the model saying `first` and then answering; waits first until the helper
/// thinks with a model.
pub fn ask(b: &Bench, first: &str) -> Answer {
    ask_all(b, &[first.to_owned(), "{\"say\":\"ok\"}".to_owned()])
}

pub fn document(b: &Bench) -> String {
    std::fs::read_to_string(b.world.dir.join("areas/documents/a.docx")).unwrap()
}

pub fn asked(b: &Bench) -> usize {
    b.seen.asked_to_confirm.lock().unwrap().len()
}

pub const REPLACE: &str = "{\"find\":\"10\",\"replace\":\"12\"}";

/// What the model was told last.
pub fn told(b: &Bench) -> String {
    b.seen.prompts.lock().unwrap().last().cloned().unwrap()
}

/// The arguments of every run of the office program that could reach a document. (Asked for
/// its tools only, it gets no folder: that run is left out.)
pub fn runs(b: &Bench) -> Vec<Vec<String>> {
    let log = std::fs::read_to_string(b.world.dir.join("runs.log")).unwrap_or_default();
    let run = |line: &str| -> Vec<String> { line.split('\t').map(str::to_owned).collect() };
    let runs = log.lines().map(run);
    runs.filter(|run| run.iter().any(|a| a == "--allow-dir"))
        .collect()
}

/// The runs that could change one.
pub fn changing(b: &Bench) -> Vec<Vec<String>> {
    let mut runs = runs(b);
    runs.retain(|run| run.iter().all(|a| a != "--read-only"));
    runs
}

/// Asks with the model saying all of `script`, one line for each turn; waits first until the
/// helper thinks with a model.
pub fn ask_all(b: &Bench, script: &[String]) -> Answer {
    ask_about(b, "my document", script)
}

/// The same with the person's words.
pub fn ask_about(b: &Bench, words: &str, script: &[String]) -> Answer {
    let mut answer = None;
    assert!(wait_until(WAIT, || {
        *b.seen.script.lock().unwrap() = script.to_vec();
        answer = call(&b.shell, &Ask::new(words)).ok();
        answer.as_ref().is_some_and(|a| !a.steps.is_empty())
    }));
    answer.unwrap()
}
