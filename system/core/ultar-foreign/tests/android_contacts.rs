//! The contacts of the person for Android apps, through the real `ultar-foreign` behind
//! the real broker: the lines of an app's cell as the launcher passes them on
//! (`foreign.android_line`), the person's answer in the system dialog and in the settings,
//! and the contacts service's call `contacts.list`. The contacts service and the dialog
//! are stand-ins here (the real contacts service is checked in its own crate, also with
//! the rights this service has there); every answer line is checked as the launcher
//! would write it into the cell.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use ultar_bus::messages::contacts::{Contact, List, ListReply, Status};
use ultar_bus::messages::foreign::{android_answer_ok, AndroidLine, Outcome, SetAndroid};
use ultar_bus::messages::sysdialog::{AskPermission, Decision, Permission, PermissionReply};
use ultar_bus::{BusError, Client, ErrorCode};
use ultar_foreign::state::{AndroidDecisions, ApkFacts, AppRecord, State};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

/// The rights of the shipped policy that matter here: the service may call
/// `contacts.list` and nothing else of the contacts service.
const POLICY: &str = r#"
[[rule]]
identity = "system.foreign"
register = ["foreign"]
publish = ["foreign.progress", "foreign.changed"]
subscribe = ["session.state", "account.removed"]
call = ["sysdialog.permission", "notify.post", "notify.dismiss", "contacts.list"]

[[rule]]
identity = "system.launcher"
call = ["foreign.android_line"]

[[rule]]
identity = "app.settings"
call = ["foreign.set_android"]

[[rule]]
identity = "system.sysdialog"
register = ["sysdialog"]

[[rule]]
identity = "system.contactsd"
register = ["contacts"]
"#;

const IDS: [&str; 5] = [
    "system.foreign",
    "system.launcher",
    "app.settings",
    "system.sysdialog",
    "system.contactsd",
];
const READ: &str = "android.permission.READ_CONTACTS";
/// Contacts the stand-in store hands out at once (the real one: 250).
const PART: usize = 50;

fn app(id: &str, name: &str, declared: &[&str]) -> AppRecord {
    AppRecord {
        id: id.into(),
        name: name.into(),
        names: Vec::new(),
        source: "apk".into(),
        package: format!("org.example.{name}"),
        entry: format!("org.example.{name}"),
        version: "1".into(),
        icon: String::new(),
        exec: ultar_foreign::apk::RUN.into(),
        args: Vec::new(),
        network: true,
        lan: false,
        folders: Vec::new(),
        microphone: false,
        apk: ApkFacts {
            version_code: 1,
            android: AndroidDecisions {
                declared: declared.iter().map(|w| (*w).to_owned()).collect(),
                ..AndroidDecisions::default()
            },
            ..ApkFacts::default()
        },
    }
}

/// The person's contacts as the stand-in store keeps them.
fn people() -> Vec<Contact> {
    (0..120u64)
        .map(|i| Contact {
            id: i + 1,
            name: format!("شخص {i:03}"),
            number: format!("+963 944 {i:03}"),
        })
        .collect()
}

struct Scene {
    world: World,
    _service: Daemon,
    launcher: Client,
    settings: Client,
    /// How often the store was read.
    reads: Arc<AtomicU32>,
    /// What the store answers with (`NoUser`: nobody in front).
    status: Arc<Mutex<Status>>,
    /// The questions the person saw: (app id, app name, permission).
    asked: Asked,
}

type Asked = Arc<Mutex<Vec<(String, String, Permission)>>>;

/// The stand-in contacts service: the pages of [`people`], or no list while `status` says
/// that there is none.
fn serve_contacts(world: &World, reads: Arc<AtomicU32>, status: Arc<Mutex<Status>>) {
    world.serve("system.contactsd", "contacts", move |request| {
        let _ = request.respond::<List>(|list| {
            reads.fetch_add(1, Ordering::SeqCst);
            let status = *status.lock().unwrap();
            if status != Status::Ready {
                return Ok(ListReply {
                    status,
                    ..ListReply::default()
                });
            }
            let all = people();
            let from = (list.offset as usize).min(all.len());
            let to = (from + PART).min(all.len());
            Ok(ListReply {
                status,
                contacts: all[from..to].to_vec(),
                next: (to < all.len()).then_some(to as u32),
                total: all.len() as u32,
            })
        });
    });
}

