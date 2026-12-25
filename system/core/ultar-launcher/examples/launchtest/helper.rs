//! The helper and the document apps under the real launcher (`launchtest --helfer`,
//! `tools/kern-test/helfer-e2e.sh`, OFFEN-PLAN 5.11): the shipped `ultar-agentd` as its own
//! user, the packages of `pdf`, `sheet` and `doc` (and in `office_send.rs` Ultar Office and
//! Files, OFFEN-PLAN 5.9, 5.12) with their own manifests, each service in its
//! cell with the app's user id, the shipped bus policy, real documents in the person's places.
//! Stand-ins, on the sockets of the services they stand for: the model (a script), the settings
//! (the person switched acting on) and the system dialog (says what the run wants).
//!
//! Looking asks nobody; a change reaches the file only after a yes; a link out of the places
//! opens nothing; a service starts with the first call and leaves by itself after its rest.

use super::{apps, install, Packages, Run, WAIT};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{Answer, Ask, StepOutcome, ACT_KEY};
use ultar_bus::messages::launcher::{Exit, InstanceState, InstanceStatus, Role};
use ultar_bus::messages::llm::{Complete, CompleteStream, Completion, LlmState, ModelClass};
use ultar_bus::messages::settings::{Get, GetReply, SettingValue};
use ultar_bus::messages::sysdialog::AuthResult;
use ultar_bus::{Call, Client, ClientOptions, ErrorCode, IncomingRequest};

const APPS: [&str; 5] = ["pdf", "sheet", "doc", "office-suite", "files"];
const PDF: &str = "files://documents/three%20pages.pdf";
const BOOK: &str = "files://documents/stock.csv";
const LETTER: &str = "files://documents/letter.docx";
const PAGES: &[u8] = include_bytes!("../../../../../apps/ultar-pdf/tests/fixtures/plain3.pdf");
const DOCX: &[u8] = include_bytes!("../../../../services/ultar-agentd/tests/fixtures/letter.docx");
const STOCK: &str = "article,count\nscrews,10\n";
/// The services leave after 120 s without a call (`ultar_bus::doc_service`).
const REST: Duration = Duration::from_secs(150);
/// The person's files group (launcher.toml `areas_group`).
const FILES_GROUP: u32 = 836;

/// What the stand-ins share.
#[derive(Default)]
pub(super) struct Seen {
    script: Mutex<Vec<String>>,
    prompts: Mutex<Vec<String>>,
    pub(super) confirm: AtomicBool,
    /// The catalogue keys the system dialog was asked with.
    asked: Mutex<Vec<String>>,
}

pub(super) fn client(run: &Run, socket: &str) -> Result<Client, String> {
    let options = ClientOptions {
        connect_retry_for: WAIT,
        ..ClientOptions::named("launchtest")
    };
    let path = run.at(&format!("run/bus/{socket}.sock"));
    Client::connect(&path, options).map_err(|e| format!("bus {socket} {e}"))
}

/// Offers `service` as the identity of `socket` until the run ends.
pub(super) fn stand_in(
    run: &Run,
    socket: &str,
    service: &str,
    answer: impl Fn(IncomingRequest) + Send + 'static,
) -> Result<(), String> {
    let client = client(run, socket)?;
    let endpoint = client
        .register(service)
        .map_err(|e| format!("register {service} {e}"))?;
    if service == "llm" {
        let state = LlmState {
            ready: true,
            model: "script".into(),
            class: ModelClass::Small,
            loading: false,
        };
        client
            .publish(&state)
            .map_err(|e| format!("llm.state {e}"))?;
    }
    std::thread::spawn(move || {
        let _keep = client;
        loop {
            if let Ok(request) = endpoint.recv_timeout(Duration::from_millis(100)) {
                answer(request);
            }
        }
    });
    Ok(())
}

