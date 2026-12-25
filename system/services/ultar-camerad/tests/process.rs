//! The real `ultar-camerad` with a real broker and real sockets: an app from another
//! system gets the camera's pictures only while the person allows it, the service stays
//! while somebody watches and leaves when nobody needs it. The camera is a pipe the test
//! writes pictures into (no real camera here), the launcher and the service for apps from
//! other systems are stand-ins.

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::camera::{Apps, Forget, Prepare};
use ultar_bus::messages::foreign::{Cameras, CamerasReply, Changed};
use ultar_bus::messages::launcher::{AppStatus, List, ListReply};
use ultar_bus::messages::sensor::CameraUse;
use ultar_bus::Client;
use ultar_camerad::proto::{self, Item, Mode, Status};
use ultar_svckit::testkit::{is_root, wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.camerad"
register = ["camera"]
subscribe = ["foreign.changed", "settings.changed", "session.state", "account.removed"]
call = ["launcher.list", "foreign.cameras"]
publish = ["sensor.camera"]

[[rule]]
identity = "system.shell"
subscribe = ["sensor.camera"]

[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.foreign"
register = ["foreign"]
publish = ["foreign.changed"]
call = ["camera.prepare"]
"#;

const APP: &str = "foreign.apk-scan";
const PICTURE: [u8; 9] = [0xFF, 0xD8, 0xFF, 0xC4, 0x00, 0x03, 0x2A, 0xFF, 0xD9];

/// The service as a child that ends with the test, also when the test fails ([`Daemon`]).
fn start(world: &World, socket: &Path, node: &Path) -> Daemon {
    let token = world.subdir("t").join("camerad.token");
    std::fs::write(&token, "system.camerad").unwrap();
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ultar-camerad"));
    cmd.arg("--bus")
        .arg(&world.socket)
        .arg("--token-file")
        .arg(&token)
        .arg("--socket")
        .arg(socket)
        .arg("--device")
        .arg(node)
        .env("ULTAR_IDLE_STOP", "5")
        .stdin(Stdio::null());
    if is_root() {
        cmd.arg("--allow-root");
    }
    Daemon(cmd.spawn().unwrap())
}

/// The stand-ins: the launcher knows the test's user as the app, the service for apps
/// from other systems names the apps in `allowed`.
fn stand_ins(world: &World, allowed: &Arc<Mutex<Vec<String>>>) {
    let uid = ultar_service::effective_uid();
    world.serve("system.launcher", "launcher", move |request| {
        let _ = request.respond::<List>(|_| {
            Ok(ListReply {
                apps: vec![AppStatus {
                    app: APP.into(),
                    uid,
                    profile: "app.foreign".into(),
                    version: "1".into(),
                    instances: Vec::new(),
                    size_bytes: None,
                }],
            })
        });
    });
    let allowed = allowed.clone();
    world.serve("system.foreign", "foreign", move |request| {
        let _ = request.respond::<Cameras>(|_| {
            Ok(CamerasReply {
                apps: allowed.lock().unwrap().clone(),
            })
        });
    });
}

/// What the shell hears on `sensor.camera`.
struct Marks {
    _shell: ultar_bus::Client,
    sub: ultar_bus::TypedSubscription<CameraUse>,
    latest: Option<CameraUse>,
}

impl Marks {
    fn new(world: &World) -> Marks {
        let shell = world.client("system.shell");
        let sub = shell.subscribe::<CameraUse>().unwrap();
        Marks {
            _shell: shell,
            sub,
            latest: None,
        }
    }

    /// Waits until the last report names exactly `expected`.
    fn wait(&mut self, expected: &[&str]) {
        let seen = wait_until(WAIT, || {
            while let Ok(Some(m)) = self.sub.try_recv() {
                self.latest = Some(m);
            }
            self.latest.as_ref().is_some_and(|m| m.apps == expected)
        });
        assert!(seen, "{expected:?}");
    }
}

fn connect(socket: &Path) -> (UnixStream, Status) {
    let mut stream = UnixStream::connect(socket).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    let status = proto::greet(&mut stream, Mode::Small).unwrap().status;
    (stream, status)
}

/// The identities of the test's world.
const IDS: [&str; 4] = [
    "system.camerad",
    "system.launcher",
    "system.foreign",
    "system.shell",
];

/// The service's socket path and the camera (a pipe the test writes pictures into).
fn camera_files(world: &World) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = world.subdir("camera");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (socket, node) = (dir.join(proto::SOCKET), world.dir.join("node"));
    let made = Command::new("mkfifo").arg(&node).status().unwrap();
    assert!(made.success());
    (socket, node)
}

/// The service's answer to `Prepare`, asked until it answers: the socket can be there before
/// the service registered on the bus.
fn prepare_when_registered(
    client: &ultar_bus::Client,
) -> ultar_bus::messages::camera::PrepareReply {
    let mut prepared = None;
    assert!(wait_until(WAIT, || {
        prepared = client.call(&Prepare {}, WAIT).ok();
        prepared.is_some()
    }));
    prepared.unwrap()
}

#[test]
fn pictures_only_while_the_person_allows_and_the_service_only_while_needed() {
    let world = World::new("camerad", POLICY, &IDS);
    let (socket, node) = camera_files(&world);
    let allowed: Arc<Mutex<Vec<String>>> = Arc::default();
    stand_ins(&world, &allowed);
    let mut service = start(&world, &socket, &node);
    assert!(wait_until(WAIT, || socket.exists()));
    let foreign = world.client("system.foreign");
    assert!(prepare_when_registered(&foreign).present);
    // the shell's green mark (S23): who gets the pictures, from the service that hands
    // them out
    let mut mark = Marks::new(&world);

    // not allowed: no pictures
    let (_, status) = connect(&socket);
    assert_eq!(status, Status::Denied);

    // allowed: the pictures of the camera
    allowed.lock().unwrap().push(APP.into());
    let (mut stream, status) = connect(&socket);
    assert_eq!(status, Status::Ok);
    let mut camera = std::fs::OpenOptions::new().write(true).open(&node).unwrap();
    camera.write_all(&PICTURE).unwrap();
    assert_eq!(
        proto::next(&mut stream).unwrap(),
        Item::Picture(PICTURE.to_vec())
    );
    mark.wait(&[APP]);

    // longer than its quiet time: it stays while somebody watches
    std::thread::sleep(Duration::from_secs(7));
    assert!(
        service.0.try_wait().unwrap().is_none(),
        "left a watcher alone"
    );
    camera.write_all(&PICTURE).unwrap();
    assert_eq!(
        proto::next(&mut stream).unwrap(),
        Item::Picture(PICTURE.to_vec())
    );

    // the person takes the camera back: the stream ends
    allowed.lock().unwrap().clear();
    foreign.publish(&Changed {}).unwrap();
    assert_eq!(proto::next(&mut stream).unwrap(), Item::End(Status::Denied));
    mark.wait(&[]);
    let (_, status) = connect(&socket);
    assert_eq!(status, Status::Denied);

    // nobody needs it any more: it leaves by itself, with success
    let mut code = None;
    assert!(wait_until(Duration::from_secs(15), || {
        code = service.0.try_wait().unwrap();
        code.is_some()
    }));
    assert!(code.unwrap().success());
}

const NATIVE_POLICY: &str = r#"
[[rule]]
identity = "system.camerad"
register = ["camera"]
subscribe = ["foreign.changed", "settings.changed", "session.state", "account.removed"]
call = ["launcher.list", "foreign.cameras", "sysdialog.permission"]
publish = ["sensor.camera"]

[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.foreign"
register = ["foreign"]

[[rule]]
identity = "system.sysdialog"
register = ["sysdialog"]

[[rule]]
identity = "app.camera"
call = ["camera.prepare"]

[[rule]]
identity = "app.settings"
call = ["camera.apps", "camera.forget"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]
"#;

/// The launcher and the service for apps from other systems as the camera service asks them:
/// the camera app is a system app with this process's user id; no app from another system.
fn serve_launcher_and_foreign(world: &World) {
    serve_launcher(world, &[]);
    world.serve("system.foreign", "foreign", move |request| {
        let _ = request.respond::<Cameras>(|_| Ok(CamerasReply { apps: Vec::new() }));
    });
}

/// The launcher with the camera app (this process's user id) and the apps `foreign` from other
/// systems.
fn serve_launcher(world: &World, foreign: &'static [&'static str]) {
    let uid = ultar_service::effective_uid();
    let app = move |id: &str, uid: u32, profile: &str| AppStatus {
        app: id.into(),
        uid,
        profile: profile.into(),
        version: "1".into(),
        instances: Vec::new(),
        size_bytes: None,
    };
    world.serve("system.launcher", "launcher", move |request| {
        let _ = request.respond::<List>(|_| {
            let mut apps = vec![app("camera", uid, "app.system")];
            apps.extend(foreign.iter().map(|id| app(id, uid + 1, "app.foreign")));
            Ok(ListReply { apps })
        });
    });
}

/// `camera.prepare`, asked again while the service is not on the bus yet (it listens on its
/// socket before; under load a first call came too early, 25.12.2026).
fn prepared(app: &Client) -> bool {
    let mut present = false;
    let answered = || {
        let reply = app.call(&Prepare {}, WAIT);
        reply.map(|r| present = r.present).is_ok()
    };
    wait_until(WAIT, answered) && present
}

/// The camera service with its file of "always" answers `grants`, once its socket is there.
fn spawn_with_grants(
    world: &World,
    socket: &std::path::Path,
    node: &std::path::Path,
    grants: &std::path::Path,
) -> Daemon {
    let token = world.subdir("t").join("camerad.token");
    std::fs::write(&token, "system.camerad").unwrap();
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ultar-camerad"));
    cmd.arg("--bus")
        .arg(&world.socket)
        .arg("--token-file")
        .arg(&token)
        .arg("--socket")
        .arg(socket)
        .arg("--device")
        .arg(node)
        .arg("--grants")
        .arg(grants)
        .stdin(Stdio::null());
    if is_root() {
        cmd.arg("--allow-root");
    }
    let service = Daemon(cmd.spawn().unwrap());
    assert!(wait_until(WAIT, || socket.exists()));
    service
}

/// OFFEN-PLAN 7.10: the system's camera app gets pictures only after the person said yes in
/// the system dialog, asked when the app wakes the service; "always" is kept in the file.
#[test]
fn a_system_app_gets_pictures_only_after_the_person_allowed_it() {
    use ultar_bus::messages::sysdialog::{AskPermission, Decision, Permission, PermissionReply};
    let ids = [
        "system.camerad",
        "system.launcher",
        "system.foreign",
        "system.sysdialog",
        "app.camera",
        "app.settings",
    ];
    let world = World::new("camerad-native", NATIVE_POLICY, &ids);
    let (socket, node) = camera_files(&world);
    serve_launcher_and_foreign(&world);
    // the person: "no" first, then "always"; every question is kept
    let asked: Arc<Mutex<Vec<AskPermission>>> = Arc::default();
    let seen = asked.clone();
    world.serve("system.sysdialog", "sysdialog", move |request| {
        let _ = request.respond::<AskPermission>(|ask| {
            let mut seen = seen.lock().unwrap();
            seen.push(ask);
            let decision = if seen.len() == 1 {
                Decision::Deny
            } else {
                Decision::AllowAlways
            };
            Ok(PermissionReply { decision })
        });
    });
    let grants = world.dir.join("grants");
    let _service = spawn_with_grants(&world, &socket, &node, &grants);
    let app = world.client("app.camera");

    // not asked yet: no pictures
    let (_, status) = connect(&socket);
    assert_eq!(status, Status::Denied);
    // the person says no: still none, nothing kept
    assert!(prepared(&app));
    let (_, status) = connect(&socket);
    assert_eq!(status, Status::Denied);
    assert!(!grants.exists() || std::fs::read_to_string(&grants).unwrap().is_empty());
    // "Try again": asked again, the person says always
    assert!(prepared(&app));
    let (_, status) = connect(&socket);
    assert_eq!(status, Status::Ok);
    assert_eq!(std::fs::read_to_string(&grants).unwrap(), "camera\n");
    {
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 2);
        assert_eq!(asked[0].app_id, "camera");
        assert_eq!(asked[0].app_name, "app.camera", "named by its identity");
        assert_eq!(asked[0].permission, Permission::Camera);
    }
    // allowed: no question any more
    assert!(prepared(&app));
    assert_eq!(asked.lock().unwrap().len(), 2);
    settings_take_the_camera_back(&world, (&socket, &grants), &app);
    assert_eq!(asked.lock().unwrap().len(), 3, "asked again");
}

