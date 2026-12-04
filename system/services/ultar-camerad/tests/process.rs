//! The real `ultar-camerad` with a real broker and real sockets: an app from another
//! system gets the camera's pictures only while the person allows it, the service stays
//! while somebody watches and leaves when nobody needs it. The camera is a pipe the test
//! writes pictures into (no real camera here), the launcher and the service for apps from
//! other systems are stand-ins.

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::camera::Prepare;
use ultar_bus::messages::foreign::{Cameras, CamerasReply, Changed};
use ultar_bus::messages::launcher::{AppStatus, List, ListReply};
use ultar_bus::messages::sensor::CameraUse;
use ultar_camerad::proto::{self, Item, Mode, Status};
use ultar_svckit::testkit::{is_root, wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.camerad"
register = ["camera"]
subscribe = ["foreign.changed"]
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

fn start(world: &World, socket: &Path, node: &Path) -> Child {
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
    cmd.spawn().unwrap()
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
    let status = proto::greet(&mut stream, Mode::Small).unwrap();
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

#[test]
fn pictures_only_while_the_person_allows_and_the_service_only_while_needed() {
    let world = World::new("camerad", POLICY, &IDS);
    let (socket, node) = camera_files(&world);
    let allowed: Arc<Mutex<Vec<String>>> = Arc::default();
    stand_ins(&world, &allowed);
    let mut service = start(&world, &socket, &node);
    assert!(wait_until(WAIT, || socket.exists()));
    let foreign = world.client("system.foreign");
    assert!(foreign.call(&Prepare {}, WAIT).unwrap().present);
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
        service.try_wait().unwrap().is_none(),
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
        code = service.try_wait().unwrap();
        code.is_some()
    }));
    assert!(code.unwrap().success());
}
