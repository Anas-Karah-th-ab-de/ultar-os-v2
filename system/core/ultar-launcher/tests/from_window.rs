//! What an app asks of the launcher from its window, with the bus policy as shipped and a real broker
//! (OFFEN-PLAN 9.2d): an app of the Store has the person choose a file – only when its signed manifest
//! declares the call and it has a window running – and gets that one file open, no path; the browser has
//! a download shown in its folder, and nothing outside its own areas.

mod common;

use common::{root, wait_state, Collector, World, WAIT};
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::filepick::{Choice, Picked, Purpose};
use ultar_bus::messages::launcher::{
    FileOffer, InstanceState as S, Pick, PickReply, Role, SaveBegin, SaveEnd, ShowFile,
    ERROR_INVALID,
};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_launcher::service::{self, Admins};
use ultar_launcher::Launcher;
use ultar_service::{Lifecycle, StopCause};

const POLICY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../rootfs/etc/ultar/bus-policy.toml"
);
const FILES: &str = "[open]\nschemes = [\"files\"]\nmulti_window = true\n";

/// The launcher on a broker with the shipped policy; its apps are connected by their identities.
struct Desk {
    world: World,
    launcher: Arc<Launcher>,
    out: Collector,
    broker: Option<Broker>,
    life: Lifecycle,
    serving: Option<std::thread::JoinHandle<()>>,
}

impl Desk {
    fn new(tag: &str) -> Desk {
        let mut world = World::new(tag);
        let policy = Policy::from_toml_str(&std::fs::read_to_string(POLICY).unwrap()).unwrap();
        let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        let mut broker = Broker::builder(policy);
        for who in [
            "system.launcher",
            "app.files",
            "app.browser",
            "app.office-suite",
            "app.store.good",
            "app.store.other",
        ] {
            broker = broker.listen(&world.path(&format!("{who}.sock")), fixed(who));
        }
        let broker = broker.start().unwrap();
        let out = Collector::listen(&world.path("out.sock"));
        let (accept, tree): (&[&str], _) = match root() {
            true => (&[], Some(world.fake_group_tree())),
            false => (&["ids", "cell", "groups", "net"], None),
        };
        let areas = world.path("areas");
        let text = world.config_text(accept, tree.as_deref())
            + &format!("areas_root = \"{}\"\n", areas.display());
        let launcher = world.open(&text);
        for area in ["documents", "downloads", "media-pictures"] {
            std::fs::create_dir_all(areas.join(area)).unwrap();
        }
        let admins = Arc::new(Mutex::new(Admins::load(Some(std::path::Path::new(POLICY)))));
        let life = Lifecycle::new();
        let (l, end, socket) = (
            Arc::clone(&launcher),
            life.clone(),
            world.path("system.launcher.sock"),
        );
        let serving = std::thread::spawn(move || service::serve(socket, l, admins, end));
        launcher
            .install(&world.package_args("files", &["window"], FILES, true))
            .unwrap();
        Desk {
            world,
            launcher,
            out,
            broker: Some(broker),
            life,
            serving: Some(serving),
        }
    }

    fn client(&self, who: &str) -> Client {
        let socket = self.world.path(&format!("{who}.sock"));
        Client::connect(&socket, ClientOptions::named(who)).unwrap()
    }

    /// Installs `id` with `[permissions]` `extra` and, when asked, opens its window.
    fn app(&self, id: &str, extra: &str, (system, window): (bool, bool)) {
        let package = self.world.package_args(id, &["window"], extra, system);
        self.launcher.install(&package).unwrap();
        if window {
            self.open(id);
        }
    }

