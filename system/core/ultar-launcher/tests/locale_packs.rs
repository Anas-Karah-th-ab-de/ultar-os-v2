//! Language packs from the Store (UI plan §3.6, S27/S30): a package of kind `locale` signed with
//! a system key is unpacked into the language folder, listed with the apps and removed again;
//! a Store publisher's key, a pack whose `lang.toml` names another tag and a downgrade are
//! refused.

mod common;

use common::{root, World};
use ultar_launcher::error::{LaunchError, PackageError};

fn manifest(tag: &str, version: &str) -> String {
    format!("id = \"{tag}\"\nname = \"{tag}\"\nversion = \"{version}\"\nkind = \"locale\"\n")
}

fn open(world: &mut World) -> std::sync::Arc<ultar_launcher::launcher::Launcher> {
    let accept = if root() {
        vec![]
    } else {
        vec!["ids", "cell", "groups", "net"]
    };
    let text = world.config_text(&accept, None)
        + &format!("locales_root = \"{}\"\n", world.path("locales").display());
    std::fs::create_dir_all(world.path("locales")).unwrap();
    world.open(&text)
}

fn payload(world: &World, tag: &str) -> std::path::PathBuf {
    let src = world.path(&format!("src-{tag}"));
    std::fs::create_dir_all(&src).unwrap();
    let toml = format!(
        "tag = \"{tag}\"\nname = \"Test\"\ndirection = \"rtl\"\nscript = \"Arab\"\nplural = \"fa\"\n"
    );
    std::fs::write(src.join("lang.toml"), toml).unwrap();
    std::fs::write(src.join("ultar-desktop.ftl"), "desk.bar.trash = سطل\n").unwrap();
    src
}

#[test]
fn a_language_pack_is_installed_listed_and_removed() {
    let mut world = World::new("locale-pack");
    let launcher = open(&mut world);
    let src = payload(&world, "fa");
    let package = world.sign_dir("fa", &manifest("fa", "1.0.0"), &src, true);
    let reply = launcher.install(&package).unwrap();
    assert_eq!(
        (reply.app.as_str(), reply.profile.as_str()),
        ("fa", "locale")
    );
    let dir = world.path("locales/fa");
    assert!(dir.join("lang.toml").is_file() && dir.join("ultar-desktop.ftl").is_file());
    let listed = launcher.list();
    let pack = listed.iter().find(|a| a.app == "fa").expect("listed");
    assert_eq!(
        (pack.profile.as_str(), pack.version.as_str()),
        ("locale", "1.0.0")
    );
    // an older version never replaces it
    let older = world.sign_dir("fa-old", &manifest("fa", "0.9.0"), &src, true);
    assert_eq!(
        launcher.install(&older),
        Err(LaunchError::Package(PackageError::Downgrade))
    );
    launcher.uninstall("fa", false).unwrap();
    assert!(!dir.exists());
    assert!(launcher.list().iter().all(|a| a.app != "fa"));
}

#[test]
fn only_a_system_key_may_bring_a_language_and_its_folder_must_match() {
    let mut world = World::new("locale-refused");
    let launcher = open(&mut world);
    let src = payload(&world, "ps");
    // a Store publisher's key: the words of the system dialogs are not theirs to change
    let store = world.sign_dir("ps", &manifest("ps", "1.0.0"), &src, false);
    assert_eq!(
        launcher.install(&store),
        Err(LaunchError::Package(PackageError::Publisher))
    );
    // the pack's lang.toml names another language
    let other = world.sign_dir("tr", &manifest("tr", "1.0.0"), &src, true);
    assert_eq!(
        launcher.install(&other),
        Err(LaunchError::Package(PackageError::Payload))
    );
    // a built-in language is never a pack
    let arabic = world.sign_dir("ar", &manifest("ar", "1.0.0"), &payload(&world, "ar"), true);
    assert!(launcher.install(&arabic).is_err());
    let left: Vec<_> = std::fs::read_dir(world.path("locales"))
        .unwrap()
        .flatten()
        .collect();
    assert!(left.is_empty(), "nothing stays: {left:?}");
}

const BUS_POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
publish = ["launcher.progress", "launcher.locales"]

[[rule]]
identity = "system.shell"
call = ["launcher.list"]
subscribe = ["launcher.locales"]
"#;

/// The launcher on a real broker, as `ultar-launcher` serves it; returns the shell's
/// connection once the launcher answers on the bus.
fn on_the_bus(
    world: &World,
    launcher: &std::sync::Arc<ultar_launcher::launcher::Launcher>,
    life: &ultar_service::Lifecycle,
) -> (
    ultar_bus::Broker,
    ultar_bus::Client,
    std::thread::JoinHandle<()>,
) {
    use std::sync::{Arc, Mutex};
    use ultar_bus::messages::launcher::List;
    use ultar_bus::{Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity};
    use ultar_launcher::service::{self, Admins};
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(ultar_bus::Policy::from_toml_str(BUS_POLICY).unwrap())
        .listen(&world.path("bus-launcher.sock"), fixed("system.launcher"))
        .listen(&world.path("shell.sock"), fixed("system.shell"))
        .start()
        .unwrap();
    std::fs::write(world.path("policy.toml"), BUS_POLICY).unwrap();
    let admins = Arc::new(Mutex::new(Admins::load(Some(&world.path("policy.toml")))));
    let serving = {
        let (launcher, life) = (Arc::clone(launcher), life.clone());
        let socket = world.path("bus-launcher.sock");
        std::thread::spawn(move || service::serve(socket, launcher, admins, life))
    };
    let shell = Client::connect(&world.path("shell.sock"), ClientOptions::named("t")).unwrap();
    let deadline = std::time::Instant::now() + common::WAIT;
    loop {
        match shell.call(&List {}, common::WAIT) {
            Err(BusError::Remote(ErrorCode::UnknownService))
                if std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            other => {
                other.unwrap();
                break;
            }
        }
    }
    (broker, shell, serving)
}

/// Installing and removing a pack is told on `launcher.locales` (OFFEN-PLAN 1.10), so the
/// shell leaves a removed language at once; a refused pack says nothing (counter-check).
#[test]
fn a_pack_that_comes_or_goes_is_told_on_the_bus() {
    use ultar_bus::messages::launcher::LocalesChanged;
    use ultar_service::{Lifecycle, StopCause};
    let mut world = World::new("locale-bus");
    let launcher = open(&mut world);
    let life = Lifecycle::new();
    let (broker, shell, serving) = on_the_bus(&world, &launcher, &life);
    let heard = shell.subscribe::<LocalesChanged>().unwrap();
    let src = payload(&world, "fa");
    // counter-check: a refused pack (Store key) is not told
    let store = world.sign_dir("fa-store", &manifest("fa", "1.0.0"), &src, false);
    assert!(launcher.install(&store).is_err());
    let package = world.sign_dir("fa", &manifest("fa", "1.0.0"), &src, true);
    launcher.install(&package).unwrap();
    let came = heard.recv_timeout(common::WAIT).unwrap();
    assert_eq!(
        came,
        LocalesChanged {
            tag: "fa".into(),
            installed: true
        }
    );
    launcher.uninstall("fa", false).unwrap();
    let went = heard.recv_timeout(common::WAIT).unwrap();
    assert_eq!((went.tag.as_str(), went.installed), ("fa", false));
    life.request_stop(StopCause::Request);
    drop(broker);
    serving.join().unwrap();
}
