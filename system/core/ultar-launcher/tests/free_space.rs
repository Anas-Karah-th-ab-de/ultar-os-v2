//! Room on the device: an installation without room says so and leaves nothing
//! (`ERROR_NO_SPACE`), `launcher.free_items` lists only what the launcher itself left
//! behind, `launcher.free` removes exactly what was named – never through a link, never
//! for a caller who is no installer – and an installation tells how far it got.

mod common;

use common::World;
use std::path::Path;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::launcher::{
    Free, FreeItem, FreeItems, FreeKind, FreeRef, Install, InstanceState as S, Progress, Role,
    ERROR_INVALID, ERROR_NO_SPACE,
};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_launcher::service::{self, Admins};
use ultar_launcher::{LaunchError, Launcher, PackageError};
use ultar_service::{Lifecycle, StopCause};

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn item(kind: FreeKind, app: &str) -> FreeRef {
    FreeRef {
        kind,
        app: app.into(),
    }
}

fn listed(launcher: &Launcher) -> Vec<FreeItem> {
    let mut items = launcher.free_items().items;
    items.sort_by(|a, b| (a.kind, &a.app).cmp(&(b.kind, &b.app)));
    items
}

#[test]
fn an_installation_without_room_says_so_and_leaves_nothing() {
    let mut world = World::new("space-none");
    // a reserve no device has free: every payload is "too large for what is left"
    let text = format!(
        "install_reserve_mb = {}\n{}",
        1u64 << 40,
        world.config_text(&["ids", "cell", "groups", "net"], None)
    );
    let launcher = world.open(&text);
    let package = world.package_own_program("store.tool", "1.0.0", &["run"], false);
    let refused = launcher.install(&package).unwrap_err();
    assert_eq!(refused, LaunchError::Package(PackageError::NoSpace));
    assert_eq!(refused.code(), ERROR_NO_SPACE);
    assert_eq!(refused.to_string(), "launcher.error.no_space");
    // nobody is asked for a password for it
    let asked = std::cell::Cell::new(false);
    let ask = |_: &_| {
        asked.set(true);
        true
    };
    let refused = launcher.install_asking(&package, &ask).unwrap_err();
    assert_eq!(refused, LaunchError::Package(PackageError::NoSpace));
    assert!(!asked.get(), "refused before the question");
    assert!(launcher.list().is_empty(), "nothing is installed");
    assert_eq!(names(&world.path("programs")), Vec::<String>::new());
    assert!(!world.path("appdata/store.tool").exists());
    assert!(listed(&launcher).is_empty(), "and nothing is left to free");
    // the reply names the reserve and what is free, so the caller can say why
    let reply = launcher.free_items();
    assert_eq!(reply.reserve, 1u64 << 60);
    assert!(reply.available.is_some_and(|free| free < reply.reserve));
}

/// OFFEN-PLAN 2.6a (3): cancelled while the launcher works, the installation ends where it can
/// still go back; the same package installs afterwards.
#[test]
fn a_cancelled_installation_leaves_nothing_and_the_next_one_goes_on() {
    let mut world = World::new("space-cancel");
    let launcher = world.open_default();
    let package = world.package_own_program("store.tool", "1.0.0", &["run"], false);
    assert!(!launcher.install_cancel(&package), "nothing runs");
    let cancelled = launcher.install_asking(&package, &|_| {
        // the administrator says yes, the person cancels meanwhile
        assert!(!launcher.install_cancel("/other.uap"));
        assert!(launcher.install_cancel(&package));
        true
    });
    assert_eq!(cancelled.unwrap_err(), LaunchError::Declined);
    assert!(launcher.list().is_empty(), "nothing is installed");
    assert_eq!(names(&world.path("programs")), Vec::<String>::new());
    assert!(listed(&launcher).is_empty());
    assert!(!launcher.install_cancel(&package), "it is over");
    launcher.install_asking(&package, &|_| true).unwrap();
    assert_eq!(launcher.list().len(), 1);
}

#[test]
fn with_room_the_same_package_installs() {
    let mut world = World::new("space-room");
    let launcher = world.open_default();
    let package = world.package_own_program("store.tool", "1.0.0", &["run"], false);
    launcher.install(&package).unwrap();
    assert_eq!(names(&world.path("programs")), ["store.tool"]);
    assert_eq!(launcher.free_items().reserve, 64 << 20);
}

