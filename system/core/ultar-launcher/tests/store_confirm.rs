//! The Store installs and removes only after a question (OFFEN-PLAN 2.11): it holds
//! `launcher.store`, not `launcher.admin`. A new app, an update with new rights and every
//! removal wait for an administrator in the system dialog (`sysdialog.authenticate`, here a
//! stand-in that answers as told); a declined question leaves everything as it was. An
//! update without new rights goes through without a question; the administrator is never
//! asked.

mod common;

use common::World;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::launcher::{
    History, Install, List, Rollback, Uninstall, ERROR_DECLINED, ERROR_UNKNOWN_APP,
};
use ultar_bus::messages::sysdialog::{grant, AuthResult, Authenticate, AuthenticateReply};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_launcher::service::{self, Admins};
use ultar_service::{Lifecycle, StopCause};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
call = ["sysdialog.authenticate"]

[[rule]]
identity = "system.sysdialog"
register = ["sysdialog"]

[[rule]]
identity = "system.admin"
call = ["launcher.*"]

[[rule]]
identity = "app.store"
call = ["launcher.list", "launcher.install", "launcher.uninstall", "launcher.free_items", "launcher.free", "launcher.history", "launcher.rollback", "launcher.store"]
"#;

/// What the stand-in of the system dialog answers, and how often it was asked.
#[derive(Default)]
struct Dialog {
    yes: AtomicBool,
    asked: AtomicUsize,
    last: Mutex<Option<Authenticate>>,
}

fn client(world: &World, socket: &str) -> Client {
    let options = ClientOptions {
        connect_retry_for: Duration::from_secs(5),
        ..ClientOptions::named("test")
    };
    Client::connect(&world.path(socket), options).unwrap()
}

/// Nonces of the stand-in dialog: never the same twice in this process (the launcher spends each).
static NONCES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn dialog(world: &World, answers: &Arc<Dialog>) {
    let connection = client(world, "dialog.sock");
    let endpoint = connection.register("sysdialog").unwrap();
    let answers = Arc::clone(answers);
    std::thread::spawn(move || {
        let _connection = connection;
        endpoint.run(|request| {
            let _ = request.respond::<Authenticate>(|ask| {
                answers.asked.fetch_add(1, Ordering::SeqCst);
                let result = if answers.yes.load(Ordering::SeqCst) {
                    AuthResult::Authorized
                } else {
                    AuthResult::Cancelled
                };
                // as the system dialog answers version 2: a grant for exactly the subject shown,
                // with a fresh nonce
                let mut nonce = [0u8; 16];
                nonce[..8].copy_from_slice(&NONCES.fetch_add(1, Ordering::SeqCst).to_le_bytes());
                let reply = AuthenticateReply::to(&ask, result, nonce, grant::now_ms());
                *answers.last.lock().unwrap() = Some(ask);
                Ok(reply)
            });
        });
    });
}

fn version_of(store: &Client, app: &str) -> Option<String> {
    let list = store.call(&List {}, common::WAIT).unwrap();
    list.apps
        .into_iter()
        .find(|a| a.app == app)
        .map(|a| a.version)
}

fn declined<T: std::fmt::Debug>(result: Result<T, BusError>) -> bool {
    matches!(
        result,
        Err(BusError::Remote(ErrorCode::Service(ERROR_DECLINED)))
    )
}

/// The bus with the launcher, the stand-in dialog, the Store and the administrator's tool.
struct Setup {
    world: World,
    answers: Arc<Dialog>,
    store: Client,
    life: Lifecycle,
    serving: std::thread::JoinHandle<()>,
    broker: Broker,
}