/// OFFEN-PLAN 1.6: "always" is the word of the person who said it. In another person's session
/// the camera app gets no picture before that person was asked; back with the first, nobody is
/// asked again. An answer that comes when somebody else is in front is nobody's.
#[test]
fn another_person_is_asked_anew() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use ultar_bus::messages::sysdialog::{AskPermission, Decision, PermissionReply};
    let ids = [
        "system.camerad",
        "system.launcher",
        "system.foreign",
        "system.sysdialog",
        "app.camera",
    ];
    let world = World::new("camerad-people", NATIVE_POLICY, &ids);
    let (socket, node) = camera_files(&world);
    serve_launcher_and_foreign(&world);
    let (asked, hold) = (
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let (count, held) = (asked.clone(), hold.clone());
    world.serve("system.sysdialog", "sysdialog", move |request| {
        count.fetch_add(1, Ordering::SeqCst);
        while held.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let decision = Decision::AllowAlways;
        let _ = request.respond::<AskPermission>(|_| Ok(PermissionReply { decision }));
    });
    world.person_in_front(Some("anna"));
    let _service = spawn_with_grants(&world, &socket, &node, &world.dir.join("grants"));
    let app = world.client("app.camera");
    let questions = |expected: usize, whose: &str| {
        assert!(prepared(&app));
        assert_eq!(connect(&socket).1, Status::Ok, "{whose}");
        assert_eq!(asked.load(Ordering::SeqCst), expected, "{whose}");
    };
    let in_front = |user: Option<&str>| {
        world.person_in_front(user);
        assert!(
            wait_until(WAIT, || connect(&socket).1 == Status::Denied),
            "{user:?}"
        );
    };
    questions(1, "anna, asked");
    in_front(None);
    in_front(Some("bert"));
    // he is asked, and leaves before he answers: the yes is not the next person's
    hold.store(true, Ordering::SeqCst);
    let waiting = {
        let app = world.client("app.camera");
        std::thread::spawn(move || app.call(&Prepare {}, WAIT))
    };
    assert!(wait_until(WAIT, || asked.load(Ordering::SeqCst) == 2));
    world.person_in_front(Some("clara"));
    std::thread::sleep(Duration::from_millis(300));
    hold.store(false, Ordering::SeqCst);
    waiting.join().unwrap().unwrap();
    assert_eq!(connect(&socket).1, Status::Denied, "clara was never asked");
    questions(3, "clara, asked");
    in_front(Some("bert"));
    questions(4, "bert, asked again");
    world.person_in_front(Some("anna"));
    std::thread::sleep(Duration::from_millis(300));
    questions(4, "anna, allowed before");
}

