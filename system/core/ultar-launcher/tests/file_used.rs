//! `launcher.file_used` (OFFEN-PLAN 11.24 c): the shell hears which files apps opened or saved,
//! for its "Recent" – through the real launcher service on a real broker, and at the
//! hand-over code itself for what the person chose in the picker.

mod common;
mod handover_world;

use handover_world::{Picked, Purpose, PASS};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::launcher::{FileUsed, Role, Start};
use ultar_bus::{Broker, BusError, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_launcher::service::{self, Admins};
use ultar_service::{Lifecycle, StopCause};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
publish = ["launcher.file_used"]

[[rule]]
identity = "system.shell"
call = ["launcher.start"]
subscribe = ["launcher.file_used"]
"#;

/// The launcher with file areas and three apps: one that opens files, one that does not, and
/// Files, which shows places.
fn launcher(world: &mut common::World) -> Arc<ultar_launcher::launcher::Launcher> {
    let areas = world.path("areas");
    let text = format!(
        "{}areas_root = \"{}\"\n",
        world.config_text(&["ids", "cell", "groups", "net"], None),
        areas.display()
    );
    std::fs::create_dir_all(areas.join("documents/sub")).unwrap();
    std::fs::write(areas.join("documents/Bericht 1.txt"), b"x").unwrap();
    let launcher = world.open(&text);
    let opens = "[open]\nschemes = [\"files\"]\n";
    for (id, extra) in [("viewer", opens), ("files", opens), ("game", "")] {
        let package = world.package_args(id, &["info"], extra, true);
        launcher.install(&package).unwrap();
    }
    launcher
}

/// Starts `app` with `uri`; the launcher may be about to join the bus.
fn start(shell: &Client, app: &str, uri: &str) {
    let start = Start {
        app: app.into(),
        role: Role::Ui,
        activation_token: None,
        uri: Some(uri.into()),
        new_window: true,
    };
    let there = common::wait_until_ok(|| {
        let answer = shell.call(&start, common::WAIT);
        !matches!(answer, Err(BusError::Remote(ultar_bus::ErrorCode::UnknownService)))
    });
    assert!(there, "{app} {uri}");
}

#[test]
fn the_shell_hears_which_file_an_app_was_started_with() {
    let mut world = common::World::new("used");
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&world.path("launcher.sock"), fixed("system.launcher"))
        .listen(&world.path("shell.sock"), fixed("system.shell"))
        .start()
        .unwrap();
    let launcher = launcher(&mut world);
    std::fs::write(world.path("policy.toml"), POLICY).unwrap();
    let admins = Arc::new(Mutex::new(Admins::load(Some(&world.path("policy.toml")))));
    let life = Lifecycle::new();
    let (socket, ends) = (world.path("launcher.sock"), life.clone());
    let serving = std::thread::spawn(move || service::serve(socket, launcher, admins, ends));
    let shell = Client::connect(&world.path("shell.sock"), ClientOptions::named("shell")).unwrap();
    let used = shell.subscribe::<FileUsed>().unwrap();
    // a folder, a file that is not there, an app that opens no files, the Files window: nothing
    start(&shell, "viewer", "files://documents/sub");
    start(&shell, "viewer", "files://documents/missing.txt");
    start(&shell, "game", "files://documents/Bericht%201.txt");
    start(&shell, "files", "files://documents/Bericht%201.txt");
    start(&shell, "viewer", "files://documents/Bericht%201.txt#line=3");
    let heard = used.recv_timeout(common::WAIT).unwrap();
    let wanted = FileUsed {
        app: "viewer".into(),
        uri: "files://documents/Bericht%201.txt".into(),
        name: "Bericht 1.txt".into(),
        gone: false,
    };
    assert_eq!(heard, wanted);
    assert!(used.recv_timeout(Duration::from_millis(300)).is_err());
    life.request_stop(StopCause::Request);
    drop(broker);
    serving.join().unwrap();
}

#[test]
fn what_the_person_chose_in_the_picker_is_known_and_a_new_file_that_went_again() {
    let w = handover_world::world("used", PASS);
    let noted = || -> Vec<(String, String, bool)> {
        let used = w.handover.take_used().into_iter();
        used.map(|u| (u.caller, u.uri, u.gone)).collect()
    };
    let note = |name: &str, gone: bool| {
        let uri = format!("files://documents/{name}");
        vec![("app.editor".to_owned(), uri, gone)]
    };
    let draft = w.write("documents/Entwurf ä.txt", b"text");
    drop(w.edit(&draft));
    assert_eq!(noted(), note("Entwurf%20%C3%A4.txt", false));
    // "save as" made it; the app does not save into it: it is gone again
    let new = w.areas.join("documents/new.txt");
    let chose = |t: &str| vec![handover_world::World::chose(t, &new)];
    let (_, fds) = w.pick(Purpose::Save, "", chose).unwrap();
    assert_eq!(noted(), note("new.txt", false));
    assert!(w.discard(&fds[0]).unwrap().removed);
    assert_eq!(noted(), note("new.txt", true));
    // cancelled, and a file on a drive (it may be unplugged): nothing
    let cancelled = |t: &str| {
        vec![Picked {
            ticket: t.to_owned(),
            choice: None,
            replace: false,
        }]
    };
    w.pick(Purpose::File, "", cancelled).unwrap();
    let stick = w.dir.join("drives/stick/a.txt");
    std::fs::write(&stick, b"s").unwrap();
    let chose = |t: &str| vec![handover_world::World::chose(t, &stick)];
    let (reply, _) = w.pick(Purpose::File, "", chose).unwrap();
    assert_eq!(reply.name.as_deref(), Some("a.txt"));
    assert_eq!(noted(), []);
}
