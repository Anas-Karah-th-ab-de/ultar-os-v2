//! Two people of one device wish an app of the same name (OFFEN-PLAN 1.6, 11.13): each App-Builder
//! signs with a key of its own, so the second app cannot take the place of the first. The real
//! launcher under the rules that ship refuses it before anybody is asked; the App-Builder says
//! whose the name is, offers another one, and the app is installed beside the first.

mod world;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_appbuilder::state::{run, Phase, State, Target};
use ultar_appbuilder::{devkey, kit, package, project, AppError};
use ultar_appkit::{i18n, templates};
use ultar_bus::messages::sysdialog::{grant, AuthResult, Authenticate, AuthenticateReply};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_launcher::config::Config;
use ultar_launcher::platform::Platform;
use ultar_launcher::service::{self, Admins};
use ultar_launcher::Launcher;
use ultar_service::log::Logger;
use ultar_service::{Lifecycle, StopCause};
use ultar_ui::Lang;

const RULES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../rootfs/etc/ultar/bus-policy.toml"
);

/// The launcher on a bus, and a system dialog that says yes and counts.
struct Device {
    dir: PathBuf,
    launcher: Arc<Launcher>,
    asked: Arc<AtomicUsize>,
    bus: Client,
    life: Lifecycle,
    serving: Option<std::thread::JoinHandle<()>>,
    broker: Option<Broker>,
}

fn connect(dir: &Path, name: &str) -> Client {
    let options = ClientOptions {
        connect_retry_for: Duration::from_secs(10),
        ..ClientOptions::named("names")
    };
    Client::connect(&dir.join(format!("{name}.sock")), options).unwrap()
}

/// The system dialog: an administrator always agrees.
fn agreeing(dialog: Client, asked: Arc<AtomicUsize>) {
    static NONCES: AtomicU64 = AtomicU64::new(1);
    let endpoint = dialog.register("sysdialog").unwrap();
    std::thread::spawn(move || {
        let _dialog = dialog;
        endpoint.run(|request| {
            let _ = request.respond::<Authenticate>(|ask| {
                asked.fetch_add(1, Ordering::SeqCst);
                let mut nonce = [0u8; 16];
                nonce[..8].copy_from_slice(&NONCES.fetch_add(1, Ordering::SeqCst).to_le_bytes());
                Ok(AuthenticateReply::to(
                    &ask,
                    AuthResult::Authorized,
                    nonce,
                    grant::now_ms(),
                ))
            });
        });
    });
}

