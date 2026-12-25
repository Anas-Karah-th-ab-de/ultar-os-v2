//! `launcher.ask_right` (OFFEN-PLAN 3.18): a store app starts with no right and can have one only by
//! the person's "Allow" in the system dialog (`sysdialog.permission`, here a stand-in that answers as
//! told). It asks for itself, from its window; Settings, which may take rights back, has the person
//! asked for any app. Until 25.12.2026 nobody could give a store app a right it declared, and a right
//! taken back in Settings never came back.

mod common;

use common::{wait_state, World, WAIT};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::launcher::{
    AskRight, AskRightReply, InstanceState as S, List, Revoke, Role, ERROR_NOT_DECLARED,
    ERROR_NOT_GRANTABLE,
};
use ultar_bus::messages::sysdialog::{
    AskPermission, Decision, Permission, PermissionReply, REASON_SETTINGS,
};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_launcher::launcher::Launcher;
use ultar_launcher::service::{self, Admins};
use ultar_service::{Lifecycle, StopCause};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
call = ["sysdialog.permission"]

[[rule]]
identity = "system.sysdialog"
register = ["sysdialog"]

[[rule]]
identity = "app.settings"
call = ["launcher.list", "launcher.revoke", "launcher.ask_right"]

[[rule]]
identity = "app.store.good"
call = ["launcher.ask_right"]
"#;

/// The stand-in of the system dialog: what it answers, what it was asked.
struct Dialog {
    answer: Mutex<Decision>,
    count: AtomicUsize,
    last: Mutex<Option<AskPermission>>,
}

impl Dialog {
    fn says(&self, answer: Decision) {
        *self.answer.lock().unwrap() = answer;
    }

    fn asked(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }

    fn last(&self) -> AskPermission {
        self.last.lock().unwrap().clone().expect("a question")
    }
}

fn client(world: &World, socket: &str) -> Client {
    let options = ClientOptions {
        connect_retry_for: Duration::from_secs(5),
        ..ClientOptions::named("test")
    };
    Client::connect(&world.path(socket), options).unwrap()
}

struct Setup {
    world: World,
    dialog: Arc<Dialog>,
    launcher: Arc<Launcher>,
    settings: Client,
    app: Client,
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
        .listen(&world.path("settings.sock"), fixed("app.settings"))
        .listen(&world.path("app.sock"), fixed("app.store.good"))
        .start()
        .unwrap();
    let dialog = Arc::new(Dialog {
        answer: Mutex::new(Decision::Deny),
        count: AtomicUsize::new(0),
        last: Mutex::new(None),
    });
    let asked = client(&world, "dialog.sock");
    let endpoint = asked.register("sysdialog").unwrap();
    let answers = Arc::clone(&dialog);
    std::thread::spawn(move || {
        let _open = asked; // (the service is there as long as its connection)
        endpoint.run(|request| {
            let _ = request.respond::<AskPermission>(|ask| {
                *answers.last.lock().unwrap() = Some(ask);
                answers.count.fetch_add(1, Ordering::SeqCst);
                let decision = *answers.answer.lock().unwrap();
                Ok(PermissionReply { decision })
            });
        });
    });
    let launcher = world.open_default();
    std::fs::write(world.path("policy.toml"), POLICY).unwrap();
    let admins = Admins::load(Some(&world.path("policy.toml")));
    let admins = Arc::new(Mutex::new(admins));
    let life = Lifecycle::new();
    let (serves, stops, socket) = (
        Arc::clone(&launcher),
        life.clone(),
        world.path("bus-launcher.sock"),
    );
    let serving = std::thread::spawn(move || service::serve(socket, serves, admins, stops));
    let settings = client(&world, "settings.sock");
    let up = || settings.call(&List {}, Duration::from_secs(1)).is_ok();
    assert!(common::wait_until_ok(up));
    let app = client(&world, "app.sock");
    Setup {
        world,
        dialog,
        launcher,
        settings,
        app,
        life,
        serving,
        broker,
    }
}

const MANIFEST: &str = "[permissions]\nnetwork = \"ask\"\nlocal_network = true\n\
    background = true\nbus = [\"launcher.ask_right\"]\n\
    [form]\nnames = { ar = \"لعبة جيدة\", en = \"Good Game\" }\n";

fn ask(from: &Client, app: Option<&str>, permission: &str) -> Result<AskRightReply, BusError> {
    let ask = AskRight {
        app: app.map(str::to_owned),
        permission: permission.to_owned(),
    };
    from.call(&ask, WAIT)
}

fn code(result: Result<AskRightReply, BusError>) -> ErrorCode {
    match result {
        Err(BusError::Remote(code)) => code,
        other => panic!("{other:?}"),
    }
}

fn granted(launcher: &Launcher, app: &str) -> Vec<String> {
    let declared = launcher.permissions(app).unwrap().declared;
    let granted = declared.into_iter().filter(|p| p.granted);
    granted.map(|p| p.name).collect()
}

const GOOD: &str = "store.good";

