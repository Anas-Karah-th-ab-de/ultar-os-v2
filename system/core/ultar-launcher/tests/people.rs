//! One person at a time (OFFEN-PLAN 1.6, `docs/archiv/architecture/adr-personen.md`) through the
//! launcher and its cells: what a person's apps wrote, what the person allowed and shared is
//! there again when they come back, and never there for somebody else.

mod common;

use common::{Collector, World};
use std::sync::Arc;
use ultar_bus::messages::account_local::RemoveData;
use ultar_bus::messages::launcher::{PersonFront, PersonOutcome as P, PersonRemove, Role};
use ultar_bus::messages::settings::SettingValue;
use ultar_launcher::error::LaunchError;
use ultar_launcher::open::Opening;
use ultar_launcher::Launcher;

const FILES: &str = "app.files";

fn front(user: &str, uid: u32) -> PersonFront {
    PersonFront {
        user: user.into(),
        uid: Some(uid),
        owner: Some(1000),
    }
}

fn anas() -> PersonFront {
    front("anas", 1000)
}

fn leila() -> PersonFront {
    front("leila", 1002)
}

fn config(world: &World) -> String {
    // (no made-up group tree: it would go on naming the processes that ended; without root the
    // files group cannot be given and the areas stay the user's own)
    let (accept, group): (&[&str], u32) = if common::root() {
        (&["groups"], 836)
    } else {
        (&["ids", "cell", "groups", "net"], ultar_sys::gid())
    };
    let text = world.config_text(accept, None);
    let text = text.replace(
        "max_running = 8",
        &format!("max_running = 8\nareas_group = {group}"),
    );
    let d = world.dir.display();
    format!("{text}areas_root = \"{d}/areas\"\npeople_root = \"{d}/people\"\n")
}

struct Seat {
    world: World,
    launcher: Arc<Launcher>,
    out: Collector,
    read: usize,
}

const NOTES: &str = "[open]\nschemes = [\"trash\"]\n[permissions]\nfiles = [\"documents:rw\"]\n";

impl Seat {
    /// A device with the notes app; nobody signed in yet.
    fn new(tag: &str) -> Self {
        let mut world = World::new(tag);
        let out = Collector::listen(&world.path("out.sock"));
        let text = config(&world);
        let launcher = world.open(&text);
        let viewer = world.package_args("viewer", &["notes"], NOTES, true);
        launcher.install(&viewer).unwrap();
        Self {
            world,
            launcher,
            out,
            read: 0,
        }
    }

    /// The launcher ends and starts again.
    fn restart(&mut self) {
        self.world.close();
        let text = config(&self.world);
        self.launcher = self.world.open(&text);
    }

