//! The folder for received files over the bus (`mesh.inbox`, `mesh.set_inbox`; Settings ›
//! Mesh): the real `ultar-mesh` program on a real bus. Only a folder of the person's areas is
//! taken, it is kept across a new start, and a mesh that keeps received files in a folder of
//! its own (without `--files launcher`) offers no choice.

use std::time::Duration;
use ultar_bus::messages::mesh_received::{Inbox, SetInbox};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.mesh"
register = ["mesh"]
publish = ["mesh.state", "mesh.relay", "mesh.handoff_incoming", "mesh.handoff_progress", "mesh.clipboard", "mesh.received"]
call = ["launcher.list", "launcher.start", "launcher.job_run", "launcher.job_stop"]
subscribe = ["llm.state", "session.state", "account.removed", "mesh.viewing", "settings.changed"]

[[rule]]
identity = "app.settings"
call = ["mesh.*"]
subscribe = ["mesh.relay"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]

[[rule]]
identity = "system.accountd"
publish = ["account.removed"]
"#;

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(10));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

/// The mesh of one device; `launcher`: received files go through the launcher.
fn mesh(world: &World, launcher: bool) -> Daemon {
    let state = world.subdir("state");
    let inbox = world.subdir("inbox");
    let home = world.subdir("home");
    let mut args = vec!["--state", state.to_str().unwrap()];
    args.extend(["--share", home.to_str().unwrap()]);
    args.extend(["--inbox", inbox.to_str().unwrap(), "--name", "pc"]);
    args.extend(["--kind", "desktop", "--port", "0", "--announce", "off"]);
    if launcher {
        args.extend(["--files", "launcher"]);
    }
    world.spawn(env!("CARGO_BIN_EXE_ultar-mesh"), "system.mesh", &args)
}

fn inbox(settings: &Client) -> String {
    call(settings, &Inbox).unwrap().place
}

fn set(settings: &Client, place: &str) -> bool {
    let set = SetInbox {
        place: place.to_owned(),
    };
    call(settings, &set).unwrap().ok
}

#[test]
fn the_person_chooses_a_folder_of_their_areas_and_it_is_kept() {
    let world = World::new("mesh-inbox", POLICY, &["system.mesh", "app.settings"]);
    let settings = world.client("app.settings");
    let mut daemon = mesh(&world, true);
    assert_eq!(inbox(&settings), "", "the downloads until one is chosen");
    let chosen = "files://documents/Vom%20Telefon/";
    assert!(set(&settings, chosen));
    assert_eq!(inbox(&settings), chosen);
    for bad in [
        "files://trash/",
        "files://removable/stick/",
        "files://documents/%2E%2E/",
        "/data/ultar/areas/documents",
        "files://documents/.versteckt/",
    ] {
        assert!(!set(&settings, bad), "{bad}");
    }
    assert_eq!(inbox(&settings), chosen, "a refused place changes nothing");
    // kept across a new start of the service
    daemon.terminate();
    let _daemon = mesh(&world, true);
    assert_eq!(inbox(&settings), chosen);
    // back to the downloads
    assert!(set(&settings, ""));
    assert_eq!(inbox(&settings), "");
}

/// The folder is one of the person's own (OFFEN-PLAN 1.6): the next person neither reads its name
/// nor gets files there, and it is chosen again when its owner comes back.
#[test]
fn the_folder_is_the_one_the_person_in_front_chose() {
    let world = World::new(
        "mesh-inbox-people",
        POLICY,
        &["system.mesh", "app.settings"],
    );
    let settings = world.client("app.settings");
    let _daemon = mesh(&world, true);
    assert_eq!(inbox(&settings), "");
    let (hers, his) = ("files://documents/Hers/", "files://documents/His/");
    assert!(set(&settings, hers), "a device without accounts");
    let is = |wanted: &str| wait_until(WAIT, || inbox(&settings) == wanted);
    world.person_in_front(Some("anna"));
    world.person_in_front(None);
    assert!(is("") && !set(&settings, his), "nobody chooses for nobody");
    world.person_in_front(Some("bert"));
    assert!(wait_until(WAIT, || set(&settings, his)));
    world.person_in_front(Some("anna"));
    assert!(
        is(hers),
        "the first person in front kept what was chosen before"
    );
    let kept = |name: &str| world.dir.join("state/people").join(name).exists();
    assert!(kept("bert"));
    world.accounts_removed(&["bert"]);
    assert!(wait_until(WAIT, || !kept("bert")) && kept("anna"));
}

#[test]
fn a_mesh_with_a_folder_of_its_own_offers_no_choice() {
    let world = World::new("mesh-inbox-own", POLICY, &["system.mesh", "app.settings"]);
    let settings = world.client("app.settings");
    let _daemon = mesh(&world, false);
    let unknown = |e: &BusError| matches!(e, BusError::Remote(ErrorCode::UnknownMethod));
    assert!(call(&settings, &Inbox).is_err_and(|e| unknown(&e)));
    let set = SetInbox {
        place: "files://documents/".into(),
    };
    assert!(call(&settings, &set).is_err_and(|e| unknown(&e)));
}

/// `mesh.relay` (6.3c): the real program says how devices are reached – without
/// `--relay` no relay, and nobody refused – retained for whoever subscribes later.
#[test]
fn the_mesh_says_whether_it_uses_a_relay_and_whom_it_refused() {
    use ultar_bus::messages::mesh::{RelayState, RelayStatus};
    let world = World::new("mesh-relay", POLICY, &["system.mesh", "app.settings"]);
    let settings = world.client("app.settings");
    let _daemon = mesh(&world, true);
    assert_eq!(inbox(&settings), "", "the service answers");
    let status = settings.subscribe::<RelayStatus>().unwrap();
    let got = status.recv_timeout(WAIT).unwrap();
    assert_eq!(got.relay, RelayState::None);
    assert!(got.refused.is_empty());
}
