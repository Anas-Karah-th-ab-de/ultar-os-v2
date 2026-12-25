//! What a document app tells the device mesh about its window (OFFEN-PLAN 6.4): the file it shows,
//! a draft of what is not saved once it rests, nothing when nothing can go on – and nothing any
//! more when the window goes. Launcher and mesh are stand-ins on a real broker.
#![allow(clippy::unwrap_used)]

use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::launcher::{FileOffer, Offer};
use ultar_bus::messages::mesh::{Activity, Done, SetActivity};
use ultar_bus::{Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy};
use ultar_pick::{first_change, opened, Continued, Showing, DRAFT_REST, DRAFT_SOON, SETTLED};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.mesh"
register = ["mesh"]

[[rule]]
identity = "app.editor"
call     = ["launcher.file_offer", "mesh.set_activity"]
pass_fd  = ["launcher.file_offer"]
"#;

const APP: &str = "org.ultar.editor";

struct World {
    dir: PathBuf,
    app: Client,
    told: Receiver<SetActivity>,
    offered: Receiver<(FileOffer, usize)>,
    /// So many of the next offers the launcher answers too late.
    busy: Arc<AtomicU32>,
    _services: [Client; 2],
    broker: Option<Broker>,
}

impl World {
    /// The launcher takes every offer but one of a file called `refused`.
    fn new(tag: &str) -> World {
        let dir = std::env::temp_dir().join(format!("ultar-pick-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
            .listen(&dir.join("launcher"), fixed("system.launcher"))
            .listen(&dir.join("mesh"), fixed("system.mesh"))
            .listen(&dir.join("app"), fixed("app.editor"))
            .start()
            .unwrap();
        let client = |name: &str| {
            Client::connect(&dir.join(name), ClientOptions::named("continued")).unwrap()
        };
        let (launcher, mesh) = (client("launcher"), client("mesh"));
        let (offers, tells) = (launcher.register("launcher"), mesh.register("mesh"));
        let (offers, tells) = (offers.unwrap(), tells.unwrap());
        let (tell, told) = channel();
        std::thread::spawn(move || {
            tells.run(|request| {
                let _ = tell.send(request.decode::<SetActivity>().unwrap());
                let _ = request.reply(&Done { ok: true });
            })
        });
        let (offer, offered) = channel();
        let busy = Arc::new(AtomicU32::new(0));
        let late = busy.clone();
        std::thread::spawn(move || {
            let mut number = 0;
            offers.run(|mut request| {
                let call = request.decode::<FileOffer>().unwrap();
                let fds = request.take_fds().len();
                let refused = call.place.as_deref() == Some("files://documents/refused");
                let _ = offer.send((call, fds));
                let one_less = |n: u32| n.checked_sub(1);
                if (late.fetch_update(Ordering::SeqCst, Ordering::SeqCst, one_less)).is_ok() {
                    std::thread::sleep(Duration::from_millis(400));
                }
                if refused {
                    let _ = request.fail(ErrorCode::PermissionDenied);
                    return;
                }
                number += 1;
                let (offer, name) = (format!("offer{number}"), String::new());
                let _ = request.reply(&Offer { offer, name });
            })
        });
        World {
            app: client("app"),
            dir,
            told,
            offered,
            busy,
            _services: [launcher, mesh],
            broker: Some(broker),
        }
    }

    /// The next word the mesh hears, and that there is no other.
    fn word(&self) -> SetActivity {
        let word = self.told.recv_timeout(Duration::from_secs(10)).unwrap();
        self.silence();
        word
    }

    fn silence(&self) {
        let more = self.told.recv_timeout(Duration::from_millis(150));
        assert!(more.is_err(), "{more:?}");
    }

    fn file(&self, name: &str) -> File {
        let path = self.dir.join(name);
        std::fs::write(&path, b"saved").unwrap();
        File::open(path).unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn shows<'a>(title: &'a str, place: &'a str, file: Option<&'a str>) -> Showing<'a> {
    Showing {
        title,
        place: Some(place),
        file,
        unsaved: None,
    }
}

fn activity(title: &str, place: &str, file: &str) -> Option<Activity> {
    Some(Activity {
        app: APP.to_owned(),
        title: title.to_owned(),
        uri: Some(place.to_owned()),
        file: Some(file.to_owned()),
    })
}

#[test]
fn a_window_tells_its_file_its_draft_and_when_nothing_can_go_on() {
    let w = World::new("window");
    let mut said = Continued::new(APP);
    let (file, at) = (w.file("a.txt"), Duration::from_millis);
    let open = || file.try_clone().ok();
    let no = || panic!("no draft");
    // an empty window: the word of an earlier one with its number ends
    let empty = || shows("New", "files:///#line=1", None);
    said.tell(&w.app, at(0), empty(), || None, no);
    let nothing = SetActivity {
        activity: None,
        window: Some(std::process::id()),
    };
    assert_eq!(w.word(), nothing);
    // a saved file: offered once, told once
    let a = |line: &'static str| shows("a.txt", line, Some("a"));
    for now in [10, 20, 30] {
        said.tell(&w.app, at(now), a("files:///#line=1"), open, no);
    }
    let told = activity("a.txt", "files:///#line=1", "offer1");
    assert_eq!(w.word().activity, told);
    // the person goes on reading: the place counts once they stay there
    said.tell(&w.app, at(100), a("files:///#line=9"), open, no);
    w.silence();
    said.tell(&w.app, at(100) + SETTLED, a("files:///#line=9"), open, no);
    let told = activity("a.txt", "files:///#line=9", "offer1");
    assert_eq!(w.word().activity, told);
    // a new text with changes: what was said is about the other file; then it goes as a draft
    let new = Showing {
        unsaved: Some(first_change() + 1),
        ..empty()
    };
    said.tell(&w.app, at(2_000), new, || None, no);
    assert_eq!(w.word().activity, None);
    let text = || Some(("New.txt".to_owned(), b"typed".to_vec()));
    said.tell(&w.app, at(2_000) + DRAFT_REST, new, || None, text);
    let told = activity("New", "files:///#line=1", "offer2");
    assert_eq!(w.word().activity, told);
    let drafts: Vec<_> = w.offered.try_iter().map(|(o, _)| o.draft).collect();
    assert_eq!(drafts, [None, Some("New.txt".to_owned())]);
    // the window closes
    drop(said);
    assert_eq!(w.word().activity, None);
}

/// A launcher that does not answer in time (a busy device; two installed ones, 2026-12-25: the text
/// did not come along, the other device opened an empty window) is asked again, not at every turn.
#[test]
fn an_offer_the_launcher_answers_too_late_is_made_again() {
    let w = World::new("late");
    let mut said = Continued::new(APP);
    let at = Duration::from_millis;
    let new = Showing {
        unsaved: Some(first_change() + 1),
        ..shows("New", "files:///#line=1", None)
    };
    let mut tell = |now: Duration| {
        let text = || Some(("New.txt".to_owned(), b"typed".to_vec()));
        said.tell(&w.app, now, new, || None, text);
    };
    tell(at(0));
    assert_eq!(w.word().activity, None);
    w.busy.store(2, Ordering::SeqCst);
    let mut now = DRAFT_SOON;
    // (such a launcher took much of the window's time: the longest rest, twice, then four times)
    for rest in [2, 4] {
        tell(now);
        // its turns until then ask nothing
        for part in 1..4 {
            tell(now + DRAFT_REST * rest / 4 * part);
        }
        now += DRAFT_REST * rest;
        w.silence();
    }
    tell(now);
    let told = w.word().activity.unwrap();
    assert_eq!((told.title.as_str(), told.file.is_some()), ("New", true));
    assert_eq!(w.offered.try_iter().count(), 3);

    // the same for a saved file
    let (file, mut said) = (w.file("a.txt"), Continued::new(APP));
    w.busy.store(1, Ordering::SeqCst);
    let mut tell = || {
        let saved = shows("a.txt", "files:///#line=1", Some("a"));
        said.tell(&w.app, at(0), saved, || file.try_clone().ok(), || None);
    };
    (0..3).for_each(|_| tell());
    assert_eq!(w.word().activity, None);
    assert_eq!(w.offered.try_iter().count(), 1);
    std::thread::sleep(DRAFT_SOON);
    tell();
    let told = w.word().activity.unwrap();
    assert_eq!((told.title.as_str(), told.file.is_some()), ("a.txt", true));
}

/// Ultar Office opens and saves by path and says nothing itself: its starter and its file window
/// do it once per file, for no window in particular.
#[test]
fn a_program_from_elsewhere_is_told_of_per_file() {
    let w = World::new("opened");
    let letter = w.file("a.docx");
    let said = |address: &str, title: &str, file| opened(&w.app, "editor", (address, title), file);
    let (address, new) = ("files://documents/a.docx", "files://documents/new.docx");
    assert!(said(address, "a.docx", Some(&letter)));
    assert!(said(new, "new.docx", None));
    let mut told = [w.told.recv().unwrap(), w.told.recv().unwrap()].into_iter();
    for (address, title, offer) in [(address, "a.docx", "offer1"), (new, "new.docx", "offer2")] {
        let word = told.next().unwrap();
        let mut wanted = activity(title, address, offer);
        wanted.as_mut().unwrap().app = "editor".to_owned();
        assert_eq!((word.activity, word.window), (wanted, None));
    }
    // a file that may not be handed over is not spoken of
    assert!(!said("files://documents/refused", "refused", Some(&letter)));
    w.silence();
    for (address, files) in [(address, 1), (new, 0), ("files://documents/refused", 1)] {
        let (call, fds) = w.offered.recv().unwrap();
        assert_eq!((call.place.as_deref(), fds), (Some(address), files));
    }
}