    /// Starts the notes app, which writes `note` when it is not empty; the notes it finds in
    /// its own data and in the documents.
    fn notes(&mut self, note: &str) -> (String, String) {
        let opening = Opening {
            uri: (!note.is_empty()).then(|| format!("trash:///{note}")),
            ..Opening::default()
        };
        let (launcher, app) = (&self.launcher, "viewer");
        launcher.start_opening(app, Role::Ui, &opening).unwrap();
        let deadline = std::time::Instant::now() + common::WAIT;
        loop {
            let lines = self.out.of("app-viewer");
            let mut said = lines
                .iter()
                .filter(|l| l.starts_with("NOTES "))
                .skip(self.read);
            if let Some(line) = said.next() {
                self.read += 1;
                let part = |name: &str| {
                    let rest = line.split_once(&format!("{name}=[")).unwrap().1;
                    rest.split_once(']').unwrap().0.to_owned()
                };
                return (part("data"), part("documents"));
            }
            assert!(std::time::Instant::now() < deadline, "the app said nothing");
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }

    /// (Without a cell there is no `/areas`.)
    fn both(notes: &str) -> (String, String) {
        let documents = if common::root() { notes } else { "" };
        (notes.to_owned(), documents.to_owned())
    }

    fn exists(&self, at: &str) -> bool {
        std::fs::symlink_metadata(self.world.path(at)).is_ok()
    }
}

#[test]
fn what_one_person_leaves_the_next_never_sees() {
    let mut seat = Seat::new("people");
    assert_eq!(seat.launcher.person_front(&anas()), P::Done);
    assert_eq!(seat.notes("note-a"), Seat::both("note-a"));
    // signing out ends the app; until somebody is in front nothing starts
    let ended = seat.launcher.person_end();
    assert_eq!((ended.ended, ended.left), (1, 0));
    assert!(seat.launcher.list().iter().all(|a| a.instances.is_empty()));
    let start = |seat: &Seat| seat.launcher.start("viewer", Role::Ui, None);
    assert_eq!(start(&seat), Err(LaunchError::Nobody));
    // the other person: nothing of the first, in the app's data as in the documents
    assert_eq!(seat.launcher.person_front(&leila()), P::Done);
    assert_eq!(seat.notes(""), Seat::both(""));
    // she switches without signing out first: her app is ended on the way
    assert_eq!(seat.launcher.person_front(&anas()), P::Done);
    assert_eq!(seat.notes(""), Seat::both("note-a"));
    seat.launcher.person_end();
    assert_eq!(seat.launcher.person_front(&leila()), P::Done);
    assert_eq!(seat.notes("note-b"), Seat::both("note-b"));
    // the launcher starts again: whose files these are is known, but nobody is in front
    seat.restart();
    assert_eq!(start(&seat), Err(LaunchError::Nobody));
    assert_eq!(seat.launcher.person_front(&leila()), P::Done);
    assert_eq!(seat.notes(""), Seat::both("note-b"));
    seat.launcher.person_end();
    assert_eq!(seat.launcher.person_front(&anas()), P::Done);
    assert_eq!(seat.notes(""), Seat::both("note-a"));
}

#[test]
fn what_lay_there_before_belongs_to_the_first_administrator() {
    let mut seat = Seat::new("people-old");
    // a device from before: nobody told apart, files and data of its one person
    assert_eq!(seat.launcher.person_none(), P::Done);
    assert_eq!(seat.notes("note-old"), Seat::both("note-old"));
    // the second account signs in first after the update (what still runs is ended)
    assert_eq!(seat.launcher.person_front(&leila()), P::Done);
    assert_eq!(seat.notes(""), Seat::both(""));
    assert_eq!(seat.launcher.person_front(&anas()), P::Done);
    assert_eq!(seat.notes(""), Seat::both("note-old"));
}

/// Found on the device (25.12.2026): apps started at the sign-in screen of a new installation,
/// on whatever lay there. They belong to somebody's session: until the first person signed in
/// none starts, whoever asks – unless nobody has an account and could.
#[test]
fn a_new_device_starts_nothing_before_the_first_person_signed_in() {
    let mut seat = Seat::new("people-new");
    let start = |seat: &Seat| seat.launcher.start("viewer", Role::Ui, None);
    assert_eq!(start(&seat), Err(LaunchError::Nobody));
    // no account at all: apps start, until somebody signs in and has what lies there
    assert_eq!(seat.launcher.person_none(), P::Done);
    assert_eq!(seat.notes("note-x"), Seat::both("note-x"));
    seat.restart();
    assert_eq!(start(&seat), Err(LaunchError::Nobody), "it is said anew");
    assert_eq!(seat.launcher.person_none(), P::Done);
    assert_eq!(seat.notes(""), Seat::both("note-x"));
    assert_eq!(seat.launcher.person_front(&anas()), P::Done);
    assert_eq!(seat.notes(""), Seat::both("note-x"));
    // now it is somebody's: signed out or after a new start nothing starts without a person
    assert_eq!(seat.launcher.person_none(), P::Unknown);
    seat.launcher.person_end();
    assert_eq!(seat.launcher.person_none(), P::Unknown);
    assert_eq!(start(&seat), Err(LaunchError::Nobody));
    seat.restart();
    assert_eq!(seat.launcher.person_none(), P::Unknown);
    assert_eq!(start(&seat), Err(LaunchError::Nobody));
}

#[test]
fn who_is_not_known_never_comes_in_front() {
    let seat = Seat::new("people-who");
    let unnamed = |user: &str| PersonFront {
        user: user.into(),
        uid: None,
        owner: None,
    };
    // the account service did not say who this is, or whose the files of before are
    assert_eq!(seat.launcher.person_front(&unnamed("anas")), P::Unknown);
    let no_owner = PersonFront {
        owner: None,
        ..leila()
    };
    assert_eq!(seat.launcher.person_front(&no_owner), P::Unknown);
    assert_eq!(seat.launcher.person_front(&anas()), P::Done);
    seat.launcher.person_end();
    // the same person comes back by name; nobody else does
    assert_eq!(seat.launcher.person_front(&unnamed("leila")), P::Unknown);
    let start = || seat.launcher.start("viewer", Role::Ui, None);
    assert_eq!(start(), Err(LaunchError::Nobody));
    assert_eq!(seat.launcher.person_front(&unnamed("anas")), P::Done);
    assert!(start().is_ok());
    // no path, no app's user id, not root
    for (user, uid) in [("../x", 1002), ("", 1002), ("leila", 20000), ("leila", 0)] {
        let call = front(user, uid);
        assert_eq!(seat.launcher.person_front(&call), P::Unknown, "{call:?}");
    }
    assert!(start().is_ok(), "the person in front is not disturbed");
}

#[test]
fn rights_and_shares_are_each_persons_own() {
    let mut seat = Seat::new("people-own");
    let extra = "[permissions]\nnetwork = \"ask\"\n";
    let game = seat.world.package("store.good", "1.0.0", extra, false);
    seat.launcher.install(&game).unwrap();
    seat.launcher.person_front(&anas());
    let grant = |seat: &Seat| {
        let reply = seat.launcher.set_permission("store.good", "network", true);
        assert!(reply.unwrap().granted);
    };
    let granted = |seat: &Seat| {
        let permissions = seat.launcher.permissions("store.good").unwrap();
        permissions.declared[0].granted
    };
    grant(&seat);
    let brief = seat.world.path("areas/documents/brief.txt");
    std::fs::write(brief, b"for the other device").unwrap();
    let share = |place: &str| seat.launcher.share_add(FILES, place, "mesh:dev1");
    share("files://documents/brief.txt").unwrap();
    // the next person allowed nothing and shares nothing
    seat.launcher.person_end();
    assert_eq!(seat.launcher.person_front(&leila()), P::Done);
    assert!(!granted(&seat), "what one person allows, another did not");
    assert!(seat.launcher.share_list().is_empty());
    // what she takes back is taken back for her alone – also over a restart
    grant(&seat);
    seat.launcher
        .set_permission("store.good", "network", false)
        .unwrap();
    seat.restart();
    assert_eq!(seat.launcher.person_front(&anas()), P::Done);
    assert!(granted(&seat));
    assert_eq!(seat.launcher.share_list().len(), 1);
    // an app somebody installs while another is away: she has what an installation gives
    seat.launcher.uninstall("store.good", false).unwrap();
    seat.launcher.install(&game).unwrap();
    grant(&seat);
    assert_eq!(seat.launcher.person_front(&leila()), P::Done);
    assert!(!granted(&seat));
}

#[test]
fn an_ended_pairing_ends_the_shares_of_everybody() {
    let mut seat = Seat::new("people-parting");
    for who in [anas(), leila()] {
        assert_eq!(seat.launcher.person_front(&who), P::Done);
        let brief = seat.world.path("areas/documents/brief.txt");
        std::fs::write(brief, who.user.as_bytes()).unwrap();
        for target in ["mesh:dev1", "mesh:dev2"] {
            let place = "files://documents/brief.txt";
            seat.launcher.share_add(FILES, place, target).unwrap();
        }
        seat.launcher.person_end();
    }
    // nobody is in front, and the launcher starts again after it heard of it
    let gone = |seat: &Seat, device: &str| {
        let ended = seat.launcher.peer_gone("system.mesh", &[device.to_owned()]);
        ended.unwrap()
    };
    assert_eq!(gone(&seat, "dev1"), 2);
    seat.restart();
    for who in [anas(), leila()] {
        assert_eq!(seat.launcher.person_front(&who), P::Done);
        let shares = seat.launcher.share_list();
        assert_eq!(shares.len(), 1, "{}", who.user);
        assert_eq!(shares[0].target, "mesh:dev2");
    }
    // one of them is in front: the other one's go as well
    assert_eq!(gone(&seat, "dev2"), 2);
    assert!(seat.launcher.share_list().is_empty());
    assert_eq!(seat.launcher.person_front(&anas()), P::Done);
    assert!(seat.launcher.share_list().is_empty());
}

#[test]
fn an_app_is_removed_for_everybody_with_its_data() {
    let mut seat = Seat::new("people-app");
    seat.launcher.person_front(&anas());
    seat.notes("note-a");
    seat.launcher.person_front(&leila());
    seat.notes("note-b");
    assert!(seat.exists("people/1000/appdata/viewer/note-a"));
    seat.launcher.uninstall("viewer", false).unwrap();
    assert!(!seat.exists("appdata/viewer"));
    assert!(!seat.exists("people/1000/appdata/viewer"));
    // the files both wrote with it stay
    if common::root() {
        assert!(seat.exists("people/1000/areas/documents/note-a"));
        assert!(seat.exists("areas/documents/note-b"));
    }
    // counter-check: "keep the data" keeps it for everybody
    let viewer = seat.world.package_args("viewer", &["notes"], NOTES, true);
    seat.launcher.install(&viewer).unwrap();
    seat.notes("note-c");
    seat.launcher.person_front(&anas());
    seat.launcher.uninstall("viewer", true).unwrap();
    assert!(seat.exists("people/1002/appdata/viewer/note-c"));
}

fn remove(uid: u32, data: RemoveData) -> PersonRemove {
    PersonRemove {
        uid,
        name: "ليلى K/.".into(),
        data,
        heir: Some(1000),
    }
}

fn gone(seat: &Seat, at: &str) -> bool {
    let at = at.to_owned();
    common::wait_until_ok(|| !seat.exists(&at))
}

/// Two people with files; the first is in front.
fn two(tag: &str) -> Seat {
    let mut seat = Seat::new(tag);
    seat.launcher.person_front(&anas());
    seat.notes("note-a");
    seat.launcher.person_front(&leila());
    seat.notes("note-b");
    for at in ["documents/brief.txt", "media-pictures/cat.png"] {
        std::fs::write(seat.world.path("areas").join(at), b"hers").unwrap();
    }
    seat
}

#[test]
fn a_removed_persons_files_go_or_are_handed_on() {
    let seat = two("people-gone");
    let call = |seat: &Seat, uid, data| seat.launcher.person_remove(&remove(uid, data));
    // whoever is in front is not removed
    assert_eq!(call(&seat, 1002, RemoveData::Delete), P::InFront);
    seat.launcher.person_front(&anas());
    assert_eq!(call(&seat, 1002, RemoveData::Delete), P::Done);
    assert!(gone(&seat, "people/1002"));
    assert!(seat.exists("appdata/viewer/note-a"), "only hers");
    assert_eq!(
        call(&seat, 1002, RemoveData::Delete),
        P::Done,
        "asked again"
    );

    let seat = two("people-kept");
    seat.launcher.person_front(&anas());
    let german = SettingValue::Text("de".into());
    seat.launcher.follow_setting("region.language", &german);
    assert_eq!(call(&seat, 1002, RemoveData::Keep), P::Done);
    let kept = "areas/documents/Dateien von ليلى K";
    assert!(seat.exists(&format!("{kept}/Dokumente/brief.txt")));
    assert!(seat.exists(&format!("{kept}/Bilder/cat.png")));
    assert!(gone(&seat, "people/1002"), "the app data goes");
    let mut below = std::fs::read_dir(seat.world.path(kept)).unwrap();
    assert!(below.all(|e| e.unwrap().file_name() != "appdata"));
    // a new account never gets the number; were it asked for, it would find nothing
    assert_eq!(seat.launcher.person_front(&leila()), P::Done);
    assert!(!seat.exists("areas/documents/brief.txt"));
}

/// A file somebody's app wrote long ago, as the user the app is.
fn long_ago(seat: &Seat, at: &str, text: &str) {
    let path = seat.world.path(at);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    let age = std::time::Duration::from_secs(40 * 86_400);
    file.set_modified(std::time::SystemTime::now() - age)
        .unwrap();
    if common::root() {
        std::os::unix::fs::chown(&path, Some(20_001), None).unwrap();
    }
}

/// The clean-ups a person switched on take what their apps wrote and nothing of anybody else.
#[test]
fn a_clean_up_takes_only_the_old_files_of_the_person_in_front() {
    let seat = Seat::new("people-clean");
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    // (the files come today: they are looked at in a hundred days)
    let now = since.unwrap().as_secs() + 100 * 86_400;
    let record = format!("[Trash Info]\nPath=x\nDeletionDate={}\n", now - 40 * 86_400);
    let old = |of: &str| {
        long_ago(&seat, &format!("areas/downloads/{of}.iso"), "old");
        long_ago(&seat, &format!("areas/trash/files/{of}"), "old");
        long_ago(&seat, &format!("areas/trash/info/{of}.trashinfo"), &record);
    };
    let clean = |uid| {
        let downloads = seat.launcher.clean_downloads_due(uid, now);
        (downloads, seat.launcher.auto_clean_due(uid, now).0)
    };
    seat.launcher.person_front(&anas());
    old("his");
    seat.launcher.person_front(&leila());
    old("hers");
    assert_eq!(clean(1002), (0, 0), "off until she wants it");
    for key in ["storage.clean_downloads", "privacy.auto_clean.trash"] {
        seat.launcher.follow_setting(key, &SettingValue::Flag(true));
    }
    assert_eq!(clean(1000), (0, 0), "he is not in front");
    assert_eq!(clean(1002), (1, 1));
    for at in [
        "downloads/{}.iso",
        "trash/files/{}",
        "trash/info/{}.trashinfo",
    ] {
        let at = |of: &str| at.replace("{}", of);
        assert!(seat.exists(&format!("people/1000/areas/{}", at("his"))));
        assert!(!seat.exists(&format!("areas/{}", at("hers"))));
    }
    // she left: nothing goes until somebody is in front again
    old("hers");
    seat.launcher.person_end();
    assert_eq!(clean(1002), (0, 0));
}