fn stand_ins(run: &Run, seen: &Arc<Seen>) -> Result<(), String> {
    stand_in(run, "settingsd", "settings", |request| {
        if request.method() == Get::METHOD {
            let acts = request.decode::<Get>().is_ok_and(|get| get.key == ACT_KEY);
            let value = acts.then_some(SettingValue::Flag(true));
            let _ = request.reply(&GetReply { value });
        } else {
            let _ = request.fail(ErrorCode::UnknownMethod);
        }
    })?;
    let s = seen.clone();
    stand_in(run, "sysdialog", "sysdialog", move |request| {
        let Ok(ask) = ultar_svckit::testkit::dialog_asked(&request) else {
            let _ = request.fail(ErrorCode::UnknownMethod);
            return;
        };
        held(&s.asked).push(ask.action.key.clone());
        let result = if s.confirm.load(Ordering::SeqCst) {
            AuthResult::Authorized
        } else {
            AuthResult::Cancelled
        };
        let _ = request.reply(&ultar_svckit::testkit::dialog_answer(&ask, result));
    })?;
    let s = seen.clone();
    stand_in(run, "llmbus", "llm", move |request| {
        let prompt = match request.method() {
            Complete::METHOD => request.decode::<Complete>().map(|c| c.prompt),
            CompleteStream::METHOD => request.decode::<CompleteStream>().map(|c| c.prompt),
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
                return;
            }
        };
        held(&s.prompts).push(prompt.unwrap_or_default());
        let mut script = held(&s.script);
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
    })
}

pub(super) struct Bench<'a> {
    pub(super) admin: &'a Client,
    shell: Client,
    pub(super) seen: Arc<Seen>,
    pub(super) documents: PathBuf,
}

impl Bench<'_> {
    /// The model uses `tool` once and then answers.
    fn ask(&self, tool: &str, args: &[(&str, &str)]) -> Result<StepOutcome, String> {
        let args: std::collections::BTreeMap<&str, &str> = args.iter().copied().collect();
        // (no JSON crate here: the words of this run need no escaping but the quotes)
        let quoted = |t: &str| format!("\"{}\"", t.replace('"', "\\\""));
        let pairs: Vec<String> = args
            .iter()
            .map(|(k, v)| format!("{}:{}", quoted(k), quoted(v)))
            .collect();
        let step = format!(
            "{{\"tool\":{},\"args\":{{{}}}}}",
            quoted(tool),
            pairs.join(",")
        );
        let deadline = Instant::now() + WAIT;
        loop {
            *held(&self.seen.script) = vec![step.clone(), "{\"say\":\"ok\"}".into()];
            let answer: Result<Answer, _> = self.shell.call(&Ask::new("my document"), WAIT);
            match answer {
                Ok(a) if a.steps.len() == 1 && a.steps[0].outcome != StepOutcome::NotAllowed => {
                    return Ok(a.steps[0].outcome)
                }
                other if Instant::now() > deadline => return Err(format!("{tool}: {other:?}")),
                // the helper is still starting (no model known yet, not on the bus yet, the person's
                // settings not read: until then it changes nothing)
                _ => std::thread::sleep(Duration::from_millis(300)),
            }
        }
    }

    pub(super) fn wants(
        &self,
        tool: &str,
        args: &[(&str, &str)],
        outcome: StepOutcome,
        told: &str,
    ) -> Result<(), String> {
        let got = self.ask(tool, args)?;
        let prompt = held(&self.seen.prompts).last().cloned();
        let prompt = prompt.unwrap_or_default();
        if got != outcome || !prompt.contains(told) {
            let end: String = prompt.chars().rev().take(700).collect();
            let end: String = end.chars().rev().collect();
            return Err(format!(
                "{tool} {args:?}: {got:?}, wanted {told:?} in …{end}"
            ));
        }
        println!("HELFER: {tool} {got:?}");
        Ok(())
    }

    pub(super) fn service(&self, app: &str) -> Result<InstanceStatus, String> {
        let list = apps(self.admin)?;
        let of = list.iter().find(|a| a.app == app);
        let mut services = of
            .iter()
            .flat_map(|a| a.instances.iter())
            .filter(|i| i.role == Role::Service);
        match (services.next(), services.next()) {
            (Some(one), None) => Ok(one.clone()),
            other => Err(format!("{app}: not one service: {other:?}")),
        }
    }

    pub(super) fn file(&self, name: &str) -> Result<Vec<u8>, String> {
        std::fs::read(self.documents.join(name)).map_err(|e| format!("{name} {e}"))
    }

    pub(super) fn asked(&self) -> Vec<String> {
        held(&self.seen.asked).clone()
    }
}