fn setup(tag: &str) -> Setup {
    let mut world = World::new(tag);
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&world.path("bus-launcher.sock"), fixed("system.launcher"))
        .listen(&world.path("dialog.sock"), fixed("system.sysdialog"))
        .listen(&world.path("admin.sock"), fixed("system.admin"))
        .listen(&world.path("store.sock"), fixed("app.store"))
        .start()
        .unwrap();
    let answers = Arc::new(Dialog::default());
    dialog(&world, &answers);
    let launcher = world.open_default();
    std::fs::write(world.path("policy.toml"), POLICY).unwrap();
    let admins = Arc::new(Mutex::new(Admins::load(Some(&world.path("policy.toml")))));
    let life = Lifecycle::new();
    let serving = {
        let (launcher, life, socket) = (
            Arc::clone(&launcher),
            life.clone(),
            world.path("bus-launcher.sock"),
        );
        std::thread::spawn(move || service::serve(socket, launcher, admins, life))
    };
    let store = client(&world, "store.sock");
    assert!(common::wait_until_ok(|| store
        .call(&List {}, Duration::from_secs(1))
        .is_ok()));
    Setup {
        world,
        answers,
        store,
        life,
        serving,
        broker,
    }
}

const RIGHTS: &str = "[permissions]\nnetwork = \"ask\"\n\
    [form]\nnames = { ar = \"لعبة جيدة\", en = \"Good Game\" }\n";

/// The values the question about a change showed last, in their order.
fn shown(answers: &Dialog) -> Vec<String> {
    let last = answers.last.lock().unwrap();
    let subject = last.as_ref().and_then(|ask| ask.subject.as_ref());
    let args = &subject.expect("a subject").args;
    args.iter().map(|(_, value)| value.clone()).collect()
}

fn install(package: String) -> Install {
    Install { package }
}

/// A new app (declined, then confirmed), an update without new rights (no question) and one
/// that wants more (declined: the installed version stays).
fn installing(s: &Setup) {
    let (store, answers) = (&s.store, &s.answers);
    // a new app: declined – nothing installed
    let first = s.world.package("store.good", "1.0.0", RIGHTS, false);
    assert!(declined(store.call(&install(first.clone()), common::WAIT)));
    assert_eq!(answers.asked.load(Ordering::SeqCst), 1);
    assert_eq!(version_of(store, "store.good"), None);
    let asked = answers.last.lock().unwrap().clone().unwrap();
    assert_eq!(asked.app_id, "app.store");
    assert_eq!(asked.action.key, "launcher.confirm.install");
    // version 2: the question is bound to the change (kind, app, version)
    let subject = asked.subject.as_ref().expect("a subject");
    assert_eq!(subject.tool, "launcher.confirm.install");
    assert_eq!(asked.shown(), asked.action);
    // the app by its name in the person's language, its id behind it
    assert_eq!(shown(answers), ["لعبة جيدة", "store.good", "1.0.0"]);

    // confirmed – installed
    answers.yes.store(true, Ordering::SeqCst);
    store.call(&install(first), common::WAIT).unwrap();
    assert_eq!(answers.asked.load(Ordering::SeqCst), 2);
    assert_eq!(version_of(store, "store.good").as_deref(), Some("1.0.0"));

    // an update without new rights: no question, even where the answer would be no
    answers.yes.store(false, Ordering::SeqCst);
    let same = s.world.package("store.good", "1.1.0", RIGHTS, false);
    store.call(&install(same), common::WAIT).unwrap();
    assert_eq!(answers.asked.load(Ordering::SeqCst), 2);
    assert_eq!(version_of(store, "store.good").as_deref(), Some("1.1.0"));

    // an update that wants more: asked, declined – the installed version stays
    let more = "[permissions]\nnetwork = \"ask\"\nbus = [\"settings.get\"]\n";
    let wider = s.world.package("store.good", "1.2.0", more, false);
    assert!(declined(store.call(&install(wider), common::WAIT)));
    assert_eq!(answers.asked.load(Ordering::SeqCst), 3);
    let asked = answers.last.lock().unwrap().clone().unwrap();
    assert_eq!(asked.action.key, "launcher.confirm.update");
    // a manifest that names itself nowhere: the last part of the id
    assert_eq!(shown(answers), ["Good", "store.good", "1.2.0"]);
    assert_eq!(version_of(store, "store.good").as_deref(), Some("1.1.0"));
}

