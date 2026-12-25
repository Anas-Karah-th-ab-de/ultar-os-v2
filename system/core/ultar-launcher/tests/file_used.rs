//! `launcher.file_used` (OFFEN-PLAN 11.24 c): the shell hears which files apps opened or saved,
//! for its "Recent" – through the real launcher service on a real broker, and at the
//! hand-over code itself for what the person chose in the picker.

mod common;
mod handover_world;

use handover_world::{Picked, Purpose, PASS};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::launcher::{FileOffer, FileUsed, Role, Start};
use ultar_bus::{Broker, BusError, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_launcher::service::{self, Admins};
use ultar_service::{Lifecycle, StopCause};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
publish = ["launcher.file_used"]
subscribe = ["files.picked"]
pass_fd = ["launcher.pick"]

[[rule]]
identity = "app.*"
call = ["launcher.pick", "launcher.file_offer"]
pass_fd = ["launcher.file_offer"]
publish = ["files.picked"]

[[rule]]
identity = "system.mesh"
call = ["launcher.files"]

[[rule]]
identity = "system.shell"
call = ["launcher.start"]
subscribe = ["launcher.file_used"]
"#;

/// The launcher with file areas and apps: `viewer` and `writer` open files, `game` does not (it
/// may still ask for one), Files shows places. `writer` and `game` keep running. `writer` has the
/// documents itself, `viewer` to look only.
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
    let asks = "[permissions]\nbus = [\"launcher.pick\"]\n";
    let both = format!("{asks}files = [\"documents:rw\"]\n{opens}");
    let looks = format!("[permissions]\nfiles = [\"documents\"]\n{opens}");
    for (id, args, extra) in [
        ("viewer", "info", looks.as_str()),
        ("files", "info", opens),
        ("writer", "run", &both),
        ("game", "run", asks),
    ] {
        let package = world.package_args(id, &[args], extra, true);
        launcher.install(&package).unwrap();
    }
    launcher
}

/// The launcher's service on a broker with the shell, the apps and the Files window.
struct Desk {
    shell: Client,
    used: ultar_bus::TypedSubscription<FileUsed>,
    life: Lifecycle,
    broker: Broker,
    serving: std::thread::JoinHandle<()>,
}

fn desk(world: &mut common::World) -> Desk {
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let mut broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(
            &world.path("system.launcher.sock"),
            fixed("system.launcher"),
        )
        .listen(&world.path("system.shell.sock"), fixed("system.shell"));
    for app in ["app.files", "app.writer", "app.viewer", "app.game"] {
        broker = broker.listen(&world.path(&format!("{app}.sock")), fixed(app));
    }
    let broker = broker.start().unwrap();
    let launcher = launcher(world);
    std::fs::write(world.path("policy.toml"), POLICY).unwrap();
    let admins = Arc::new(Mutex::new(Admins::load(Some(&world.path("policy.toml")))));
    let life = Lifecycle::new();
    let (socket, ends) = (world.path("system.launcher.sock"), life.clone());
    let serving = std::thread::spawn(move || service::serve(socket, launcher, admins, ends));
    let shell = client(world, "system.shell");
    Desk {
        used: shell.subscribe().unwrap(),
        shell,
        life,
        broker,
        serving,
    }
}

impl Desk {
    fn close(self) {
        self.life.request_stop(StopCause::Request);
        drop(self.broker);
        self.serving.join().unwrap();
    }
}

fn client(world: &common::World, who: &str) -> Client {
    let socket = world.path(&format!("{who}.sock"));
    Client::connect(&socket, ClientOptions::named("used-test")).unwrap()
}

/// Starts `app` with `uri`; the launcher may be about to join the bus.
fn start(shell: &Client, app: &str, uri: Option<&str>) {
    let start = Start {
        app: app.into(),
        role: Role::Ui,
        activation_token: None,
        uri: uri.map(str::to_owned),
        new_window: uri.is_some(),
    };
    let there = common::wait_until_ok(|| {
        let answer = shell.call(&start, common::WAIT);
        !matches!(
            answer,
            Err(BusError::Remote(ultar_bus::ErrorCode::UnknownService))
        )
    });
    assert!(there, "{app} {uri:?}");
}

fn report(app: &str) -> FileUsed {
    FileUsed {
        app: app.into(),
        uri: "files://documents/Bericht%201.txt".into(),
        name: "Bericht 1.txt".into(),
        gone: false,
    }
}

