//! The Store installs and removes only after a question (OFFEN-PLAN 2.11): it holds
//! `launcher.store`, not `launcher.admin`. A new app, an update with new rights and every
//! removal wait for an administrator in the system dialog (`sysdialog.authenticate`, here a
//! stand-in that answers as told); a declined question leaves everything as it was. An
//! update without new rights goes through without a question; the administrator is never
//! asked. The App-Builder installs what this device made, in the same way and nothing else
//! (`launcher.install_made`, OFFEN-PLAN 11.13).

mod common;

use common::World;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use ultar_bus::messages::launcher::{
    About, History, Install, InstallMade, List, Rollback, Uninstall, ERROR_DECLINED,
    ERROR_NAME_TAKEN, ERROR_UNKNOWN_APP,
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
identity = "app.km-code-craft.appbuilder"
call = ["launcher.install_made"]

[[rule]]
identity = "app.store"
call = ["launcher.list", "launcher.about", "launcher.install", "launcher.uninstall", "launcher.free_items", "launcher.free", "launcher.history", "launcher.rollback", "launcher.store"]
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

/// A launcher lets two changes wait at once and counts them for its process: one setup at a time.
static ALONE: Mutex<()> = Mutex::new(());

/// The bus with the launcher, the stand-in dialog, the Store and the administrator's tool.
struct Setup {
    _alone: MutexGuard<'static, ()>,
    world: World,
    answers: Arc<Dialog>,
    store: Client,
    builder: Client,
    life: Lifecycle,
    serving: std::thread::JoinHandle<()>,
    broker: Broker,
}

fn setup(tag: &str) -> Setup {
    let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::new(tag);
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&world.path("bus-launcher.sock"), fixed("system.launcher"))
        .listen(&world.path("dialog.sock"), fixed("system.sysdialog"))
        .listen(&world.path("admin.sock"), fixed("system.admin"))
        .listen(&world.path("store.sock"), fixed("app.store"))
        .listen(
            &world.path("builder.sock"),
            fixed("app.km-code-craft.appbuilder"),
        )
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
        _alone: alone,
        builder: client(&world, "builder.sock"),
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
    // the Store's list calls it as the question did, in the Store's own language
    let told = store.call(&About { lang: "en".into() }, common::WAIT);
    let told = told.unwrap().apps;
    let named: Vec<(&str, &str)> = told.iter().map(|a| (&*a.app, &*a.name)).collect();
    assert_eq!(named, [("store.good", "Good Game")]);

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

/// A package with this id and version, signed with the private key `key`.
fn signed(s: &Setup, (id, version): (&str, &str), rights: &str, key: &str) -> String {
    let names = "[form]\nnames = { ar = \"المخزن\", en = \"Stock\" }\n";
    let text = format!(
        "id = \"{id}\"\nversion = \"{version}\"\nkind = \"native\"\nname = \"app.stock.name\"\n\
         exec = \"{}\"\nargs = [\"run\"]\n[permissions]\n{rights}\n{names}",
        common::TESTAPP
    );
    let name = format!("{id}-{version}-{}", &key[..8]);
    s.world.sign_with(&name, &text, key)
}

/// The App-Builder's call for a package and the public key it names.
fn made(package: &str, key: &str) -> InstallMade {
    InstallMade {
        package: package.to_owned(),
        key: key.to_owned(),
    }
}

fn times(s: &Setup) -> usize {
    s.answers.asked.load(Ordering::SeqCst)
}

/// Asked first, and the question says that this device made the app; a no installs nothing.
#[test]
fn an_app_this_device_made_is_installed_after_a_question() {
    let s = setup("made-here");
    let (own, public) = ultar_pkg::keygen();
    let first = signed(&s, ("local.stock", "1.0.0"), "", &own);
    assert!(declined(
        s.builder.call(&made(&first, &public), common::WAIT)
    ));
    let asked = s.answers.last.lock().unwrap().clone().unwrap();
    assert_eq!(asked.app_id, "app.km-code-craft.appbuilder");
    assert_eq!(asked.action.key, "launcher.confirm.made");
    assert_eq!(shown(&s.answers), ["المخزن", "local.stock", "1.0.0"]);
    assert_eq!(version_of(&s.store, "local.stock"), None);
    s.answers.yes.store(true, Ordering::SeqCst);
    let reply = s
        .builder
        .call(&made(&first, &public), common::WAIT)
        .unwrap();
    assert_eq!(
        (reply.app.as_str(), reply.profile.as_str()),
        ("local.stock", "app.standard")
    );

    // the same key again: no question without new rights, one with them
    s.answers.yes.store(false, Ordering::SeqCst);
    let second = signed(&s, ("local.stock", "1.1.0"), "", &own);
    s.builder
        .call(&made(&second, &public), common::WAIT)
        .unwrap();
    assert_eq!(times(&s), 2);
    let more = signed(
        &s,
        ("local.stock", "1.2.0"),
        "bus = [\"launcher.pick\"]",
        &own,
    );
    assert!(declined(
        s.builder.call(&made(&more, &public), common::WAIT)
    ));
}

/// The name of an app is its maker's (OFFEN-PLAN 1.6): another key – another person's App-Builder –
/// never takes it over, whatever the person would say, also once it is gone and its data kept. The
/// answer says so, for the App-Builder to offer another name; nobody is asked about it.
#[test]
fn what_somebody_built_here_keeps_its_name() {
    let s = setup("made-name");
    s.answers.yes.store(true, Ordering::SeqCst);
    let (own, public) = ultar_pkg::keygen();
    let first = signed(&s, ("local.stock", "1.0.0"), "", &own);
    s.builder
        .call(&made(&first, &public), common::WAIT)
        .unwrap();
    let (other, others) = ultar_pkg::keygen();
    let second = signed(&s, ("local.stock", "2.0.0"), "", &other);
    let taken = |s: &Setup| match s.builder.call(&made(&second, &others), common::WAIT) {
        Err(BusError::Remote(ErrorCode::Service(code))) => code == ERROR_NAME_TAKEN,
        _ => false,
    };
    assert!(taken(&s));
    let version = version_of(&s.store, "local.stock");
    assert_eq!(version.as_deref(), Some("1.0.0"));
    assert_eq!(times(&s), 1, "the first one alone");
    let gone = Uninstall {
        app: "local.stock".into(),
        keep_data: true,
    };
    s.store.call(&gone, common::WAIT).unwrap();
    assert_eq!(version_of(&s.store, "local.stock"), None);
    assert!(taken(&s));
    assert_eq!(times(&s), 2, "and its removal");
}

/// The key given with a package makes nothing trusted: not another id, not a language pack, not a
/// package of somebody else, and not the same key by another way.
#[test]
fn the_app_builder_installs_nothing_but_apps_of_this_device() {
    let s = setup("made-only");
    s.answers.yes.store(true, Ordering::SeqCst);
    let (own, public) = ultar_pkg::keygen();
    let (_, others) = ultar_pkg::keygen();
    let local = signed(&s, ("local.stock", "1.0.0"), "", &own);
    let language = "id = \"fr\"\nname = \"fr\"\nversion = \"1.0.0\"\nkind = \"locale\"\n";
    let refused = [
        (local.clone(), others.clone()),
        (local.clone(), "no key".to_owned()),
        (
            signed(&s, ("acme.stock", "1.0.0"), "", &own),
            public.clone(),
        ),
        (signed(&s, ("stock", "1.0.0"), "", &own), public.clone()),
        (
            signed(&s, ("store.good", "1.0.0"), "", &s.world.store_key),
            s.world.store_pub.clone(),
        ),
        (
            s.world.sign_with("language", language, &own),
            public.clone(),
        ),
    ];
    for (package, key) in &refused {
        let answer = s.builder.call(&made(package, key), common::WAIT);
        assert!(answer.is_err() && !declined(answer), "{package}");
    }
    assert_eq!(times(&s), 0, "nobody is asked about what is refused anyway");
    // the App-Builder has no other way, and nobody else has this one
    let denied = |e: BusError| matches!(e, BusError::Remote(ErrorCode::PermissionDenied));
    let other_way = s.builder.call(&install(local.clone()), common::WAIT);
    assert!(denied(other_way.unwrap_err()));
    let stranger = s.store.call(&made(&local, &public), common::WAIT);
    assert!(denied(stranger.unwrap_err()));
    // and once such an app is installed, its key opens no other door
    s.builder
        .call(&made(&local, &public), common::WAIT)
        .unwrap();
    let next = signed(&s, ("local.other", "1.0.0"), "", &own);
    assert!(s.store.call(&install(next), common::WAIT).is_err());
    assert_eq!(times(&s), 1);
    assert!(!s.world.path("state/own-key").exists());
}

/// Two changes may wait at once, and a place is free again with its answer: two callers that want
/// one thing after the other are never told "busy" (26 December 2026, on a loaded machine).
#[test]
fn a_change_gives_its_place_back_with_its_answer() {
    let s = setup("places");
    let one_after_the_other = |store: &Client| {
        let nothing = Uninstall {
            app: "store.nothing".into(),
            keep_data: false,
        };
        (0..400).find_map(|n| match store.call(&nothing, common::WAIT) {
            Err(BusError::Remote(ErrorCode::Service(ERROR_UNKNOWN_APP))) => None,
            other => Some((n, other.map(|_| ()))),
        })
    };
    let second = client(&s.world, "store.sock");
    std::thread::scope(|scope| {
        let beside = scope.spawn(move || one_after_the_other(&second));
        let first = one_after_the_other(&s.store);
        let answers = format!("{first:?} {:?}", beside.join().unwrap());
        assert_eq!(answers, "None None");
    });
    assert_eq!(
        times(&s),
        0,
        "nobody is asked about an app that is not there"
    );
}