/// OFFEN-PLAN 7.10a: Settings lists the app and takes the camera back – the stream that runs
/// ends, the next one is refused, and the app has to ask again. `files`: socket and grants.
fn settings_take_the_camera_back(world: &World, files: (&Path, &Path), app: &ultar_bus::Client) {
    let (socket, grants) = files;
    let (mut stream, status) = connect(socket);
    assert_eq!(status, Status::Ok);
    let settings = world.client("app.settings");
    assert_eq!(settings.call(&Apps {}, WAIT).unwrap().apps, ["camera"]);
    let forget = Forget {
        app: "camera".into(),
    };
    assert!(settings.call(&forget, WAIT).unwrap().ok);
    assert!(settings.call(&Apps {}, WAIT).unwrap().apps.is_empty());
    assert_eq!(std::fs::read_to_string(grants).unwrap(), "");
    // (what was on its way still arrives, then the connection is closed)
    let mut rest = Vec::new();
    let _ = std::io::Read::read_to_end(&mut stream, &mut rest);
    assert!(wait_until(WAIT, || connect(socket).1 == Status::Denied));
    assert!(prepared(&app));
}

const SWITCH_POLICY: &str = r#"
[[rule]]
identity = "system.camerad"
register = ["camera"]
subscribe = ["foreign.changed", "settings.changed", "session.state", "account.removed"]
call = ["launcher.list", "foreign.cameras", "settings.get"]
publish = ["sensor.camera"]