pub(super) fn put(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let path = dir.join(name);
    std::fs::write(&path, bytes)?;
    std::os::unix::fs::chown(&path, None, Some(FILES_GROUP))?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o660))
}

/// The person's documents, one link that leads out of the places, and what it leads to.
fn fill(run: &Run, documents: &Path) -> std::io::Result<()> {
    put(documents, "three pages.pdf", PAGES)?;
    put(documents, "stock.csv", STOCK.as_bytes())?;
    put(documents, "letter.docx", DOCX)?;
    let secret = run.at("data/secret.pdf");
    std::fs::write(&secret, PAGES)?;
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644))?;
    match std::os::unix::fs::symlink(&secret, documents.join("link.pdf")) {
        // the Ultar kernel makes no link on a disk for a host program: none can be planted
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            println!("HELFER: the kernel makes no link in a person's place");
            Ok(())
        }
        made => made,
    }
}

/// What `kept` holds (a stand-in that broke off leaves it readable).
pub(super) fn held<T>(kept: &Mutex<T>) -> MutexGuard<'_, T> {
    kept.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The process runs as the app's user, not as the launcher or root.
pub(super) fn own_user(pid: u32, uid: u32) -> Result<(), String> {
    match ultar_sys::procs::user_of(pid) {
        Some(user) if user == uid => Ok(()),
        other => Err(format!("pid {pid} runs as {other:?}, not {uid}")),
    }
}

fn reading(b: &Bench, uid: u32) -> Result<(), String> {
    let done = StepOutcome::Done;
    if let Ok(early) = b.service("pdf") {
        if early.state == InstanceState::Running {
            return Err("pdf: its service ran before anybody asked".into());
        }
    }
    b.wants(
        "file_read",
        &[("place", PDF), ("part", "2")],
        done,
        "page 2 of 3",
    )?;
    let first = b.service("pdf")?;
    own_user(first.pid, uid)?;
    b.wants(
        "file_search",
        &[("place", PDF), ("words", "secret")],
        done,
        "page 3:",
    )?;
    let second = b.service("pdf")?;
    if first.pid != second.pid {
        return Err(format!("pdf: two services: {first:?} {second:?}"));
    }
    println!(
        "HELFER: pdf service pid={} uid={uid} in its cell",
        first.pid
    );
    // neither a link nor a step upwards leads out of the person's places
    for out in ["link.pdf", "..%2F..%2Fsecret.pdf"] {
        let place = format!("files://documents/{out}");
        let read = [("place", place.as_str()), ("part", "")];
        b.wants("file_read", &read, StepOutcome::Failed, "")?;
    }
    match b.asked() {
        none if none.is_empty() => Ok(()),
        asked => Err(format!("looking asked the person: {asked:?}")),
    }
}

