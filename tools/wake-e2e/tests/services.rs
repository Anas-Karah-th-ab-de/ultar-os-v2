//! Every service that was changed to run only when it is needed: it rests, what its shipped
//! file names wakes it, and it stays while somebody needs it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{World, QUIET, WAIT};
use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::bluetooth::{BluetoothState, BtOutcome, Devices};
use ultar_bus::messages::media::{MediaOutcome, MediaState, PlayPause, Release, Update};
use ultar_bus::messages::mesh::{
    Activity, DeviceKind, MeshState, Peer, Right, SetActivity, SetEnabled,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::volumes::{Usage, VolumesState};
use ultar_bus::{Client, Topic, TypedSubscription};
use ultar_svckit::testkit::{free_port, wait_until};

/// The mesh with one paired device that has `rights` here.
fn mesh(enabled: bool, rights: &[Right]) -> MeshState {
    let peer = Peer {
        id: "abc".into(),
        name: "Telefon".into(),
        kind: DeviceKind::Phone,
        capabilities: Vec::new(),
        paired: true,
        reachable: true,
        rights: rights.to_vec(),
    };
    MeshState {
        enabled,
        id: "own".into(),
        name: "Rechner".into(),
        peers: vec![peer],
    }
}

/// The value of the retained topic now.
fn said<T: Topic>(client: &Client) -> T {
    let topic = client.subscribe::<T>().unwrap();
    topic.recv_timeout(WAIT).unwrap()
}

#[test]
fn the_media_service_runs_for_a_player_and_for_a_device_that_may_play_here() {
    let others = ["app.files", "system.shell", "system.mesh"];
    let mut world = World::new("mediad", "system.mediad", &others);
    let bus = world.socket("system.mediad");
    let rules = format!(
        "{}/../../rootfs/etc/ultar/bus-policy.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    let args = [
        "--bus",
        &bus,
        "--policy",
        &rules,
        "--there-sink",
        "/nonexistent",
    ];
    world.start("ultar-mediad", &args);
    let (player, shell) = (world.client("app.files"), world.client("system.shell"));
    let mesh_service = world.client("system.mesh");
    world.memory(world.started(1));
    world.rests(1);
    // what it said is still there while it sleeps
    assert_eq!(said::<MediaState>(&shell), MediaState::default());
    // a player reports: woken by the call, which it answers, and there while the player holds on
    let update = Update {
        title: "Lied".into(),
        artist: "Umm".into(),
        playing: true,
        can_next: false,
        can_previous: false,
    };
    let reply = player.call(&update, WAIT).unwrap();
    assert_eq!(reply.outcome, MediaOutcome::Done);
    world.started(2);
    world.woken_by("by=app.files service=media");
    world.stays(2);
    player.call(&Release {}, WAIT).unwrap();
    world.rests(2);
    // the mesh: nobody may play here, nothing to stay for; then a device got the right
    mesh_service.publish(&mesh(true, &[])).unwrap();
    world.started(3);
    world.woken_by("by=system.mesh service=topic:mesh.state");
    world.rests(3);
    mesh_service.publish(&mesh(true, &[Right::Call])).unwrap();
    world.started(4);
    world.stays(4);
    mesh_service.publish(&mesh(false, &[Right::Call])).unwrap();
    world.rests(4);
    // the same said again is no news and wakes nobody
    mesh_service.publish(&mesh(false, &[Right::Call])).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(world.lines("start").len(), 4);
}

/// The hardest moment is the one in which the service leaves: calls that come just then, one
/// after the other, are all answered – by the run that leaves or by the next one.
#[test]
fn a_call_in_the_moment_a_service_leaves_is_answered() {
    let mut world = World::new("btd", "system.btd", &["app.settings"]);
    let (bus, state, root) = (
        world.socket("system.btd"),
        world.at("state"),
        world.at("root"),
    );
    world.start(
        "ultar-btd",
        &["--bus", &bus, "--state", &state, "--root", &root],
    );
    let page = world.client("app.settings");
    world.started(1);
    page.call(&Devices {}, WAIT).unwrap();
    for ms in [0, 1, 3, 10, 40, 149, 151, 160, 200] {
        std::thread::sleep(Duration::from_secs(QUIET) + Duration::from_millis(ms));
        let reply = page.call(&Devices {}, WAIT);
        assert!(reply.is_ok(), "{ms}: {reply:?} {:#?}", world.journal());
    }
    let ends = world.lines("exit");
    assert!(!ends.is_empty(), "no call came late enough to find it gone");
    assert!(ends.iter().all(|l| l.ends_with(" at rest")), "{ends:#?}");
}

#[test]
fn the_screen_service_runs_only_for_a_device_that_may_look() {
    let mut world = World::new("screend", "system.screend", &["system.mesh"]);
    let bus = world.socket("system.screend");
    let screen = world.at("no-compositor.sock");
    world.start("ultar-screend", &["--bus", &bus, "--compositor", &screen]);
    let mesh_service = world.client("system.mesh");
    std::thread::sleep(Duration::from_secs(1));
    assert!(
        world.lines("start").is_empty(),
        "it does not start with the system"
    );
    mesh_service
        .publish(&mesh(true, &[Right::Files, Right::View]))
        .unwrap();
    world.memory(world.started(1));
    world.rests(1);
    mesh_service
        .publish(&mesh(true, &[Right::Control]))
        .unwrap();
    world.started(2);
    world.stays(2);
    mesh_service.publish(&mesh(true, &[])).unwrap();
    world.rests(2);
}

#[test]
fn bluetooth_runs_for_a_controller() {
    let mut world = World::new("btd", "system.btd", &["app.settings", "system.shell"]);
    let (bus, state, root) = (
        world.socket("system.btd"),
        world.at("state"),
        world.at("root"),
    );
    world.start(
        "ultar-btd",
        &["--bus", &bus, "--state", &state, "--root", &root],
    );
    let page = world.client("app.settings");
    world.memory(world.started(1));
    world.rests(1);
    // the page opens: answered, and nothing here to stay for
    let reply = page.call(&Devices {}, WAIT).unwrap();
    assert_eq!(reply.outcome, BtOutcome::NoDevice);
    world.started(2);
    world.woken_by("by=app.settings service=bluetooth");
    assert!(!said::<BluetoothState>(&world.client("system.shell")).present);
    world.rests(2);
    // a controller is put in (its node; what it answers does not matter here)
    let nodes = world.dir.join("root/dev/ultar");
    std::fs::create_dir_all(&nodes).unwrap();
    std::fs::write(nodes.join("hci1"), b"").unwrap();
    world.started(3);
    world.woken_by("by=path path=");
    world.stays(3);
    std::fs::remove_file(nodes.join("hci1")).unwrap();
    world.rests(3);
}

/// A settings service in which `storage.low_space_percent` is `limit`.
fn storage_settings(world: &World, limit: i64) -> Client {
    use ultar_bus::messages::settings::{Get, GetReply, SettingValue};
    let client = world.client("system.settingsd");
    let asked = client.register("settings").unwrap();
    std::thread::spawn(move || {
        while let Ok(request) = asked.recv() {
            let _ = request.respond::<Get>(|get| {
                let limits = get.key == "storage.low_space_percent";
                let value = limits.then_some(SettingValue::Integer(limit));
                Ok(GetReply { value })
            });
        }
    });
    client
}

/// The Ultar kernel's mounts below `/media`: `(name, type, writable)`.
fn mounts(root: &Path, list: &[(&str, &str, bool)]) {
    let media = root.join("media");
    let _ = std::fs::remove_dir_all(&media);
    std::fs::create_dir_all(root.join("proc")).unwrap();
    let mut table = String::new();
    for (name, kind, writable) in list {
        std::fs::create_dir_all(media.join(name)).unwrap();
        let mode = if *writable { "rw" } else { "ro" };
        table.push_str(&format!("ultar /media/{name} {kind} {mode} 0 0\n"));
    }
    std::fs::write(root.join("proc/mounts"), table).unwrap();
}

/// Somebody signs in (while the client lives).
fn amal_signs_in(world: &World) -> Client {
    let sessions = world.client("system.sessiond");
    let session = SessionState {
        user: Some("amal".into()),
        signed_in: vec!["amal".into()],
    };
    sessions.publish(&session).unwrap();
    sessions
}

/// Waits until the drives shown are those of `list` (their names, whether they can be pulled out).
fn shown(states: &TypedSubscription<VolumesState>, list: &[(&str, bool)]) {
    let list: Vec<_> = list.iter().map(|(n, p)| ((*n).to_owned(), *p)).collect();
    let mut last = Vec::new();
    let end = std::time::Instant::now() + WAIT;
    while last != list && std::time::Instant::now() < end {
        if let Ok(state) = states.recv_timeout(Duration::from_millis(200)) {
            let shown = state.mounted.iter().map(|m| (m.name.clone(), m.plugged));
            last = shown.collect();
        }
    }
    assert_eq!(last, list);
}

#[test]
fn the_drive_service_runs_while_a_drive_can_be_pulled_out() {
    let others = [
        "system.sessiond",
        "system.shell",
        "app.tasks",
        "system.settingsd",
    ];
    let mut world = World::new("volumed", "system.volumed", &others);
    let _settings = storage_settings(&world, 0);
    let root = world.dir.join("root");
    let disk = ("nvme0-2048", "ntfs", false);
    mounts(&root, &[disk]);
    let bus = world.socket("system.volumed");
    let (root_text, media, run) = (world.at("root"), world.at("own-media"), world.at("run"));
    let args = [
        "--bus",
        &bus,
        "--media",
        &media,
        "--root",
        &root_text,
        "--run-dir",
        &run,
    ];
    world.start("ultar-volumed", &args);
    let shell = world.client("system.shell");
    // a disk of another system beside this one is no reason to stay
    world.memory(world.started(1));
    world.rests(1);
    // somebody signs in: the disk is shown to them
    let _sessions = amal_signs_in(&world);
    let states = shell.subscribe::<VolumesState>().unwrap();
    let shows = |list: &[(&str, bool)]| shown(&states, list);
    shows(&[("nvme0-2048", false)]);
    let count = world.lines("start").len();
    assert!(count >= 2, "{:#?}", world.journal());
    // a stick is put in while it sleeps (or just before): it is a new one, and it is watched
    wait_until(WAIT, || {
        world.lines("exit").len() == world.lines("start").len()
    });
    mounts(&root, &[disk, ("usb0-0", "vfat", true)]);
    shows(&[("nvme0-2048", false), ("usb0-0", true)]);
    world.woken_by("by=path path=");
    let running = world.lines("start").len();
    std::thread::sleep(Duration::from_secs(2 * QUIET + 2));
    assert_eq!(world.lines("start").len(), running);
    let ended = world.lines("exit").len();
    assert_eq!(ended, running - 1, "{:#?}", world.journal());
    // pulled out: seen at once, and then nothing is left to watch
    mounts(&root, &[disk]);
    shows(&[("nvme0-2048", false)]);
    assert!(wait_until(WAIT, || world.lines("exit").len() == running));
    // how full the disk is: asked by a page
    let page = world.client("app.tasks");
    assert!(!page.call(&Usage {}, WAIT).unwrap().places.is_empty());
    let ends = world.lines("exit");
    assert!(ends.iter().all(|l| l.ends_with(" at rest")), "{ends:#?}");
}

/// Without a settings service it asked every two seconds, for ever, and never went to rest.
#[test]
fn the_drive_service_rests_where_nobody_answers_for_the_settings() {
    let mut world = World::new("volumed", "system.volumed", &["system.shell"]);
    let root = world.dir.join("root");
    mounts(&root, &[]);
    let bus = world.socket("system.volumed");
    let (root, media, run) = (world.at("root"), world.at("own-media"), world.at("run"));
    #[rustfmt::skip]
    let args = ["--bus", &bus, "--media", &media, "--root", &root, "--run-dir", &run];
    world.start("ultar-volumed", &args);
    world.started(1);
    world.rests(1);
}

#[test]
fn the_mesh_runs_while_it_is_on() {
    let others = ["app.files", "system.shell"];
    let mut world = World::new("mesh", "system.mesh", &others);
    let bus = world.socket("system.mesh");
    let port = free_port().to_string();
    let (state, inbox) = (world.at("state"), world.at("inbox"));
    let said_open = world.at("run/activities");
    #[rustfmt::skip]
    let args = ["--bus", &bus, "--state", &state, "--inbox", &inbox, "--port", &port,
        "--announce", "off", "--files", "launcher", "--activities", &said_open];
    world.start("ultar-mesh", &args);
    let (app, shell) = (world.client("app.files"), world.client("system.shell"));
    world.memory(world.started(1));
    world.rests(1);
    assert!(!said::<MeshState>(&shell).enabled);
    // an app says what is open in it: it does not wait for the service, and it is kept
    let activity = Activity {
        app: "org.ultar.files".into(),
        title: "Bilder".into(),
        uri: Some("files:pictures".into()),
        file: None,
    };
    let (activity, window) = (Some(activity), Some(1));
    app.tell(&SetActivity { activity, window }).unwrap();
    world.started(2);
    world.woken_by("by=app.files service=mesh");
    world.rests(2);
    let kept = std::fs::metadata(&said_open).unwrap();
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(kept.permissions().mode() & 0o777, 0o600);
    // switched on: the other devices reach it, for as long as it is on
    let reach = || {
        let to = format!("127.0.0.1:{port}").parse().unwrap();
        std::net::TcpStream::connect_timeout(&to, Duration::from_secs(2)).is_ok()
    };
    assert!(!reach());
    assert!(shell.call(&SetEnabled { enabled: true }, WAIT).unwrap().ok);
    world.started(3);
    assert!(!Path::new(&said_open).exists(), "taken over");
    world.stays(3);
    assert!(reach());
    assert!(shell.call(&SetEnabled { enabled: false }, WAIT).unwrap().ok);
    world.rests(3);
    assert!(!reach() && Path::new(&said_open).exists());
}

#[test]
fn buttons_without_a_player_wake_the_media_service_for_their_answer() {
    let mut world = World::new("mediad", "system.mediad", &["system.shell"]);
    let bus = world.socket("system.mediad");
    let rules = format!(
        "{}/../../rootfs/etc/ultar/bus-policy.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    world.start("ultar-mediad", &["--bus", &bus, "--policy", &rules]);
    world.started(1);
    world.rests(1);
    let shell = world.client("system.shell");
    let reply = shell.call(&PlayPause {}, WAIT).unwrap();
    assert_eq!(reply.outcome, MediaOutcome::NoPlayer);
    world.started(2);
}

/// The clock wakes the drive service to look whether the disk runs full, and it warns once –
/// not once per run.
#[test]
fn the_clock_wakes_the_drive_service_and_the_warning_is_given_once() {
    use ultar_bus::messages::notify::{Post, PostReply};
    let others = ["system.notifyd", "system.settingsd"];
    let mut world = World::new("volumed", "system.volumed", &others);
    world.clock = "10s";
    // the disk is almost full: a tenth of it is free, the person set the limit to 30 percent
    let _settings = storage_settings(&world, 30);
    let notes = world.client("system.notifyd");
    let posted = notes.register("notify").unwrap();
    let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = count.clone();
    std::thread::spawn(move || {
        while let Ok(request) = posted.recv() {
            let _ = request.respond::<Post>(|_| {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(PostReply { id: 1 })
            });
        }
    });
    let bus = world.socket("system.volumed");
    let (root, media, run) = (world.at("root"), world.at("own-media"), world.at("run"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(Path::new(&root).join(".space"), "64000000000 6400000000").unwrap();
    let args = [
        "--bus",
        &bus,
        "--media",
        &media,
        "--root",
        &root,
        "--run-dir",
        &run,
    ];
    world.start("ultar-volumed", &args);
    let by_clock = || {
        let wakes = world.lines("wake");
        wakes
            .iter()
            .filter(|l| l.contains("by=timer every=10s"))
            .count()
    };
    assert!(
        wait_until(WAIT * 2, || by_clock() >= 3),
        "{:#?}",
        world.journal()
    );
    assert!(world.lines("start").len() >= 3, "{:#?}", world.journal());
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
}