/// The program root with one installed app and leftovers of every sort around it.
fn littered(world: &mut World) -> Arc<Launcher> {
    let launcher = world.open_default();
    launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    let programs = world.path("programs");
    let outside = world.path("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("big"), vec![1; 4096]).unwrap();
    // a staging directory nobody works on, with a link out of it
    std::fs::create_dir_all(programs.join(".new-store.other/bin")).unwrap();
    std::fs::write(programs.join(".new-store.other/bin/half"), [0; 700]).unwrap();
    std::os::unix::fs::symlink(&outside, programs.join(".new-store.other/escape")).unwrap();
    std::os::unix::fs::symlink(
        outside.join("big"),
        programs.join(".new-store.other/bin/big"),
    )
    .unwrap();
    // the version before of an installed app that does not run
    std::fs::create_dir_all(programs.join(".old-store.tool")).unwrap();
    std::fs::write(programs.join(".old-store.tool/app"), [0; 300]).unwrap();
    // the only copy of a program whose successor never arrived: needed, not a leftover
    std::fs::create_dir_all(programs.join(".old-store.lost")).unwrap();
    std::fs::write(programs.join(".old-store.lost/app"), [0; 50]).unwrap();
    // names that are no leftover of an app, and a "staging directory" that is a link
    std::fs::create_dir_all(programs.join(".new-Not An Id")).unwrap();
    std::fs::create_dir_all(programs.join(".cache")).unwrap();
    std::os::unix::fs::symlink(&outside, programs.join(".new-store.link")).unwrap();
    launcher
}

#[test]
fn only_the_launchers_own_leftovers_are_listed() {
    let mut world = World::new("free-list");
    let launcher = littered(&mut world);
    let expected = [
        FreeItem {
            kind: FreeKind::Staging,
            app: "store.other".into(),
            bytes: Some(700),
        },
        FreeItem {
            kind: FreeKind::OldVersion,
            app: "store.tool".into(),
            bytes: Some(300),
        },
    ];
    assert_eq!(listed(&launcher), expected);
    assert!(launcher.free_items().available.is_some());
    // listing changed nothing
    assert_eq!(names(&world.path("programs")).len(), 7);
}

#[test]
fn free_removes_what_was_named_and_never_follows_a_link() {
    let mut world = World::new("free-go");
    let launcher = littered(&mut world);
    let programs = world.path("programs");
    // too many items, or an id that is none, frees nothing
    let bad = [
        item(FreeKind::Staging, "store.other"),
        item(FreeKind::Staging, "../x"),
    ];
    assert_eq!(launcher.free(&bad), Err(LaunchError::Invalid));
    let many = vec![item(FreeKind::Staging, "store.other"); 257];
    assert_eq!(launcher.free(&many), Err(LaunchError::Invalid));
    assert_eq!(names(&programs).len(), 7);
    // what is needed, what is a link and what does not exist is passed over
    let passed = [
        item(FreeKind::OldVersion, "store.lost"),
        item(FreeKind::Staging, "store.link"),
        item(FreeKind::Staging, "store.tool"),
        item(FreeKind::OldVersion, "store.other"),
    ];
    let reply = launcher.free(&passed).unwrap();
    assert_eq!((reply.freed, reply.removed), (0, 0));
    assert_eq!(names(&programs).len(), 7);
    // exactly the named item goes: its files count, its links are removed, not followed
    let reply = launcher
        .free(&[item(FreeKind::Staging, "store.other")])
        .unwrap();
    assert_eq!((reply.freed, reply.removed), (700, 1));
    assert!(!programs.join(".new-store.other").exists());
    assert!(programs.join(".old-store.tool/app").is_file(), "not named");
    assert_eq!(
        std::fs::read(world.path("outside/big")).unwrap().len(),
        4096
    );
    assert!(programs.join(".new-store.link").is_symlink());
    let reply = launcher
        .free(&[item(FreeKind::OldVersion, "store.tool")])
        .unwrap();
    assert_eq!((reply.freed, reply.removed), (300, 1));
    assert!(listed(&launcher).is_empty());
    // the installed app and its program were never touched
    assert!(programs.join("store.tool/bin/app").is_file());
    assert_eq!(launcher.list().len(), 1);
}

#[test]
fn the_version_a_running_app_holds_is_neither_listed_nor_freed() {
    let mut world = World::new("free-live");
    let launcher = world.open_default();
    launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    launcher.start("store.tool", Role::Ui, None).unwrap();
    launcher
        .install(&world.package_own_program("store.tool", "1.10.0", &["run"], false))
        .unwrap();
    let held = world.path("programs/.old-store.tool");
    assert!(held.is_dir(), "the running app keeps its version");
    assert!(listed(&launcher).is_empty());
    let reply = launcher
        .free(&[item(FreeKind::OldVersion, "store.tool")])
        .unwrap();
    assert_eq!((reply.freed, reply.removed), (0, 0));
    assert!(held.join("bin/app").is_file());
    launcher.stop("store.tool", Role::Ui).unwrap();
    common::wait_state(&launcher, "store.tool", Role::Ui, &[S::Stopped]);
}

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
publish = ["launcher.progress"]

[[rule]]
identity = "app.store"
call = ["launcher.install", "launcher.admin", "launcher.free_items", "launcher.free"]
subscribe = ["launcher.progress"]

[[rule]]
identity = "system.shell"
call = ["launcher.list", "launcher.free_items", "launcher.free"]
"#;

fn connect(world: &World, socket: &str) -> Client {
    Client::connect(&world.path(socket), ClientOptions::named("test")).unwrap()
}

/// Calls until the launcher has joined the bus.
fn free_items(client: &Client) -> Result<Vec<FreeItem>, BusError> {
    let deadline = std::time::Instant::now() + common::WAIT;
    loop {
        match client.call(&FreeItems {}, common::WAIT) {
            Err(BusError::Remote(ErrorCode::UnknownService))
                if std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            other => return other.map(|reply| reply.items),
        }
    }
}

#[test]
fn only_an_installer_frees_and_an_installation_tells_how_far_it_got() {
    let mut world = World::new("free-bus");
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&world.path("bus-launcher.sock"), fixed("system.launcher"))
        .listen(&world.path("store.sock"), fixed("app.store"))
        .listen(&world.path("shell.sock"), fixed("system.shell"))
        .start()
        .unwrap();
    let launcher = littered(&mut world);
    std::fs::write(world.path("policy.toml"), POLICY).unwrap();
    let admins = Arc::new(Mutex::new(Admins::load(Some(&world.path("policy.toml")))));
    let life = Lifecycle::new();
    let serving = {
        let (launcher, life) = (Arc::clone(&launcher), life.clone());
        let socket = world.path("bus-launcher.sock");
        std::thread::spawn(move || service::serve(socket, launcher, admins, life))
    };
    let (store, shell) = (connect(&world, "store.sock"), connect(&world, "shell.sock"));
    assert_eq!(free_items(&store).unwrap().len(), 2);
    // a policy line alone makes nobody an installer: no list, and nothing is freed
    assert!(matches!(
        free_items(&shell),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
    let all = Free {
        items: vec![
            item(FreeKind::Staging, "store.other"),
            item(FreeKind::OldVersion, "store.tool"),
        ],
    };
    assert!(matches!(
        shell.call(&all, common::WAIT),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
    assert!(world.path("programs/.new-store.other/bin/half").is_file());
    let invalid = Free {
        items: vec![item(FreeKind::Staging, "/etc")],
    };
    assert!(matches!(
        store.call(&invalid, common::WAIT),
        Err(BusError::Remote(ErrorCode::Service(ERROR_INVALID)))
    ));
    let reply = store.call(&all, common::WAIT).unwrap();
    assert_eq!((reply.freed, reply.removed), (1000, 2));
    assert!(free_items(&store).unwrap().is_empty());
    progress_of_an_installation(&world, &store);
    life.request_stop(StopCause::Request);
    drop(broker);
    serving.join().unwrap();
}

/// The steps of one installation as its caller hears them.
fn progress_of_an_installation(world: &World, store: &Client) {
    let steps = store.subscribe::<Progress>().unwrap();
    let package = world.package_own_program("store.good", "1.0.0", &["run"], false);
    let install = Install {
        package: package.clone(),
    };
    assert_eq!(
        store.call(&install, common::WAIT).unwrap().app,
        "store.good"
    );
    let mut heard: Vec<Progress> = Vec::new();
    while heard.last().is_none_or(|p| p.percent < 100) {
        heard.push(steps.recv_timeout(common::WAIT).expect("a step"));
    }
    assert!(heard.len() >= 2, "{heard:?}");
    assert!(heard.iter().all(|p| p.package == package));
    assert!(heard.windows(2).all(|w| w[0].percent < w[1].percent));
    // the check comes first, under no name; what is unpacked is the verified app
    let first = &heard[0];
    assert!(first.percent <= 50 && first.app.is_empty(), "{first:?}");
    assert_eq!(heard.last().map(|p| p.app.as_str()), Some("store.good"));
    // OFFEN-PLAN 2.6a (2): moving the program into place and writing the state is a step of
    // its own – the caller hears it after the unpacking (at 100, not counted again)
    let finishing = steps
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the last part is reported");
    assert_eq!(
        (finishing.percent, finishing.app.as_str()),
        (100, "store.good")
    );
}