/// `tool` changes `file` only after a yes; then `wanted` is told when it is read again.
fn changing(
    b: &Bench,
    tool: &str,
    args: &[(&str, &str)],
    file: &str,
    wanted: &str,
) -> Result<(), String> {
    let before = b.file(file)?;
    b.seen.confirm.store(false, Ordering::SeqCst);
    b.wants(tool, args, StepOutcome::NotConfirmed, "")?;
    if b.asked().last() != Some(&format!("agent.action.{tool}")) {
        return Err(format!("{tool}: the dialog was asked {:?}", b.asked()));
    }
    if b.file(file)? != before {
        return Err(format!("{tool}: a no changed {file}"));
    }
    b.seen.confirm.store(true, Ordering::SeqCst);
    b.wants(tool, args, StepOutcome::Done, "")?;
    if b.file(file)? == before {
        return Err(format!("{tool}: a yes changed nothing in {file}"));
    }
    let meta = std::fs::metadata(b.documents.join(file)).map_err(|e| e.to_string())?;
    if meta.gid() != FILES_GROUP || meta.mode() & 0o060 != 0o060 {
        return Err(format!(
            "{file}: other apps cannot work on it any more: {meta:?}"
        ));
    }
    let read = [("place", args[0].1), ("part", "")];
    let part = [("place", args[0].1), ("part", "A1:B2")];
    let read = if file == "stock.csv" { &part } else { &read };
    b.wants("file_read", read, StepOutcome::Done, wanted)
}

/// The service of `app` leaves by itself, with code 0, and is not started again.
fn rest(b: &Bench, app: &str) -> Result<(), String> {
    let pid = b.service(app)?.pid;
    let deadline = Instant::now() + REST;
    loop {
        let now = b.service(app)?;
        if now.state == InstanceState::Stopped {
            if now.last_exit != Some(Exit::Code(0)) || now.restarts != 0 {
                return Err(format!("{app}: its service ended {now:?}"));
            }
            println!("HELFER: {app} service pid={pid} left by itself, code 0");
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(format!("{app}: its service stays: {now:?}"));
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Every check of the helper's run; `dir`: `<id>.toml` and `<id>/` (the payload) of each app.
pub fn all(run: &Run, packages: &Packages, admin: &Client, dir: &Path) -> Result<(), String> {
    let seen = Arc::new(Seen::default());
    stand_ins(run, &seen)?;
    super::checks::wait_ready(admin)?;
    super::people::first(run, admin)?;
    let mut uids = Vec::new();
    for id in APPS {
        let manifest = run.at(&format!("{id}.toml"));
        let package = run.at(&format!("{id}.uap"));
        std::fs::copy(dir.join(format!("{id}.toml")), &manifest)
            .map_err(|e| format!("{id}.toml {e}"))?;
        ultar_pkg::pack_and_sign(&manifest, &dir.join(id), &package, &packages.system)?;
        uids.push(install(admin, package.display().to_string())?);
        let _ = std::fs::remove_file(package);
    }
    println!("HELFER: installed {APPS:?} as {uids:?}");
    let documents = run.at("data/areas/documents");
    fill(run, &documents).map_err(|e| format!("documents {e}"))?;
    let b = Bench {
        admin,
        shell: client(run, "desktop")?,
        seen,
        documents,
    };
    reading(&b, uids[0])?;
    let write = [
        ("place", BOOK),
        ("range", "A2:B2"),
        ("values", "[[\"screws\",12]]"),
    ];
    changing(&b, "sheet_write", &write, "stock.csv", "screws\t12")?;
    let replace = [("place", LETTER), ("find", "10"), ("with", "12")];
    changing(
        &b,
        "doc_replace",
        &replace,
        "letter.docx",
        "the price is 12.",
    )?;
    let insert = [("place", LETTER), ("text", "Regards")];
    changing(&b, "doc_insert", &insert, "letter.docx", "Regards")?;
    super::office_send::office(&b, uids[3])?;
    super::office_send::send(run, &b)?;
    rest(&b, "pdf")?;
    // … and comes again when it is needed
    let again = [("place", PDF), ("part", "1")];
    b.wants("file_read", &again, StepOutcome::Done, "page 1 of 3")
        .and_then(|()| b.service("pdf"))
        .and_then(|now| own_user(now.pid, uids[0]))?;
    Ok(())
}