/// The stand-in system dialog: the person answers per app as `answers` says (an app
/// without an answer gets none) and every question is noted.
fn serve_dialog(world: &World, answers: &[(&str, Decision)], asked: Asked) {
    let answers: HashMap<String, Decision> = answers
        .iter()
        .map(|(id, d)| ((*id).to_owned(), *d))
        .collect();
    world.serve("system.sysdialog", "sysdialog", move |request| {
        let _ = request.respond::<AskPermission>(|ask| {
            let decision = answers
                .get(&ask.app_id)
                .copied()
                .ok_or(ErrorCode::ServiceBusy)?;
            asked
                .lock()
                .unwrap()
                .push((ask.app_id, ask.app_name, ask.permission));
            Ok(PermissionReply { decision })
        });
    });
}

fn scene(tag: &str, answers: &[(&str, Decision)]) -> Scene {
    let world = World::new(tag, POLICY, &IDS);
    let root = world.subdir("foreign");
    let state = State {
        apps: vec![
            app("foreign.apk-chat", "Chat", &["contacts", "notifications"]),
            app("foreign.apk-game", "Game", &["notifications"]),
            app("foreign.apk-spy", "Spy", &["contacts"]),
            app("foreign.apk-once", "Once", &["contacts"]),
        ],
        ..State::default()
    };
    state.save(&root.join("state.toml")).unwrap();
    let (reads, status) = (
        Arc::new(AtomicU32::new(0)),
        Arc::new(Mutex::new(Status::Ready)),
    );
    serve_contacts(&world, reads.clone(), status.clone());
    let asked: Asked = Arc::default();
    serve_dialog(&world, answers, asked.clone());
    let sources = world.subdir("sources");
    let service = world.spawn(
        env!("CARGO_BIN_EXE_ultar-foreign"),
        "system.foreign",
        &[
            "--root",
            root.to_str().unwrap(),
            "--sources",
            sources.to_str().unwrap(),
        ],
    );
    let launcher = world.client("system.launcher");
    let settings = world.client("app.settings");
    let scene = Scene {
        world,
        _service: service,
        launcher,
        settings,
        reads,
        status,
        asked,
    };
    // the service is up once it answers a line
    assert!(wait_until(WAIT, || scene
        .try_line("foreign.apk-game", "query x")
        .is_ok()));
    scene
}

impl Scene {
    fn try_line(&self, id: &str, line: &str) -> Result<String, BusError> {
        let call = AndroidLine {
            id: id.into(),
            line: line.into(),
        };
        self.launcher.call(&call, WAIT).map(|r| r.answer)
    }

    /// The answer to a line of the app `id`, as the launcher writes it into the cell.
    fn line(&self, id: &str, line: &str) -> String {
        let answer = self.try_line(id, line).unwrap();
        assert!(android_answer_ok(&answer), "{answer:?}");
        answer
    }

    fn set(&self, id: &str, allow: bool) -> Outcome {
        let set = SetAndroid {
            id: id.into(),
            word: "contacts".into(),
            allow,
        };
        self.settings.call(&set, WAIT).unwrap().outcome
    }

    fn reads(&self) -> u32 {
        self.reads.load(Ordering::SeqCst)
    }

    /// Reads the whole list the way the app's runtime does (`UltarDevices.contacts`).
    fn read_all(&self, id: &str) -> Vec<(String, String)> {
        let (mut offset, mut seen) = (0u32, Vec::new());
        for _ in 0..64 {
            let line = self.line(id, &format!("contacts {offset}"));
            let words: Vec<&str> = line.split(' ').collect();
            assert_eq!(words[0], "list", "{line}");
            for pair in words[2..].chunks(2) {
                seen.push((unhex(pair[0]), unhex(pair[1])));
            }
            if words[1] == "end" {
                return seen;
            }
            let next: u32 = words[1].parse().unwrap();
            assert!(next > offset, "every page moves on");
            offset = next;
        }
        panic!("the list never ended");
    }
}

fn unhex(hex: &str) -> String {
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    String::from_utf8(bytes).unwrap()
}

