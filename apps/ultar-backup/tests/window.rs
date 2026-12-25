//! The window: a backup is set up with a passphrase typed twice, the files come back into a new
//! folder, another device opens the backup with the passphrase alone, what is left out is not
//! backed up, closing asks while something runs, and every page builds in three languages.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_backup::app::{BackupApp, Page, Target};
use ultar_backup::i18n::{self, PART};
use ultar_backup::outside::{Known, Outside};
use ultar_backup::places::Places;
use ultar_backup::plan::{Every, Plan};
use ultar_backup::store::Store;
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind, Event, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

const WORDS: &str = "drei Birnen im Mai";
const WIDE: Size = Size::new(760.0, 1100.0);
const PHONE: Size = Size::new(360.0, 1500.0);

struct World(PathBuf);

impl World {
    fn new(name: &str) -> World {
        let dir = format!("ultar-backup-w-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(dir);
        let _ = std::fs::remove_dir_all(&dir);
        for area in ["documents", "media-pictures", "home", "removable/STICK"] {
            std::fs::create_dir_all(dir.join("areas").join(area)).unwrap();
        }
        std::fs::write(dir.join("areas/documents/Brief.txt"), "Guten Tag").unwrap();
        std::fs::write(dir.join("areas/media-pictures/Hund.jpg"), vec![7; 90_000]).unwrap();
        World(dir)
    }

    fn documents(&self) -> PathBuf {
        self.0.join("areas/documents")
    }

    /// The window of the device that keeps its things in `data`.
    fn open(&self, data: &str, lang: Lang, size: Size) -> BackupApp {
        let env = PaintEnv::new(lang, ThemeKind::Light).with_session(false);
        let ui = Ui::new(env, InputMode::Pointer, size, i18n::translator(lang)).unwrap();
        let called = match data {
            "data" => "laptop",
            _ => "tablet",
        };
        let plan = Plan {
            on: true,
            every: Every::Day,
            called: called.to_owned(),
            ..Plan::default()
        };
        let known = Known {
            plan,
            settled: true,
            ..Known::default()
        };
        let places = Places::new(self.0.join("areas"));
        BackupApp::new(ui, self.store(data), places, Outside::with(known)).unwrap()
    }

    fn store(&self, data: &str) -> Store {
        Store(self.0.join(data))
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Presses what stands for `target`, with the pointer; the way to let go of it.
fn hold(app: &mut BackupApp, target: Target) -> Event {
    let node = app.node(target);
    let node = node.unwrap_or_else(|| panic!("nothing for {target:?} on {:?}", app.page()));
    app.ui.layout();
    app.ui.scroll_into_view(node).unwrap();
    app.ui.layout();
    let pos = app.ui.rect(node).unwrap().center();
    let button = PointerButton::Primary;
    app.ui.handle(Event::PointerMove { pos });
    app.ui.handle(Event::PointerDown { pos, button });
    Event::PointerUp { pos, button }
}

fn click(app: &mut BackupApp, target: Target) {
    let release = hold(app, target);
    let actions = app.ui.handle(release).actions;
    app.actions(actions).unwrap();
}

/// What a widget tells, as the toolkit does.
fn tell(app: &mut BackupApp, target: Target, kind: ActionKind) {
    let node = app.node(target).unwrap();
    app.actions(vec![Action { node, kind }]).unwrap();
}

fn write(app: &mut BackupApp, target: Target, text: &str) {
    let node = app.node(target).unwrap();
    app.ui.set_text(node, text).unwrap();
    tell(app, target, ActionKind::TextChanged);
}

/// Waits until nothing runs any more; `false`: the window closed.
fn wait(app: &mut BackupApp) -> bool {
    let start = Instant::now();
    while app.job().is_some() {
        assert!(start.elapsed() < Duration::from_secs(300), "never done");
        if !app.poll().unwrap() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

fn said(app: &BackupApp) -> Option<&str> {
    app.notice().and_then(|n| n.text.key_name())
}

fn set_up(app: &mut BackupApp) {
    click(app, Target::SetUp);
    write(app, Target::Words, WORDS);
    write(app, Target::Again, WORDS);
    click(app, Target::Go);
    assert!(wait(app));
    assert_eq!(said(app), Some("backup.done"));
}

/// The folders that came back, and what is in them.
fn back(world: &World) -> Vec<(String, Vec<String>)> {
    let names = |dir: &Path| {
        let entries = std::fs::read_dir(dir).unwrap().flatten();
        let mut names: Vec<String> = entries
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    let documents = world.documents();
    let folders = names(&documents).into_iter();
    let folders = folders.filter(|n| documents.join(n).is_dir());
    folders
        .map(|n| (n.clone(), names(&documents.join(&n))))
        .collect()
}

#[test]
fn a_backup_is_made_and_the_files_come_back_beside_the_ones_there_are() {
    let w = World::new("made");
    let mut app = w.open("data", Lang::De, WIDE);
    click(&mut app, Target::SetUp);
    // the passphrase: long enough, and typed twice the same way
    write(&mut app, Target::Words, "kurz");
    write(&mut app, Target::Again, "kurz");
    click(&mut app, Target::Go);
    let error = |app: &BackupApp, t| app.ui.error(app.node(t).unwrap()).is_some();
    assert!(app.job().is_none() && error(&app, Target::Words));
    write(&mut app, Target::Words, WORDS);
    assert!(
        !error(&app, Target::Words),
        "typing takes the complaint away"
    );
    write(&mut app, Target::Again, "drei Birnen im Mal");
    click(&mut app, Target::Go);
    assert!(app.job().is_none() && error(&app, Target::Again));
    write(&mut app, Target::Again, WORDS);
    click(&mut app, Target::Go);
    assert!(app.job().is_some());
    assert!(wait(&mut app));
    assert_eq!((app.page(), said(&app)), (Page::Home, Some("backup.done")));
    let kept = w.store("data").read();
    assert_eq!(
        kept.last.as_ref().map(|l| (l.files, l.unread)),
        Some((2, 0))
    );
    assert_eq!(kept.drive, "STICK");
    let file = std::fs::read_to_string(w.0.join("data/backup.json")).unwrap();
    assert!(!file.contains("Birnen"), "the passphrase is not kept");

    // the file changes, and comes back as it was
    std::fs::write(w.documents().join("Brief.txt"), "Zu spät").unwrap();
    click(&mut app, Target::Versions);
    assert!(wait(&mut app));
    assert_eq!((app.page(), app.versions().len()), (Page::Versions, 1));
    click(&mut app, Target::Go);
    assert!(wait(&mut app));
    assert_eq!(said(&app), Some("backup.back.done"));
    let came = back(&w);
    assert_eq!(came.len(), 1);
    assert!(came[0].0.starts_with("Dokumente 20"), "{came:?}");
    assert_eq!(came[0].1, ["Brief.txt"]);
    let letter = w.documents().join(&came[0].0).join("Brief.txt");
    assert_eq!(std::fs::read_to_string(letter).unwrap(), "Guten Tag");
    let now = std::fs::read_to_string(w.documents().join("Brief.txt")).unwrap();
    assert_eq!(now, "Zu spät", "what is there stays");
    click(&mut app, Target::Back);
    click(&mut app, Target::Check);
    assert!(wait(&mut app));
    assert_eq!(said(&app), Some("backup.check.whole"));
}

#[test]
fn another_device_opens_it_with_the_passphrase_alone() {
    let w = World::new("other");
    set_up(&mut w.open("data", Lang::De, WIDE));
    let mut app = w.open("elsewhere", Lang::Ar, PHONE);
    click(&mut app, Target::Other);
    write(&mut app, Target::Words, "drei Birnen im Juni");
    click(&mut app, Target::Go);
    assert!(wait(&mut app));
    let field = app.node(Target::Words).unwrap();
    assert!(app.ui.error(field).is_some(), "the wrong passphrase");
    assert!(w.store("elsewhere").read().name.is_empty());
    write(&mut app, Target::Words, WORDS);
    tell(&mut app, Target::Words, ActionKind::Submitted);
    assert!(wait(&mut app));
    assert_eq!((app.page(), app.versions().len()), (Page::Versions, 1));
    // the pictures, the second folder
    tell(&mut app, Target::Folder, ActionKind::Selected(1));
    click(&mut app, Target::Go);
    assert!(wait(&mut app));
    assert_eq!(said(&app), Some("backup.back.done"));
    assert_eq!(back(&w)[0].1, ["Hund.jpg"]);
    // it is this device's backup too, now
    click(&mut app, Target::Back);
    click(&mut app, Target::Now);
    assert!(wait(&mut app));
    assert_eq!(said(&app), Some("backup.done"));
}

/// Another device that opened the backup with its passphrase and is on its first page.
fn second_device(w: &World, lang: Lang, size: Size) -> BackupApp {
    let mut app = w.open("elsewhere", lang, size);
    click(&mut app, Target::Other);
    write(&mut app, Target::Words, WORDS);
    click(&mut app, Target::Go);
    assert!(wait(&mut app));
    click(&mut app, Target::Back);
    app
}

/// Everything that can be read in the window.
fn read(app: &mut BackupApp) -> String {
    let nodes = app.ui.a11y_tree().into_iter();
    let texts: Vec<String> = nodes
        .flat_map(|n| [n.name, n.value])
        .flatten()
        .map(|l| l.resolve(app.ui.translator()).into_owned())
        .collect();
    texts.join("\n")
}

#[test]
fn the_versions_of_another_device_go_when_the_person_says_so_twice() {
    let w = World::new("others");
    let mut first = w.open("data", Lang::De, WIDE);
    set_up(&mut first);
    assert!(first.node(Target::Remove(0)).is_none(), "it is alone");
    let mut app = second_device(&w, Lang::De, WIDE);
    let text = read(&mut app);
    assert!(text.contains("Andere Geräte") && text.contains("laptop"));
    assert!(text.contains("1 Fassung vom"), "{text}");
    // this device's own version is not among them
    click(&mut app, Target::Now);
    assert!(wait(&mut app));
    assert!(app.node(Target::Remove(1)).is_none());
    // it asks first, and to keep them is what Enter and Escape do
    click(&mut app, Target::Remove(0));
    assert!(app.job().is_none());
    assert!(read(&mut app).contains("Fassungen von \u{2068}laptop\u{2069} entfernen?"));
    click(&mut app, Target::Keep);
    assert!(app.job().is_none() && app.node(Target::Forget).is_none());
    assert_eq!(app.ui.focused(), app.node(Target::Remove(0)));
    click(&mut app, Target::Remove(0));
    click(&mut app, Target::Forget);
    assert!(wait(&mut app));
    assert_eq!(said(&app), Some("backup.others.gone"));
    assert!(app.node(Target::Remove(0)).is_none());
    click(&mut app, Target::Versions);
    assert!(wait(&mut app));
    assert_eq!(app.versions().len(), 1, "its own is there still");
    assert_eq!(app.versions()[0].called, "tablet");
}

#[test]
fn a_drive_that_is_pulled_out_leaves_the_window_as_it_is() {
    let w = World::new("pulled");
    set_up(&mut w.open("data", Lang::De, WIDE));
    let mut app = second_device(&w, Lang::De, WIDE);
    let stick = w.0.join("areas/removable/STICK");
    // whatever button has the focus: it is off, and the window stays
    for target in [Target::Now, Target::Remove(0)] {
        let node = app.node(target).unwrap();
        app.ui.focus(node).unwrap();
        std::fs::rename(&stick, w.0.join("weg")).unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        assert!(app.poll().unwrap());
        let node = app.node(target).unwrap();
        assert!(app.ui.is_disabled(node), "{target:?}");
        std::fs::rename(w.0.join("weg"), &stick).unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        assert!(app.poll().unwrap());
    }
}

/// The drive is pulled out, or a job ends, between the press and the release: the page waits,
/// the button does what it said, and then the news are shown.
#[test]
fn what_happens_outside_waits_for_the_release() {
    let w = World::new("held");
    let mut app = w.open("data", Lang::De, WIDE);
    set_up(&mut app);
    let release = hold(&mut app, Target::SetUp);
    std::fs::rename(w.0.join("areas/removable/STICK"), w.0.join("weg")).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    assert!(app.poll().unwrap());
    let actions = app.ui.handle(release).actions;
    app.actions(actions).unwrap();
    assert_eq!(app.page(), Page::SetUp);
    click(&mut app, Target::Back);
    app.poll().unwrap();
    let now = app.node(Target::Now).unwrap();
    assert!(app.ui.is_disabled(now), "and now it says so");
    std::fs::rename(w.0.join("weg"), w.0.join("areas/removable/STICK")).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    app.poll().unwrap();
    click(&mut app, Target::Check);
    let release = hold(&mut app, Target::Stop);
    std::thread::sleep(Duration::from_millis(1100));
    app.poll().unwrap();
    assert!(
        app.job().is_some_and(|j| !j.stopping()),
        "it has ended long ago"
    );
    let actions = app.ui.handle(release).actions;
    app.actions(actions).unwrap();
    assert!(app.job().is_some_and(|j| j.stopping()));
    assert!(wait(&mut app));
    assert_eq!(said(&app), Some("backup.check.whole"));
}

#[test]
fn what_is_left_out_is_not_backed_up_and_without_the_drive_nothing_is_offered() {
    let w = World::new("less");
    let mut app = w.open("data", Lang::En, WIDE);
    set_up(&mut app);
    tell(
        &mut app,
        Target::Area("media-pictures"),
        ActionKind::Toggled(false),
    );
    assert_eq!(w.store("data").read().skipped, ["media-pictures"]);
    click(&mut app, Target::Now);
    assert!(wait(&mut app));
    assert_eq!(w.store("data").read().last.unwrap().files, 1);
    // the drive is pulled out
    let stick = w.0.join("areas/removable/STICK");
    std::fs::rename(&stick, w.0.join("weg")).unwrap();
    click(&mut app, Target::SetUp);
    click(&mut app, Target::Back);
    std::thread::sleep(Duration::from_millis(1100));
    app.poll().unwrap();
    for target in [Target::Now, Target::Versions, Target::Check] {
        let node = app.node(target).unwrap();
        assert!(app.ui.is_disabled(node), "{target:?}");
    }
    std::fs::rename(w.0.join("weg"), &stick).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    app.poll().unwrap();
    let now = app.node(Target::Now).unwrap();
    assert!(!app.ui.is_disabled(now), "it is back");
}

#[test]
fn closing_asks_while_something_runs_and_then_leaves_nothing_half() {
    let w = World::new("close");
    let mut app = w.open("data", Lang::De, WIDE);
    assert!(app.close().unwrap(), "nothing runs");
    set_up(&mut app);
    let noise: Vec<u8> = (0..24_000_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    std::fs::write(w.documents().join("gross.bin"), noise).unwrap();
    click(&mut app, Target::Now);
    assert!(!app.close().unwrap(), "it asks first");
    click(&mut app, Target::GoOn);
    assert!(app.job().is_some_and(|j| !j.stopping()));
    assert!(!app.close().unwrap());
    click(&mut app, Target::Quit);
    assert!(app.job().is_none_or(|j| j.stopping()));
    assert!(!wait(&mut app), "it closes once the run has ended");
    let mut again = w.open("data", Lang::De, WIDE);
    click(&mut again, Target::Versions);
    assert!(wait(&mut again));
    assert_eq!(again.versions().len(), 1, "no half version");
}

/// Every text key the sources name.
fn named() -> Vec<String> {
    let mut keys = vec!["app.backup.name".to_owned(), "app.backup.desc".to_owned()];
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for file in ["app.rs", "app/view.rs", "app/others.rs", "vault.rs"] {
        let text = std::fs::read_to_string(src.join(file)).unwrap();
        let strings = text.split('"').skip(1).step_by(2);
        let keyed = strings.filter(|s| s.starts_with("backup.") && !s.contains('{'));
        keys.extend(keyed.map(str::to_owned));
    }
    let areas = ultar_backup::places::AREAS.iter();
    keys.extend(areas.map(|a| format!("backup.area.{a}")));
    keys
}

#[test]
fn every_text_is_there_in_every_language() {
    let keys = |lang: Lang| -> Vec<String> {
        let text = match PART.built_in(lang) {
            Some(text) => text.to_owned(),
            None => {
                let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
                std::fs::read_to_string(dir.join("de.ftl")).unwrap()
            }
        };
        let lines = text.lines().filter_map(|l| l.split_once(" ="));
        let mut keys: Vec<String> = lines.map(|(k, _)| k.to_owned()).collect();
        keys.sort();
        keys
    };
    let (ar, en, de) = (keys(Lang::Ar), keys(Lang::En), keys(Lang::De));
    assert_eq!(ar, en);
    assert_eq!(en, de);
    for key in named() {
        assert!(en.contains(&key), "{key}");
    }
}

#[test]
fn every_page_builds_in_every_language_wide_and_on_a_phone() {
    for (lang, size, name) in [
        (Lang::De, WIDE, "de"),
        (Lang::En, WIDE, "en"),
        (Lang::Ar, WIDE, "ar"),
        (Lang::Ar, PHONE, "ar-phone"),
        (Lang::De, PHONE, "de-phone"),
    ] {
        let w = World::new(&format!("pages-{name}"));
        let mut app = w.open("data", lang, size);
        shot(&mut app, &format!("{name}-empty"));
        click(&mut app, Target::SetUp);
        write(&mut app, Target::Words, "kurz");
        click(&mut app, Target::Go);
        shot(&mut app, &format!("{name}-setup"));
        click(&mut app, Target::Back);
        set_up(&mut app);
        shot(&mut app, &format!("{name}-home"));
        click(&mut app, Target::Versions);
        shot(&mut app, &format!("{name}-running"));
        app.close().unwrap();
        shot(&mut app, &format!("{name}-close"));
        assert!(wait(&mut app));
        shot(&mut app, &format!("{name}-versions"));
        click(&mut app, Target::Back);
        click(&mut app, Target::Other);
        shot(&mut app, &format!("{name}-other"));
        let mut app = second_device(&w, lang, size);
        shot(&mut app, &format!("{name}-others"));
        click(&mut app, Target::Remove(0));
        shot(&mut app, &format!("{name}-remove"));
        click(&mut app, Target::Keep);
        click(&mut app, Target::Versions);
        assert!(wait(&mut app));
        shot(&mut app, &format!("{name}-whose"));
    }
}

/// Renders the window; nothing may reach over its edge. With `ULTAR_SHOTS` the picture is kept.
fn shot(app: &mut BackupApp, name: &str) {
    app.ui.layout();
    let wide = app.ui.size().w;
    let shown = app.targets().filter_map(|n| app.ui.rect(n));
    for r in shown {
        assert!(r.x >= -0.5 && r.x + r.w <= wide + 0.5, "{name}: {r:?}");
    }
    let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
    if let Some(dir) = std::env::var_os("ULTAR_SHOTS") {
        let png = ultar_ui::snapshot::Image::from_canvas(&canvas).encode_png();
        let path = Path::new(&dir).join(format!("backup-{name}.png"));
        ultar_ui::snapshot::write_atomic(&path, &png.unwrap()).unwrap();
    }
}