/// The app asks for itself.
fn the_app_asks(s: &Setup) {
    // without a window nothing comes to the screen
    let refused = ErrorCode::PermissionDenied;
    assert_eq!(code(ask(&s.app, None, "network")), refused);
    s.launcher.start(GOOD, Role::Ui, None).unwrap();
    wait_state(&s.launcher, GOOD, Role::Ui, &[S::Running]);
    // for another app it cannot ask
    assert_eq!(code(ask(&s.app, Some("store.other"), "network")), refused);
    assert_eq!(s.dialog.asked(), 0);

    // refused: no right, and the same question does not come again
    let no = AskRightReply::default();
    assert_eq!(ask(&s.app, None, "network").unwrap(), no);
    let shown = s.dialog.last();
    assert_eq!(
        (shown.app_id.as_str(), shown.permission),
        (GOOD, Permission::Network)
    );
    assert_eq!(shown.app_name, "لعبة جيدة", "by its name");
    assert_eq!(shown.reason, None);
    s.dialog.says(Decision::AllowAlways);
    assert_eq!(ask(&s.app, None, "network").unwrap(), no);
    assert_eq!(s.dialog.asked(), 1, "the person said no once");
    assert!(granted(&s.launcher, GOOD).is_empty());

    // another right of its own is another question; it holds from the next start on
    let yes = ask(&s.app, Some(GOOD), "network.local").unwrap();
    assert!(yes.granted && yes.next_start, "{yes:?}");
    assert_eq!(s.dialog.last().permission, Permission::LocalNetwork);
    assert_eq!(granted(&s.launcher, GOOD), ["network.local"]);
    // it has it now: no question
    let yes = ask(&s.app, None, "network.local").unwrap();
    assert!(yes.granted && !yes.next_start);
    assert_eq!(s.dialog.asked(), 2);
    // "this time" is no answer the launcher can keep: no right
    s.dialog.says(Decision::AllowOnce);
    assert_eq!(ask(&s.app, None, "background").unwrap(), no);
    // what its manifest does not declare, what no app can have
    let not_declared = ErrorCode::Service(ERROR_NOT_DECLARED);
    assert_eq!(code(ask(&s.app, None, "ui.capture")), not_declared);
    assert_eq!(code(ask(&s.app, None, "root")), not_declared);
    let never = ErrorCode::Service(ERROR_NOT_GRANTABLE);
    assert_eq!(code(ask(&s.app, None, "ui.shell")), never);
    assert_eq!(s.dialog.asked(), 3);
}

/// Settings has the person asked, also for what the app was refused, and takes it back.
fn settings_asks(s: &Setup) {
    s.dialog.says(Decision::Deny);
    let asked = s.dialog.asked();
    assert!(!ask(&s.settings, Some(GOOD), "network").unwrap().granted);
    let reason = s.dialog.last().reason.expect("why it is asked");
    assert_eq!(reason.key, REASON_SETTINGS);
    s.dialog.says(Decision::AllowAlways);
    let yes = ask(&s.settings, Some(GOOD), "network").unwrap();
    assert!(yes.granted && yes.next_start, "the person may try again");
    assert_eq!(s.dialog.asked(), asked + 2);
    assert_eq!(granted(&s.launcher, GOOD), ["network", "network.local"]);

    let take = Revoke {
        app: GOOD.into(),
        permission: "network".into(),
    };
    assert!(!s.settings.call(&take, WAIT).unwrap().granted);
    wait_state(&s.launcher, GOOD, Role::Ui, &[S::Stopped]);
    let yes = ask(&s.settings, Some(GOOD), "network").unwrap();
    assert!(
        yes.granted && !yes.next_start,
        "nothing runs: it simply has it"
    );
    assert!(
        code(ask(&s.settings, None, "network")) == ErrorCode::PermissionDenied,
        "whose?"
    );
}

#[test]
fn a_right_is_given_by_the_persons_answer_and_by_nothing_else() {
    let mut s = setup("ask-right");
    let package = s.world.package(GOOD, "1.0.0", MANIFEST, false);
    s.launcher.install(&package).unwrap();
    assert!(granted(&s.launcher, GOOD).is_empty());
    the_app_asks(&s);
    settings_asks(&s);

    // the next launcher knows it (the devices nearby stand in a file beside the state)
    s.launcher.stop(GOOD, Role::Ui).unwrap();
    s.life.request_stop(StopCause::Request);
    drop(s.broker);
    s.serving.join().unwrap();
    drop((s.launcher, s.settings, s.app));
    let again = s.world.open_default();
    assert_eq!(granted(&again, GOOD), ["network", "network.local"]);
}

/// The devices nearby are a part of the network: a manifest that names them alone is refused.
#[test]
fn the_devices_nearby_need_the_network() {
    let mut world = World::new("ask-lan");
    let launcher = world.open_default();
    let alone = "[permissions]\nlocal_network = true\n";
    let package = world.package("store.lan", "1.0.0", alone, false);
    assert!(launcher.install(&package).is_err());
    let both = "[permissions]\nnetwork = \"ask\"\nlocal_network = true\n";
    let reply = launcher
        .install(&world.package("store.lan", "1.0.0", both, false))
        .unwrap();
    let names: Vec<&str> = reply.declared.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["network", "network.local"]);
}