fn opened(dir: &Path) -> Arc<Launcher> {
    let d = dir.display();
    for folder in ["keys/system", "cells", "share"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    let config = Config::parse(&format!(
        "uid_first = 20000\nuid_last = 20063\nsystem_view = [\"/usr\"]\nshares = []\n\
         accept_missing = [\"ids\", \"cell\", \"groups\", \"net\"]\nmax_running = 8\n\
         stop_grace_ms = 500\n[paths]\nstate_dir = \"{d}/state\"\ndata_root = \"{d}/appdata\"\n\
         cell_root = \"{d}/cells\"\nsystem_keys = \"{d}/keys/system\"\nstore_keys = \"{d}/keys\"\n\
         programs_root = \"{d}/programs\"\n"
    ));
    let platform = Platform::seen(None, None);
    let helper = PathBuf::from("/bin/false");
    Launcher::open(config.unwrap(), platform, helper, Logger::discard()).unwrap()
}

impl Device {
    fn new(tag: &str) -> Device {
        let dir = world::dir(tag);
        let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        let rules = std::fs::read_to_string(RULES).unwrap();
        let mut broker = Broker::builder(Policy::from_toml_str(&rules).unwrap());
        for name in [
            "system.launcher",
            "system.sysdialog",
            "app.km-code-craft.appbuilder",
        ] {
            broker = broker.listen(&dir.join(format!("{name}.sock")), fixed(name));
        }
        let broker = broker.start().unwrap();
        let asked = Arc::new(AtomicUsize::new(0));
        agreeing(connect(&dir, "system.sysdialog"), Arc::clone(&asked));
        let launcher = opened(&dir);
        let admins = Arc::new(Mutex::new(Admins::load(Some(Path::new(RULES)))));
        let life = Lifecycle::new();
        let serving = {
            let socket = dir.join("system.launcher.sock");
            let (launcher, life) = (Arc::clone(&launcher), life.clone());
            std::thread::spawn(move || service::serve(socket, launcher, admins, life))
        };
        Device {
            bus: connect(&dir, "app.km-code-craft.appbuilder"),
            dir,
            launcher,
            asked,
            life,
            serving: Some(serving),
            broker: Some(broker),
        }
    }

    fn installed(&self) -> Vec<String> {
        let apps = self.launcher.list().into_iter();
        apps.map(|a| a.app).collect()
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.launcher.shutdown();
        self.life.request_stop(StopCause::Request);
        drop(self.broker.take());
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A person with an App-Builder: their documents, and the data with the key.
struct Person<'a> {
    device: &'a Device,
    documents: PathBuf,
    data: PathBuf,
}

impl<'a> Person<'a> {
    fn new(device: &'a Device, name: &str) -> Self {
        let own = device.dir.join(name);
        Self {
            device,
            documents: own.join("documents"),
            data: own.join("data"),
        }
    }

    /// The stock app `name` from the template: its project folder.
    fn wishes(&self, name: &str) -> PathBuf {
        let runtime = self.device.dir.join("runtime");
        std::fs::copy("/bin/true", &runtime).unwrap();
        let tr = i18n::translator(Lang::En);
        let plan = templates::make("stock", name, &tr).unwrap();
        kit::start(&self.documents, &runtime, &plan, &[], "stock").unwrap()
    }

    /// The App-Builder's window: `target` is pressed and its work done.
    fn press(&self, s: &mut State, target: Target) {
        let key = || devkey::load_or_create(&self.data);
        // (the launcher answers when it hears the bus; the first call may come before that)
        let install = |p: &Path| loop {
            match package::install(&self.device.bus, p, &key()?) {
                Err(AppError::NoLauncher) => std::thread::sleep(Duration::from_millis(50)),
                done => return done,
            }
        };
        let work = s.act(target).expect("the button does something");
        s.event(run(work, &self.data, &install));
    }
}

#[test]
fn the_second_person_is_offered_another_name() {
    let device = Device::new("names");
    let (anas, leila) = (Person::new(&device, "anas"), Person::new(&device, "leila"));
    let window = |person: &Person, name: &str| {
        let mut s = State::default();
        s.set_project(person.wishes(name).to_str().unwrap());
        person.press(&mut s, Target::Build);
        person.press(&mut s, Target::Install);
        s
    };
    let mut his = window(&anas, "Lager");
    assert_eq!(his.phase, Phase::Installed("local.lager".into()));
    assert_eq!(device.asked.load(Ordering::SeqCst), 1);

    let mut hers = window(&leila, "Lager");
    let taken = AppError::NameTaken {
        name: "Lager".into(),
        offer: "Lager 2".into(),
    };
    assert_eq!(hers.phase, Phase::Failed(taken));
    assert_eq!(
        device.asked.load(Ordering::SeqCst),
        1,
        "nobody is asked in vain"
    );
    leila.press(&mut hers, Target::Rename);
    assert_eq!(hers.phase, Phase::Installed("local.lager-2".into()));
    assert_eq!(device.asked.load(Ordering::SeqCst), 2);
    assert_eq!(device.installed(), ["local.lager", "local.lager-2"]);

    // her next version goes where hers is; his keeps its place
    leila.press(&mut hers, Target::Build);
    leila.press(&mut hers, Target::Install);
    assert_eq!(hers.phase, Phase::Installed("local.lager-2".into()));
    // another project of hers never gets an id one of hers has
    let next = project::check(&leila.wishes("Lager 2")).unwrap();
    assert_eq!(next.id, "local.lager-2-2");
    // and once his app is gone but its data kept, the name is still his
    device.launcher.uninstall("local.lager", true).unwrap();
    let third = window(&Person::new(&device, "omar"), "Lager").phase;
    assert!(
        matches!(third, Phase::Failed(AppError::NameTaken { .. })),
        "{third:?}"
    );
    anas.press(&mut his, Target::Install);
    assert_eq!(his.phase, Phase::Installed("local.lager".into()));
}