#[test]
fn the_shell_hears_which_file_an_app_was_started_with() {
    let mut world = common::World::new("used");
    let desk = desk(&mut world);
    // a folder, a file that is not there, an app that opens no files, the Files window: nothing
    start(&desk.shell, "viewer", Some("files://documents/sub"));
    start(&desk.shell, "viewer", Some("files://documents/missing.txt"));
    start(
        &desk.shell,
        "game",
        Some("files://documents/Bericht%201.txt"),
    );
    start(
        &desk.shell,
        "files",
        Some("files://documents/Bericht%201.txt"),
    );
    start(
        &desk.shell,
        "viewer",
        Some("files://documents/Bericht%201.txt#line=3"),
    );
    assert_eq!(
        desk.used.recv_timeout(common::WAIT).unwrap(),
        report("viewer")
    );
    assert!(desk.used.recv_timeout(Duration::from_millis(300)).is_err());
    desk.close();
}

/// `app` asks for a file and the person chooses the report: this test is the Files window and
/// reads the ticket from the address Files was started with.
fn choose(world: &common::World, out: &common::Collector, app: &str) {
    let ticket = |line: &String| {
        let after = line.split("&ticket=").nth(1)?;
        Some(after.split(['&', ']']).next()?.to_owned())
    };
    let known: Vec<String> = out.of("app-files").iter().filter_map(ticket).collect();
    let (asker, files) = (
        client(world, &format!("app.{app}")),
        client(world, "app.files"),
    );
    let asking = std::thread::spawn(move || {
        let pick = ultar_bus::messages::launcher::Pick {
            purpose: Purpose::File,
            start: String::new(),
            by_path: false,
        };
        asker.call_with_fds(&pick, &[], common::WAIT)
    });
    let mut fresh = None;
    assert!(common::wait_until_ok(|| {
        let mut tickets = out.of("app-files").into_iter();
        fresh = tickets.find_map(|l| ticket(&l).filter(|t| !known.contains(t)));
        fresh.is_some()
    }));
    let path = world.path("areas/documents/Bericht 1.txt");
    let picked = handover_world::World::chose(&fresh.unwrap(), &path);
    files.publish(&picked).unwrap();
    let (reply, fds) = asking.join().unwrap().unwrap();
    assert_eq!(
        (reply.name.as_deref(), fds.len()),
        (Some("Bericht 1.txt"), 1)
    );
}

/// An attachment chosen in a program that opens no files (the browser) is no opened file.
#[test]
fn only_an_app_that_opens_files_puts_what_was_chosen_into_recent() {
    let mut world = common::World::new("used-pick");
    let out = common::Collector::listen(&world.path("out.sock"));
    let desk = desk(&mut world);
    for app in ["game", "writer"] {
        start(&desk.shell, app, None);
        choose(&world, &out, app);
    }
    assert_eq!(
        desk.used.recv_timeout(common::WAIT).unwrap(),
        report("writer")
    );
    assert!(desk.used.recv_timeout(Duration::from_millis(300)).is_err());
    desk.close();
}

/// A new document an app saved by name in an area it has itself: nobody handed it over, the app
/// shows it. An app that may only look there goes through folders on its own: nothing is said.
#[test]
fn a_document_an_app_saved_in_its_own_area_goes_into_recent() {
    let mut world = common::World::new("used-own");
    let desk = desk(&mut world);
    start(&desk.shell, "writer", None);
    let path = world.path("areas/documents/Bericht 1.txt");
    let offer = FileOffer {
        service: "system.mesh".into(),
        draft: None,
        place: Some("files://documents/Bericht%201.txt".into()),
    };
    for app in ["app.viewer", "app.writer"] {
        let file = std::fs::File::open(&path).unwrap();
        let fd = std::os::fd::AsFd::as_fd(&file);
        client(&world, app)
            .call_with_fds(&offer, &[fd], common::WAIT)
            .unwrap();
    }
    assert_eq!(
        desk.used.recv_timeout(common::WAIT).unwrap(),
        report("writer")
    );
    assert!(desk.used.recv_timeout(Duration::from_millis(300)).is_err());
    desk.close();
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

/// The person left before the launcher said it: the shell of the next one never hears the name
/// (OFFEN-PLAN 1.6).
#[test]
fn what_one_person_opened_is_not_told_to_the_next() {
    let w = handover_world::world("used-left", PASS);
    let draft = w.write("documents/Entwurf.txt", b"text");
    drop(w.edit(&draft));
    w.handover.person_left();
    assert!(w.handover.take_used().is_empty());
}