[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.foreign"
register = ["foreign"]
call = ["camera.prepare"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]
publish = ["settings.changed"]
"#;

/// The global switch of the Privacy page (`privacy.camera`, OFFEN-PLAN 11.12): off, an app
/// the person allowed loses its pictures at once, a new one is refused and `camera.prepare`
/// says there is no camera; on again, the person's answer counts again (counter-check).
#[test]
fn the_privacy_switch_takes_the_camera_from_every_app() {
    use ultar_bus::messages::settings::{Changed as SettingChanged, Get, GetReply, SettingValue};
    let ids = [
        "system.camerad",
        "system.launcher",
        "system.foreign",
        "system.settingsd",
    ];
    let world = World::new("camerad-switch", SWITCH_POLICY, &ids);
    let (socket, node) = camera_files(&world);
    let allowed: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec![APP.into()]));
    stand_ins(&world, &allowed);
    world.serve("system.settingsd", "settings", |request| {
        let _ = request.respond::<Get>(|_| {
            Ok(GetReply {
                value: Some(SettingValue::Flag(true)),
            })
        });
    });
    let _service = start(&world, &socket, &node);
    assert!(wait_until(WAIT, || socket.exists()));
    let foreign = world.client("system.foreign");
    assert!(prepare_when_registered(&foreign).present);
    let (mut stream, status) = connect(&socket);
    assert_eq!(status, Status::Ok);
    let mut camera = std::fs::OpenOptions::new().write(true).open(&node).unwrap();
    camera.write_all(&PICTURE).unwrap();
    assert_eq!(
        proto::next(&mut stream).unwrap(),
        Item::Picture(PICTURE.to_vec())
    );
    // the switch goes off: the stream ends, nobody gets in, no camera for anyone
    let settings = world.client("system.settingsd");
    let switch = |on: bool| SettingChanged {
        key: "privacy.camera".into(),
        value: SettingValue::Flag(on),
    };
    settings.publish(&switch(false)).unwrap();
    assert_eq!(proto::next(&mut stream).unwrap(), Item::End(Status::Denied));
    let (_, status) = connect(&socket);
    assert_eq!(status, Status::Denied);
    assert!(!foreign.call(&Prepare {}, WAIT).unwrap().present);
    // on again: the app the person allowed gets pictures again
    settings.publish(&switch(true)).unwrap();
    assert!(wait_until(WAIT, || foreign
        .call(&Prepare {}, WAIT)
        .is_ok_and(|r| r.present)));
    let mut status = Status::Denied;
    assert!(wait_until(WAIT, || {
        status = connect(&socket).1;
        status == Status::Ok
    }));
}