    fn open(&self, id: &str) {
        self.launcher.start(id, Role::Ui, None).unwrap();
        wait_state(&self.launcher, id, Role::Ui, &[S::Running]);
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.world.path("areas").join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// The app `client` asks by path; the person takes `file` (below the areas) in the Files
    /// window: the answer, the address Files was started with and the file.
    fn chooses(
        &self,
        client: &Client,
        (purpose, start): (Purpose, &str),
        file: &str,
    ) -> (Answer, String, PathBuf) {
        let call = Pick {
            purpose,
            start: start.to_owned(),
            by_path: true,
        };
        let started = || {
            let mut lines = self.out.of("app-files");
            lines.retain(|l| l.contains("uri=["));
            lines
        };
        let (asking, before) = (client.clone(), started().len());
        let waiting = std::thread::spawn(move || asking.call_with_fds(&call, &[], WAIT));
        let deadline = std::time::Instant::now() + WAIT;
        while started().len() == before {
            assert!(std::time::Instant::now() < deadline, "Files");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let line = started().pop().unwrap();
        let (_, uri) = line.split_once("uri=[").unwrap();
        let (uri, _) = uri.split_once(']').unwrap();
        let (_, ticket) = uri.split_once("ticket=").unwrap();
        let (ticket, _) = ticket.split_once('&').unwrap();
        let place = self.world.path("areas").join(file);
        let choice = Choice {
            uri: format!("files://{file}"),
            path: place.display().to_string(),
            name: file.rsplit('/').next().unwrap().to_owned(),
        };
        let picked = Picked {
            ticket: ticket.to_owned(),
            choice: Some(choice),
            replace: false,
        };
        self.client("app.files").publish(&picked).unwrap();
        let answer = waiting.join().unwrap();
        // the picker ends once it has answered
        self.launcher.stop("files", Role::Ui).unwrap();
        wait_state(&self.launcher, "files", Role::Ui, &[S::Stopped]);
        (answer, uri.to_owned(), place)
    }

    /// The address Files was started with that contains `part`.
    fn files_address(&self, part: &str) -> String {
        let line = self.out.wait_for("app-files", part).expect("Files");
        let uri = line.split("uri=[").nth(1).unwrap();
        uri.split(']').next().unwrap().to_owned()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.life.request_stop(StopCause::Request);
        self.broker.take();
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}

type Answer = Result<(PickReply, Vec<std::os::fd::OwnedFd>), BusError>;

fn ask(client: &Client, purpose: Purpose) -> Answer {
    let call = Pick {
        purpose,
        start: String::new(),
        by_path: false,
    };
    client.call_with_fds(&call, &[], WAIT)
}

/// The launcher joins the bus a moment later: until then nobody answers `ask`.
fn joined(ask: impl Fn() -> Option<BusError>) {
    let deadline = std::time::Instant::now() + WAIT;
    while matches!(ask(), Some(BusError::Remote(ErrorCode::UnknownService))) {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn denied<T>(answer: Result<T, BusError>) -> bool {
    matches!(answer, Err(BusError::Remote(ErrorCode::PermissionDenied)))
}

#[test]
fn an_app_of_the_store_gets_exactly_the_file_the_person_chose() {
    let desk = Desk::new("pick-store");
    let letter = desk.write("documents/letter.txt", b"dear reader");
    let beside = desk.write("documents/beside.txt", b"not chosen");
    let declares = "[permissions]\nbus = [\"launcher.pick\"]\n";
    desk.app("store.good", declares, (false, false));
    let good = desk.client("app.store.good");
    joined(|| ask(&good, Purpose::Edit).err());
    assert!(denied(ask(&good, Purpose::Edit)), "no window");
    desk.open("store.good");
    // counter-check: an app with a window whose manifest does not declare the call
    desk.app("store.other", "", (false, true));
    let other = desk.client("app.store.other");
    assert!(denied(ask(&other, Purpose::Edit)), "not declared");
    let waiting = std::thread::spawn({
        let good = good.clone();
        move || ask(&good, Purpose::Edit)
    });
    let uri = desk.files_address("pick=edit");
    assert!(
        uri.starts_with("files://documents/?pick=edit&ticket="),
        "{uri}"
    );
    assert!(uri.ends_with("&for=store.good"), "the app is named: {uri}");
    let ticket = uri.split("ticket=").nth(1).unwrap();
    let ticket = ticket.split('&').next().unwrap().to_owned();
    // the compositor learns which window is the choice for which app
    let told = desk.world.path("share/app-pickers.toml");
    assert!(std::fs::read_to_string(&told).unwrap().contains(&ticket));
    let choice = Choice {
        uri: "files://documents/letter.txt".into(),
        path: letter.display().to_string(),
        name: "letter.txt".into(),
    };
    let picked = Picked {
        ticket,
        choice: Some(choice),
        replace: false,
    };
    desk.client("app.files").publish(&picked).unwrap();
    let (reply, mut fds) = waiting.join().unwrap().unwrap();
    assert_eq!((reply.name.as_deref(), fds.len()), (Some("letter.txt"), 1));
    let file = std::fs::File::from(fds.remove(0));
    saves_into_that_file_alone(&good, file, (&letter, &beside));
}

/// Ultar Office works with paths (OFFEN-PLAN 9.2d): a file of its own areas is named to it as its
/// cell shows it, a new one is offered there only and made by nobody else; any other file comes
/// open for reading, as for every app.
#[test]
fn an_app_that_works_with_paths_learns_the_place_only_in_its_own_areas() {
    let desk = Desk::new("pick-path");
    let grants = "[permissions]\nfiles = [\"documents:rw\", \"downloads\", \"trash:rw\"]\n\
                  bus = [\"launcher.pick\"]\n";
    desk.app("office-suite", grants, (true, true));
    let office = desk.client("app.office-suite");
    joined(|| ask(&office, Purpose::Folder).err());
    let choose = |purpose, start: &str, file: &str| desk.chooses(&office, (purpose, start), file);
    // "save as": only the writable areas are offered, the place is named, nothing is made
    let start = "files://documents/Brief.docx";
    let (answer, uri, place) = choose(Purpose::Save, start, "documents/Brief.docx");
    assert!(uri.ends_with("&for=office-suite&in=documents"), "{uri}");
    let (reply, fds) = answer.unwrap();
    assert_eq!((reply.name.as_deref(), fds.len()), (Some("Brief.docx"), 0));
    let shown = reply.path.unwrap();
    assert!(shown.ends_with("areas/documents/Brief.docx"), "{shown}");
    assert!(!place.exists(), "the app makes its file itself");
    let (answer, ..) = choose(Purpose::Save, start, "media-pictures/Brief.docx");
    let refused = BusError::Remote(ErrorCode::Service(ERROR_INVALID));
    assert_eq!(answer.unwrap_err().to_string(), refused.to_string());
    // "open": every place is offered; a file outside the own areas comes open, without a place
    desk.write("documents/Brief.docx", b"letter");
    let (answer, uri, _) = choose(Purpose::Edit, "", "documents/Brief.docx");
    assert!(uri.ends_with("&for=office-suite"), "{uri}");
    let (reply, fds) = answer.unwrap();
    let shown = reply.path.unwrap();
    assert!(shown.ends_with("areas/documents/Brief.docx") && fds.is_empty());
    desk.write("media-pictures/a.png", b"picture");
    let (answer, ..) = choose(Purpose::File, "", "media-pictures/a.png");
    let (reply, mut fds) = answer.unwrap();
    assert_eq!((reply.name.as_deref(), reply.path), (Some("a.png"), None));
    let mut file = std::fs::File::from(fds.remove(0));
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"picture");
    assert!(file.write_all(b"x").is_err(), "for reading only");
    let (answer, ..) = choose(Purpose::Edit, "", "documents/gone.docx");
    assert!(answer.is_err());
}

/// It offers what it opened or saves for "continue on another device" (OFFEN-PLAN 6.4): the file
/// by its place and its open descriptor, and the place the person chose to save at before the file
/// is there – nothing outside its areas, no place nobody chose.
#[test]
fn an_app_that_works_with_paths_offers_what_it_shows_by_its_place() {
    let desk = Desk::new("offer-path");
    let grants = "[permissions]\nfiles = [\"documents:rw\"]\n\
                  bus = [\"launcher.pick\", \"launcher.file_offer\"]\n";
    desk.app("office-suite", grants, (true, true));
    let office = desk.client("app.office-suite");
    joined(|| ask(&office, Purpose::Folder).err());
    let offer = |place: &str, file: Option<&PathBuf>| {
        let call = FileOffer {
            service: "system.mesh".into(),
            draft: None,
            place: Some(place.to_owned()),
        };
        let file = file.map(|path| std::fs::File::open(path).unwrap());
        let fds: Vec<_> = file.iter().map(|file| file.as_fd()).collect();
        let offered = office.call_with_fds(&call, &fds, WAIT);
        offered.ok().map(|(offer, _)| offer.name)
    };
    let new = "files://documents/New.docx";
    assert_eq!(offer(new, None), None, "nobody chose it");
    let start = (Purpose::Save, new);
    let (answer, ..) = desk.chooses(&office, start, "documents/New.docx");
    assert!(answer.unwrap().0.path.is_some());
    assert_eq!(offer(new, None).as_deref(), Some("New.docx"));
    let letter = desk.write("documents/a letter.docx", b"letter");
    let place = "files://documents/a%20letter.docx";
    let named = offer(place, Some(&letter));
    assert_eq!(named.as_deref(), Some("a letter.docx"));
    assert_eq!(offer(place, None), None, "no file, no choice");
    assert_eq!(offer(new, Some(&letter)), None, "another file than it says");
    let picture = desk.write("media-pictures/a.png", b"picture");
    assert_eq!(offer("files://media-pictures/a.png", Some(&picture)), None);
}

/// The app reads the file it got and saves into it, whole; another file of the same folder is not
/// its own.
fn saves_into_that_file_alone(
    good: &Client,
    mut file: std::fs::File,
    (letter, beside): (&PathBuf, &PathBuf),
) {
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    assert_eq!(text, "dear reader");
    let proof = |f: &std::fs::File| good.call_with_fds(&SaveBegin, &[f.as_fd()], WAIT);
    let stranger = std::fs::File::open(beside).unwrap();
    assert!(proof(&stranger).is_err());
    let (begun, mut copy) = proof(&file).unwrap();
    let mut copy = std::fs::File::from(copy.remove(0));
    copy.write_all(b"changed").unwrap();
    let ticket = begun.ticket;
    let end = SaveEnd { ticket, keep: true };
    assert!(good.call(&end, WAIT).unwrap().saved);
    assert_eq!(std::fs::read(letter).unwrap(), b"changed");
    assert_eq!(std::fs::read(beside).unwrap(), b"not chosen");
}

#[test]
fn a_file_of_the_apps_own_area_is_shown_in_its_folder_and_no_other() {
    let desk = Desk::new("show-file");
    desk.write("downloads/a b.pdf", b"%PDF");
    desk.write("documents/letter.txt", b"dear reader");
    let grants = "[permissions]\nfiles = [\"downloads:rw\"]\nbus = [\"launcher.show_file\"]\n";
    desk.app("browser", grants, (true, true));
    let browser = desk.client("app.browser");
    let show = |place: &str| {
        let place = place.to_owned();
        browser.call(&ShowFile { place }, WAIT)
    };
    joined(|| show("/areas/downloads/none").err());
    let link = desk.world.path("areas/downloads/link.txt");
    std::os::unix::fs::symlink(desk.world.path("areas/documents/letter.txt"), link).unwrap();
    std::fs::create_dir(desk.world.path("areas/downloads/folder")).unwrap();
    for bad in [
        "/areas/downloads/none.pdf",
        "/areas/downloads/link.txt",
        "/areas/downloads/folder",
        "/areas/downloads/../documents/letter.txt",
        "/areas/documents/letter.txt",
        "files://documents/letter.txt",
        "/etc/passwd",
        "",
    ] {
        let refused = BusError::Remote(ErrorCode::Service(ERROR_INVALID));
        let said = show(bad).unwrap_err();
        assert_eq!(said.to_string(), refused.to_string(), "{bad}");
    }
    assert!(desk.out.of("app-files").is_empty(), "Files was not started");
    assert!(show("/areas/downloads/a b.pdf").unwrap().shown);
    let uri = desk.files_address("downloads");
    assert_eq!(uri, "files://downloads/a%20b.pdf?action=show");
    // counter-check: without a window nothing comes to the screen
    desk.launcher.stop("browser", Role::Ui).unwrap();
    wait_state(&desk.launcher, "browser", Role::Ui, &[S::Stopped]);
    assert!(denied(show("/areas/downloads/a b.pdf")));
}
