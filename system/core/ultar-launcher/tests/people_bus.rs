//! Who may say whose files are in place, over the bus (OFFEN-PLAN 1.6): the session service
//! alone; files are handed to nobody while nobody is in front; what happens once for a person
//! who signed in waits for that person's files and settings.

mod common;

use common::World;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::account_local::RemoveData;
use ultar_bus::messages::launcher::{
    CacheItems, PersonEnd, PersonFront, PersonNone, PersonOutcome as P, PersonRemove, PersonWanted,
    PlaceAreas, ShareList, Start, ERROR_NOBODY,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{Changed, Get, GetReply, PersonValues, SettingValue};
use ultar_bus::{
    Broker, BusError, Call, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_launcher::service::{self, Admins};
use ultar_launcher::{follow, Launcher};
use ultar_service::{Lifecycle, StopCause};

/// (`system.shell` names the calls, as a policy line gone wrong would: without the pseudo
/// methods it still gets nowhere.)
const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
publish = ["launcher.person_wanted"]
call = ["settings.get"]
subscribe = ["settings.changed", "settings.person", "session.state", "account.users"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]
subscribe = ["launcher.person_wanted"]
call = ["launcher.person_front", "launcher.person_end", "launcher.session"]

[[rule]]
identity = "system.accountd"
call = ["launcher.person_remove", "launcher.people"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]
publish = ["settings.changed", "settings.person"]

[[rule]]
identity = "system.shell"
call = [
    "launcher.person_front", "launcher.person_end", "launcher.person_none",
    "launcher.person_remove", "launcher.start",
]

[[rule]]
identity = "system.admin"
call = ["launcher.*"]
"#;

const NAMES: [&str; 6] = [
    "launcher",
    "sessiond",
    "accountd",
    "settingsd",
    "shell",
    "admin",
];

struct Rig {
    world: World,
    launcher: Arc<Launcher>,
    life: Lifecycle,
    threads: Vec<std::thread::JoinHandle<()>>,
    broker: Option<Broker>,
}

impl Rig {
    fn new(tag: &str) -> Self {
        let mut world = World::new(tag);
        let mut broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap());
        for name in NAMES {
            let identity = Identity::new(&format!("system.{name}")).unwrap();
            let socket = world.path(&format!("{name}.sock"));
            broker = broker.listen(&socket, Arc::new(FixedIdentity::new(identity)));
        }
        let broker = Some(broker.start().unwrap());
        let d = world.dir.display();
        let config = format!(
            "{}areas_root = \"{d}/areas\"\npeople_root = \"{d}/people\"\n",
            world.config_text(&["ids", "cell", "groups", "net"], None)
        );
        let launcher = world.open(&config);
        std::fs::write(world.path("policy.toml"), POLICY).unwrap();
        Self {
            world,
            launcher,
            life: Lifecycle::new(),
            threads: Vec::new(),
            broker,
        }
    }

    fn client(&self, name: &str) -> Client {
        let socket = self.world.path(&format!("{name}.sock"));
        Client::connect(&socket, ClientOptions::named("people-test")).unwrap()
    }

    /// The launcher joins the bus.
    fn serve(&mut self) {
        let policy = self.world.path("policy.toml");
        let admins = Arc::new(Mutex::new(Admins::load(Some(&policy))));
        let socket = self.world.path("launcher.sock");
        let (launcher, life) = (Arc::clone(&self.launcher), self.life.clone());
        let at = socket.clone();
        let serve = move || service::serve(at, launcher, admins, life);
        self.threads.push(std::thread::spawn(serve));
        let (launcher, life) = (Arc::clone(&self.launcher), self.life.clone());
        let follow = move || follow::serve(socket, launcher, life);
        self.threads.push(std::thread::spawn(follow));
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.life.request_stop(StopCause::Request);
        drop(self.broker.take());
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn front(user: &str, uid: u32) -> PersonFront {
    PersonFront {
        user: user.into(),
        uid: Some(uid),
        owner: Some(1000),
    }
}

fn viewer() -> Start {
    Start {
        app: "viewer".into(),
        role: ultar_bus::messages::launcher::Role::Ui,
        activation_token: None,
        uri: None,
        new_window: false,
    }
}

fn refused<C: Call>(client: &Client, call: &C) -> Option<ErrorCode> {
    match client.call(call, common::WAIT) {
        Err(BusError::Remote(code)) => Some(code),
        _ => None,
    }
}

#[test]
fn only_the_session_service_puts_a_person_in_front() {
    let mut rig = Rig::new("people-bus");
    let sessiond = rig.client("sessiond");
    let wanted = sessiond.subscribe::<PersonWanted>().unwrap();
    rig.serve();
    // the launcher came on the bus and asks who is in front
    wanted.recv_timeout(common::WAIT).unwrap();
    let remove = PersonRemove {
        uid: 1002,
        name: "Leila".into(),
        data: RemoveData::Delete,
        heir: None,
    };
    let denied = Some(ErrorCode::PermissionDenied);
    for other in ["shell", "accountd"] {
        let other = rig.client(other);
        assert_eq!(refused(&other, &front("leila", 1002)), denied);
        assert_eq!(refused(&other, &PersonEnd {}), denied);
        assert_eq!(refused(&other, &PersonNone {}), denied);
    }
    for other in ["shell", "sessiond"] {
        assert_eq!(refused(&rig.client(other), &remove), denied, "{other}");
    }
    let done = |user: &str, uid: u32| sessiond.call(&front(user, uid), common::WAIT).unwrap();
    assert_eq!(done("anas", 1000).outcome, P::Done);
    let admin = rig.client("admin");
    assert!(admin.call(&ShareList {}, common::WAIT).is_ok());
    // nobody in front: no app, no file, no name of one – for nobody
    sessiond.call(&PersonEnd {}, common::WAIT).unwrap();
    let nobody = Some(ErrorCode::Service(ERROR_NOBODY));
    assert_eq!(refused(&admin, &ShareList {}), nobody);
    assert_eq!(refused(&admin, &PlaceAreas {}), nobody);
    assert_eq!(refused(&admin, &CacheItems {}), nobody);
    let start = viewer();
    let package = rig.world.package("viewer", "1.0.0", "", true);
    rig.launcher.install(&package).unwrap();
    assert_eq!(refused(&rig.client("shell"), &start), nobody);
    assert_eq!(done("leila", 1002).outcome, P::Done);
    assert!(rig.client("shell").call(&start, common::WAIT).is_ok());
    let reply = rig.client("accountd").call(&remove, common::WAIT).unwrap();
    assert_eq!(reply.outcome, P::InFront);
}

/// Found on the device (25.12.2026): at the sign-in screen of a new installation `ulaunch start`
/// opened apps. Nobody signed in: none starts, whoever asks – root at the command line too.
#[test]
fn whoever_asks_no_app_starts_before_the_first_sign_in() {
    let mut rig = Rig::new("people-first");
    let package = rig.world.package("viewer", "1.0.0", "", true);
    rig.launcher.install(&package).unwrap();
    rig.serve();
    let nobody = Some(ErrorCode::Service(ERROR_NOBODY));
    for who in ["shell", "admin"] {
        let client = rig.client(who);
        let told = || refused(&client, &viewer()) == nobody;
        assert!(common::wait_until_ok(told), "{who}");
    }
    let sessiond = rig.client("sessiond");
    let came = sessiond.call(&front("anas", 1000), common::WAIT).unwrap();
    assert_eq!(came.outcome, P::Done);
    assert!(rig.client("admin").call(&viewer(), common::WAIT).is_ok());
}

fn list(apps: &[&str]) -> SettingValue {
    SettingValue::List(apps.iter().map(|a| (*a).to_owned()).collect())
}

/// The settings service as it is while the first person is in front.
fn settings(rig: &Rig) -> Client {
    let client = rig.client("settingsd");
    let endpoint = client.register("settings").unwrap();
    std::thread::spawn(move || {
        while let Ok(request) = endpoint.recv() {
            let _ = request.respond::<Get>(|get| {
                let value = (get.key == "apps.autostart").then(|| list(&["good"]));
                Ok(GetReply { value })
            });
        }
    });
    client
}

fn runs(rig: &Rig, app: &str) -> bool {
    let apps = rig.launcher.list();
    apps.iter().any(|a| a.app == app && !a.instances.is_empty())
}

/// The session service says who is in front.
fn session_of(sessiond: &Client, user: Option<&str>) {
    let state = SessionState {
        user: user.map(str::to_owned),
        signed_in: user.into_iter().map(str::to_owned).collect(),
    };
    sessiond.publish(&state).unwrap();
}

/// Found in a VM with the device's package (25.12.2026): on a busy start the settings service
/// came up after the launcher had asked it once. What it should have learned stayed at the
/// schema's default until the next change: apps in Arabic on a German device, no autostart.
#[test]
fn a_settings_service_that_comes_up_later_is_asked_again() {
    let mut rig = Rig::new("people-late");
    let package = rig.world.package("good", "1.0.0", "", true);
    rig.launcher.install(&package).unwrap();
    rig.serve();
    let sessiond = rig.client("sessiond");
    assert_eq!(rig.launcher.person_front(&front("anas", 1000)), P::Done);
    session_of(&sessiond, Some("anas"));
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!runs(&rig, "good"), "nobody named it yet");
    let settingsd = settings(&rig);
    let user = Some("anas".to_owned());
    settingsd.publish(&PersonValues { user }).unwrap();
    assert!(common::wait_until_ok(|| runs(&rig, "good")));
}

#[test]
fn the_autostart_waits_for_the_persons_own_list() {
    let mut rig = Rig::new("people-auto");
    for app in ["good", "other"] {
        let package = rig.world.package(app, "1.0.0", "", true);
        rig.launcher.install(&package).unwrap();
    }
    let (sessiond, settingsd) = (rig.client("sessiond"), settings(&rig));
    let session = |user: Option<&str>| session_of(&sessiond, user);
    let values = |user: &str| {
        let user = Some(user.to_owned());
        settingsd.publish(&PersonValues { user }).unwrap();
    };
    rig.serve();
    assert_eq!(rig.launcher.person_front(&front("anas", 1000)), P::Done);
    session(Some("anas"));
    values("anas");
    assert!(
        common::wait_until_ok(|| runs(&rig, "good")),
        "his app starts"
    );
    // she signs in; the settings service is not that far yet: his list is still in effect
    session(None);
    assert_eq!(rig.launcher.person_front(&front("leila", 1002)), P::Done);
    session(Some("leila"));
    std::thread::sleep(Duration::from_secs(1));
    assert!(!runs(&rig, "good"), "his list in her session");
    let key = "apps.autostart".to_owned();
    let value = list(&["other"]);
    settingsd.publish(&Changed { key, value }).unwrap();
    values("leila");
    assert!(
        common::wait_until_ok(|| runs(&rig, "other")),
        "her app starts"
    );
    assert!(!runs(&rig, "good"));
}