/// Removing: declined (app and data stay), an unknown app (no question), confirmed (gone).
fn removing(s: &Setup) {
    let (store, answers) = (&s.store, &s.answers);
    let data = s.world.path("appdata/store.good");
    assert!(data.is_dir());
    let remove = Uninstall {
        app: "store.good".into(),
        keep_data: false,
    };
    assert!(declined(store.call(&remove, common::WAIT)));
    assert_eq!(answers.asked.load(Ordering::SeqCst), 4);
    assert_eq!(shown(answers), ["لعبة جيدة", "store.good"]);
    assert_eq!(version_of(store, "store.good").as_deref(), Some("1.1.0"));
    assert!(data.is_dir(), "the data stay");

    // an app that is not there: the plain answer, no question
    let nothing = Uninstall {
        app: "store.nothing".into(),
        keep_data: false,
    };
    assert!(matches!(
        store.call(&nothing, common::WAIT),
        Err(BusError::Remote(ErrorCode::Service(ERROR_UNKNOWN_APP)))
    ));
    assert_eq!(answers.asked.load(Ordering::SeqCst), 4);

    // confirmed – removed
    answers.yes.store(true, Ordering::SeqCst);
    store.call(&remove, common::WAIT).unwrap();
    assert_eq!(answers.asked.load(Ordering::SeqCst), 5);
    assert_eq!(version_of(store, "store.good"), None);
    assert!(!data.exists());
}

#[test]
fn the_store_changes_apps_only_after_a_question_and_a_no_changes_nothing() {
    let s = setup("store-confirm");
    installing(&s);
    removing(&s);

    // the administrator installs without a question
    s.answers.yes.store(false, Ordering::SeqCst);
    let admin = client(&s.world, "admin.sock");
    let again = s.world.package("store.good", "1.3.0", RIGHTS, false);
    admin.call(&install(again), common::WAIT).unwrap();
    assert_eq!(s.answers.asked.load(Ordering::SeqCst), 5);
    assert_eq!(version_of(&s.store, "store.good").as_deref(), Some("1.3.0"));

    s.life.request_stop(StopCause::Request);
    drop(s.broker);
    s.serving.join().unwrap();
}

/// Going back to the version before (OFFEN-PLAN 2.13): for the Store always a question that
/// names the version; a no keeps the installed version; the administrator is not asked.
#[test]
fn the_store_goes_back_to_the_version_before_only_after_a_question() {
    let s = setup("store-rollback");
    let (store, answers) = (&s.store, &s.answers);
    let admin = client(&s.world, "admin.sock");
    let tool = |v: &str| {
        install(
            s.world
                .package_own_program("store.tool", v, &["run"], false),
        )
    };
    admin.call(&tool("1.0.0"), common::WAIT).unwrap();
    admin.call(&tool("1.1.0"), common::WAIT).unwrap();
    let history = store
        .call(
            &History {
                app: "store.tool".into(),
            },
            common::WAIT,
        )
        .unwrap();
    assert_eq!(history.rollback.as_deref(), Some("1.0.0"));
    let back = Rollback {
        app: "store.tool".into(),
    };
    // declined: the installed version stays
    assert!(declined(store.call(&back, common::WAIT)));
    assert_eq!(answers.asked.load(Ordering::SeqCst), 1);
    let asked = answers.last.lock().unwrap().clone().unwrap();
    assert_eq!(asked.action.key, "launcher.confirm.rollback");
    assert_eq!(shown(answers), ["Tool", "store.tool", "1.0.0"]);
    assert_eq!(version_of(store, "store.tool").as_deref(), Some("1.1.0"));
    // confirmed: back to 1.0.0
    answers.yes.store(true, Ordering::SeqCst);
    let reply = store.call(&back, common::WAIT).unwrap();
    assert_eq!(reply.version, "1.0.0");
    assert_eq!(version_of(store, "store.tool").as_deref(), Some("1.0.0"));
    // the administrator goes back without a question
    answers.yes.store(false, Ordering::SeqCst);
    admin.call(&tool("1.2.0"), common::WAIT).unwrap();
    admin.call(&back, common::WAIT).unwrap();
    assert_eq!(answers.asked.load(Ordering::SeqCst), 2);
    assert_eq!(version_of(store, "store.tool").as_deref(), Some("1.0.0"));

    s.life.request_stop(StopCause::Request);
    drop(s.broker);
    s.serving.join().unwrap();
}