/// The camera app works while the service for apps from other systems is not there – with and
/// without such an app installed (found 24.12.2026 in QEMU: "The camera is not allowed" right
/// after the person's yes).
#[test]
fn the_camera_app_does_not_wait_for_the_service_of_other_systems() {
    for (tag, foreign) in [("alone", &[][..]), ("beside", &["foreign.apk-scan"][..])] {
        let ids = ["system.camerad", "system.launcher", "app.camera"];
        let world = World::new(&format!("camerad-{tag}"), NATIVE_POLICY, &ids);
        let (socket, node) = camera_files(&world);
        serve_launcher(&world, foreign);
        let grants = world.dir.join("grants");
        std::fs::write(&grants, "camera\n").unwrap();
        let _service = spawn_with_grants(&world, &socket, &node, &grants);
        let app = world.client("app.camera");
        assert!(prepared(&app));
        let (_, status) = connect(&socket);
        assert_eq!(status, Status::Ok, "{tag}");
    }
}

/// A test that fails takes its service with it: a service left behind held the output of
/// `cargo test` open, and the command never ended (found 24.12.2026).
#[test]
fn a_failed_test_leaves_no_service_behind() {
    let world = World::new("camerad-left", NATIVE_POLICY, &IDS);
    let (socket, node) = camera_files(&world);
    let pid = std::sync::atomic::AtomicU32::new(0);
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let service = start(&world, &socket, &node);
        pid.store(service.0.id(), std::sync::atomic::Ordering::SeqCst);
        // (`resume_unwind`: a failure without its message in the output of the green test)
        std::panic::resume_unwind(Box::new("a check of the test failed"));
    }));
    assert!(failed.is_err());
    let pid = pid.into_inner();
    assert_ne!(pid, 0, "the service ran");
    assert!(
        !Path::new(&format!("/proc/{pid}")).exists(),
        "{pid} is left"
    );
}
