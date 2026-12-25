//! A new person, a new shell (`docs/archiv/architecture/adr-personen.md`, OFFEN-PLAN 1.6), end to end on
//! Linux: the real compositor (headless), the real bus and the loop the desktop program runs
//! ([`run`]). For each person who comes in front the shell starts anew and says so once it is
//! drawn; what an app opened is remembered for whoever was in front then, a removed account
//! leaves nothing beside the shell, and the helper's calls (`shell.places`) are answered by the
//! shell of whoever is in front.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::launcher::FileUsed;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::shell::ShellPerson;
use ultar_bus::messages::shell_places::Places;
use ultar_bus::{
    Broker, Client, ClientOptions, FixedIdentity, Identity, Policy, TypedSubscription,
};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::desktop::run;
use ultar_desktop::app::Options;
use ultar_surface::proto::Rights;

const LIMIT: Duration = Duration::from_secs(20);

struct World {
    comp: Compositor,
    dir: PathBuf,
    /// The session service, the launcher and the account service.
    services: Client,
    /// Whose desktop the shell says it shows.
    shown: TypedSubscription<ShellPerson>,
    _broker: Broker,
}

fn world() -> World {
    let dir = std::env::temp_dir().join(format!("udesk-person-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (a, _b) = UnixStream::pair().unwrap();
    let mut rights = RightsTable::default();
    rights.grant(ultar_compositor::server::peer_of(&a).uid, Rights::ALL);
    let config = Config {
        rights,
        inline_only: true,
        cursor: false,
        lang: ultar_ui::Lang::En,
        // (one person follows the other behind the lock, which waits for the new desktop)
        start_locked: true,
        ..Config::default()
    };
    let output = Box::new(Headless::new(&[(1280, 800)]));
    let mut comp = Compositor::new(config, output, Box::new(MonotonicClock::default()));
    let listener = UnixListener::bind(dir.join("c.sock")).unwrap();
    comp.set_listener(listener).unwrap();
    let bus = dir.join("bus.sock");
    let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&bus, identity)
        .start()
        .unwrap();
    let services = Client::connect(&bus, ClientOptions::named("services")).unwrap();
    let shown = services.subscribe::<ShellPerson>().unwrap();
    World {
        comp,
        dir,
        services,
        shown,
        _broker: broker,
    }
}

impl World {
    /// Serves the shell until `done`.
    fn until(&mut self, what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < LIMIT, "never: {what}");
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    /// `user` comes in front (nobody: `None`); waits for their desktop.
    fn in_front(&mut self, user: Option<&str>) {
        let state = SessionState {
            user: user.map(str::to_owned),
            signed_in: user.into_iter().map(str::to_owned).collect(),
        };
        self.services.publish(&state).unwrap();
        let start = Instant::now();
        loop {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
            if let Ok(Some(shown)) = self.shown.try_recv() {
                assert_eq!(shown.user.as_deref(), user, "nobody else's desktop shows");
                return;
            }
            assert!(start.elapsed() < LIMIT, "no desktop for {user:?}");
        }
    }

    /// The helper asks where the windows stand: a shell answers.
    fn places(&mut self) {
        let bus = self.dir.join("bus.sock");
        let helper = std::thread::spawn(move || {
            let client = Client::connect(&bus, ClientOptions::named("helper")).unwrap();
            let start = Instant::now();
            while let Err(error) = client.call(&Places {}, Duration::from_secs(5)) {
                assert!(start.elapsed() < LIMIT, "{error}");
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        self.until("the shell answers", || helper.is_finished());
        helper.join().unwrap();
    }

    /// An app of the person in front opened `name` (as the launcher says it).
    fn opened(&self, name: &str) {
        let used = FileUsed {
            app: "editor".into(),
            uri: format!("files://documents/{name}"),
            name: name.into(),
            gone: false,
        };
        self.services.publish(&used).unwrap();
    }
}

/// What the shell keeps for `user`.
fn kept(dir: &Path, user: &str) -> String {
    let file = dir.join("state").join(user).join("history.json");
    std::fs::read_to_string(file).unwrap_or_default()
}

#[test]
fn every_person_has_a_shell_of_their_own() {
    let mut w = world();
    let options = Options {
        compositor: w.dir.join("c.sock"),
        bus: Some(w.dir.join("bus.sock")),
        lang: ultar_i18n::Lang::En,
        light: false,
        bar: None,
        state: Some(w.dir.join("state")),
        desk_folder: None,
        areas: None,
    };
    let stop = Arc::new(AtomicBool::new(false));
    let ends = stop.clone();
    let shell = std::thread::spawn(move || {
        run(&options, "", &|| ends.load(Ordering::SeqCst)).unwrap();
    });
    w.in_front(None);
    w.in_front(Some("anas"));
    w.places();
    w.opened("secret.odt");
    let dir = w.dir.clone();
    w.until("it is remembered for him", || {
        kept(&dir, "anas").contains("secret.odt")
    });
    // he signs out, and she signs in: her shell knows nothing of his files
    w.in_front(None);
    w.in_front(Some("leila"));
    w.places();
    w.opened("plan.txt");
    w.until("it is remembered for her", || {
        kept(&dir, "leila").contains("plan.txt")
    });
    assert!(!kept(&dir, "leila").contains("secret.odt"));
    assert!(!kept(&dir, "anas").contains("plan.txt"));
    // changed over directly, he has his own again
    w.in_front(Some("anas"));
    w.opened("more.txt");
    w.until("his own go on", || kept(&dir, "anas").contains("more.txt"));
    assert!(kept(&dir, "anas").contains("secret.odt"));
    // her account is removed: nothing of hers stays beside the shell
    let names = vec!["leila".to_owned()];
    w.services.publish(&RemovedAccounts { names }).unwrap();
    w.until("hers are gone", || !dir.join("state/leila").exists());
    assert!(kept(&dir, "anas").contains("more.txt"));
    stop.store(true, Ordering::SeqCst);
    w.until("the shell ends", || shell.is_finished());
    shell.join().unwrap();
}