#[test]
fn an_allowed_app_reads_the_persons_contacts_and_nobody_else_does() {
    let s = scene(
        "foreign-contacts",
        &[
            ("foreign.apk-chat", Decision::AllowAlways),
            ("foreign.apk-spy", Decision::Deny),
        ],
    );
    let (chat, game, spy) = ("foreign.apk-chat", "foreign.apk-game", "foreign.apk-spy");
    // nothing decided: a data line never asks the person and reads nothing
    assert_eq!(s.line(chat, "contacts 0"), "denied");
    assert_eq!(s.line(chat, &format!("query {READ}")), "denied");
    assert!(s.asked.lock().unwrap().is_empty());
    // the app asks: the person sees the question for contacts, with the app's name
    assert_eq!(s.line(chat, &format!("ask {READ}")), "granted");
    assert_eq!(
        *s.asked.lock().unwrap(),
        vec![(chat.to_owned(), "Chat".to_owned(), Permission::Contacts)]
    );
    assert_eq!(s.line(chat, &format!("query {READ}")), "granted");
    assert_eq!(s.reads(), 0, "no question and no refusal read the store");
    // allowed: exactly the person's contacts, each once, in the store's order
    let read = s.read_all(chat);
    let expected: Vec<(String, String)> =
        people().into_iter().map(|c| (c.name, c.number)).collect();
    assert_eq!(read, expected);
    let lines = s.reads();
    assert!((2..=64).contains(&lines), "one reading per line: {lines}");
    // not declared in its manifest: never asked, never answered
    assert_eq!(s.line(game, &format!("ask {READ}")), "denied");
    assert_eq!(s.line(game, "contacts 0"), "denied");
    // the person says no: remembered, not asked again, nothing read
    assert_eq!(s.line(spy, &format!("ask {READ}")), "denied");
    assert_eq!(s.line(spy, &format!("ask {READ}")), "denied");
    assert_eq!(s.line(spy, "contacts 0"), "denied");
    assert_eq!(s.asked.lock().unwrap().len(), 2, "one question per app");
    assert_eq!(s.reads(), lines, "none of the refused lines read the store");
    // taken back in the settings: the very next line is refused
    assert_eq!(s.set(chat, false), Outcome::Done);
    assert_eq!(s.line(chat, "contacts 0"), "denied");
    assert_eq!(s.line(chat, &format!("query {READ}")), "denied");
    assert_eq!(s.reads(), lines);
    // and allowed there for the app the person had refused
    assert_eq!(s.set(spy, true), Outcome::Done);
    assert_eq!(s.read_all(spy).len(), 120);
    // an app that never declared contacts cannot be allowed them
    assert_eq!(s.set(game, true), Outcome::Invalid);
    assert_eq!(s.line(game, "contacts 0"), "denied");
    // the answers are on disk: the decisions outlive the service
    let state = State::load(&s.world.dir.join("foreign/state.toml")).unwrap();
    let decision = |id: &str| state.get(id).unwrap().apk.android.clone();
    assert_eq!(decision(chat).denied, vec!["contacts"]);
    assert_eq!(decision(spy).granted, vec!["contacts"]);
    assert!(decision(game).granted.is_empty());
}

#[test]
fn this_time_only_ends_with_the_app_and_a_closed_store_gives_no_list() {
    let s = scene(
        "foreign-contacts-once",
        &[("foreign.apk-once", Decision::AllowOnce)],
    );
    let once = "foreign.apk-once";
    assert_eq!(s.line(once, &format!("ask {READ}")), "granted");
    assert_eq!(s.read_all(once).len(), 120);
    // nobody in front, or the person's store is damaged: no list – not an empty one
    for closed in [Status::NoUser, Status::Unavailable] {
        *s.status.lock().unwrap() = closed;
        assert_eq!(s.line(once, "contacts 0"), "error");
    }
    *s.status.lock().unwrap() = Status::Ready;
    assert!(s.line(once, "contacts 100").starts_with("list end "));
    // the app ends (the launcher says so): the answer is gone with it
    assert_eq!(s.line(once, "ended"), "ok");
    assert_eq!(s.line(once, "contacts 0"), "denied");
    assert_eq!(s.line(once, &format!("query {READ}")), "denied");
    // nothing was stored for "this time only"
    let state = State::load(&s.world.dir.join("foreign/state.toml")).unwrap();
    let android = &state.get(once).unwrap().apk.android;
    assert!(android.granted.is_empty() && android.denied.is_empty());
    // lines that are no contacts lines are not understood, and an unknown app gets nothing
    for bad in [
        "contacts",
        "contacts -1",
        "contacts 0 0",
        "contacts add x 1",
    ] {
        assert_eq!(s.line(once, bad), "error", "{bad}");
    }
    assert_eq!(s.line("foreign.apk-nobody", "contacts 0"), "error");
}
