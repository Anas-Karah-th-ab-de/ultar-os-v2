//! The service's distribution of calls (OFFEN-PLAN 11.17): each method of `foreign` reaches
//! its handler behind the real broker and answers with its own reply – the list, the
//! microphones, an unknown app's removal and changed choices, the Linux area's state –,
//! an unknown method is `UnknownMethod`, a payload that is not the method's is `BadPayload`,
//! and a caller the policy does not let in never reaches the service. Without root and
//! without a kernel: no installation is started here (that is `foreign-app-kern.sh`).

use serde::{Deserialize, Serialize};
use ultar_bus::messages::foreign::{
    ForeignApp, List, ListReply, Microphones, Outcome, Remove, RuntimeState, SERVICE,
};
use ultar_bus::{BusError, Call, Client, ErrorCode, Message};
use ultar_foreign::state::{ApkFacts, AppRecord, State};
use ultar_svckit::testkit::{wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.foreign"
register = ["foreign"]
publish = ["foreign.progress", "foreign.changed"]
subscribe = ["session.state", "account.removed"]

[[rule]]
identity = "app.settings"
call = ["foreign.*"]

[[rule]]
identity = "app.viewer"
call = ["foreign.list"]
"#;

/// A method the service does not have.
#[derive(Serialize, Deserialize, Default, Debug)]
struct Bogus {}
impl Message for Bogus {
    const VERSION: u16 = 1;
}
impl Call for Bogus {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "bogus";
    type Reply = ();
}

/// `remove` with a payload that is not a `Remove` (one byte: no string, no flag).
#[derive(Serialize, Deserialize, Default, Debug)]
struct NotARemove {
    byte: u8,
}
impl Message for NotARemove {
    const VERSION: u16 = 1;
}
impl Call for NotARemove {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "remove";
    type Reply = ();
}

fn record(id: &str, name: &str) -> AppRecord {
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
        network: false,
        lan: false,
        folders: Vec::new(),
        microphone: false,
        apk: ApkFacts::default(),
    }
}

fn list(c: &Client) -> Result<ListReply, BusError> {
    c.call(&List {}, WAIT)
}

/// The real service with one kept app; returns it running (killed when dropped).
fn start(world: &World) -> ultar_svckit::testkit::Daemon {
    let root = world.subdir("root");
    State {
        apps: vec![record("foreign.apk-game", "Game")],
        ..State::default()
    }
    .save(&root.join("state.toml"))
    .unwrap();
    let sources = world.subdir("sources");
    world.spawn(
        env!("CARGO_BIN_EXE_ultar-foreign"),
        "system.foreign",
        &[
            "--root",
            root.to_str().unwrap(),
            "--sources",
            sources.to_str().unwrap(),
        ],
    )
}

#[test]
fn every_method_reaches_its_handler_and_the_rest_is_refused() {
    let world = World::new(
        "foreign-dispatch",
        POLICY,
        &["system.foreign", "app.settings", "app.viewer"],
    );
    let _service = start(&world);
    let settings = world.client("app.settings");
    assert!(
        wait_until(WAIT, || list(&settings).is_ok()),
        "the service is up"
    );
    // list: the kept app, by id
    let apps: Vec<ForeignApp> = list(&settings).unwrap().apps;
    assert_eq!(
        apps.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["foreign.apk-game"]
    );
    // microphones: nobody was allowed one
    assert!(settings
        .call(&Microphones {}, WAIT)
        .unwrap()
        .apps
        .is_empty());
    // remove: an id the service does not know changes nothing
    let unknown = Remove {
        id: "foreign.apk-none".into(),
        keep_data: false,
    };
    assert_eq!(
        settings.call(&unknown, WAIT).unwrap().outcome,
        Outcome::Unknown
    );
    assert_eq!(list(&settings).unwrap().apps.len(), 1, "nothing went");
    // runtime_state answers (no Linux area here)
    settings.call(&RuntimeState {}, WAIT).unwrap();
    // an unknown method and a payload that is not the method's
    assert!(matches!(
        settings.call(&Bogus {}, WAIT),
        Err(BusError::Remote(ErrorCode::UnknownMethod))
    ));
    assert!(matches!(
        settings.call(&NotARemove { byte: 7 }, WAIT),
        Err(BusError::Remote(ErrorCode::BadPayload))
    ));
    assert_eq!(list(&settings).unwrap().apps.len(), 1, "still nothing went");
    // counter-check: the broker keeps a caller out whom the policy does not let in
    let viewer = world.client("app.viewer");
    assert!(list(&viewer).is_ok());
    assert!(matches!(
        viewer.call(&unknown, WAIT),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
}
