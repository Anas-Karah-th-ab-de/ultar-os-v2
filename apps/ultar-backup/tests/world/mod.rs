//! What the tests of the window share: a device with some files and a stick, and the person's hand.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_backup::app::{BackupApp, Target};
use ultar_backup::i18n;
use ultar_backup::outside::{Known, Outside};
use ultar_backup::places::Places;
use ultar_backup::plan::{Every, Plan};
use ultar_backup::store::Store;
use ultar_bus::messages::volumes::{DriveKind, Mounted, VolumesState};
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind, Event, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

pub const WORDS: &str = "drei Birnen im Mai";
pub const WIDE: Size = Size::new(760.0, 1100.0);
pub const PHONE: Size = Size::new(360.0, 1500.0);

pub struct World(pub PathBuf);

impl World {
    pub fn new(name: &str) -> World {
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

    pub fn documents(&self) -> PathBuf {
        self.0.join("areas/documents")
    }

    /// The window of the device that keeps its things in `data`.
    pub fn open(&self, data: &str, lang: Lang, size: Size) -> BackupApp {
        self.open_with(data, lang, size, self.outside(data))
    }

    /// The same, knowing what `outside` knows.
    pub fn open_with(&self, data: &str, lang: Lang, size: Size, outside: Outside) -> BackupApp {
        let env = PaintEnv::new(lang, ThemeKind::Light).with_session(false);
        let ui = Ui::new(env, InputMode::Pointer, size, i18n::translator(lang)).unwrap();
        let places = Places::new(self.0.join("areas"));
        BackupApp::new(ui, self.store(data), places, outside).unwrap()
    }

    /// The settings, and the drives that are there now.
    pub fn outside(&self, data: &str) -> Outside {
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
        let outside = Outside::with(Known {
            plan,
            settled: true,
            ..Known::default()
        });
        outside.drives_are(self.told());
        outside
    }

    /// What the drive service tells: every folder that is there now is a USB drive with a label.
    pub fn told(&self) -> VolumesState {
        let drives = std::fs::read_dir(self.0.join("areas/removable")).unwrap();
        let names = drives.map(|d| d.unwrap().file_name().into_string().unwrap());
        VolumesState {
            mounted: names.map(|n| drive(&n, DriveKind::Usb, &n)).collect(),
            ..VolumesState::default()
        }
    }

    pub fn store(&self, data: &str) -> Store {
        Store(self.0.join(data))
    }
}

/// A drive as the drive service tells it: built in and only to be read, or on USB.
pub fn drive(folder: &str, kind: DriveKind, label: &str) -> Mounted {
    Mounted {
        uri: format!("file:///media/{folder}"),
        label: label.into(),
        internal: kind == DriveKind::Disk,
        read_only: kind == DriveKind::Disk,
        kind,
        size_bytes: 2 << 30,
        ..Mounted::default()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Presses what stands for `target`, with the pointer; the way to let go of it.
pub fn hold(app: &mut BackupApp, target: Target) -> Event {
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

pub fn click(app: &mut BackupApp, target: Target) {
    let release = hold(app, target);
    let actions = app.ui.handle(release).actions;
    app.actions(actions).unwrap();
}

/// What a widget tells, as the toolkit does.
pub fn tell(app: &mut BackupApp, target: Target, kind: ActionKind) {
    let node = app.node(target).unwrap();
    app.actions(vec![Action { node, kind }]).unwrap();
}

pub fn write(app: &mut BackupApp, target: Target, text: &str) {
    let node = app.node(target).unwrap();
    app.ui.set_text(node, text).unwrap();
    tell(app, target, ActionKind::TextChanged);
}

/// Waits until nothing runs any more; `false`: the window closed.
pub fn wait(app: &mut BackupApp) -> bool {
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

pub fn said(app: &BackupApp) -> Option<&str> {
    app.notice().and_then(|n| n.text.key_name())
}

pub fn set_up(app: &mut BackupApp) {
    click(app, Target::SetUp);
    write(app, Target::Words, WORDS);
    write(app, Target::Again, WORDS);
    click(app, Target::Go);
    assert!(wait(app));
    assert_eq!(said(app), Some("backup.done"));
}

/// Everything that can be read in the window.
pub fn read(app: &mut BackupApp) -> String {
    let nodes = app.ui.a11y_tree().into_iter();
    let texts: Vec<String> = nodes
        .flat_map(|n| [n.name, n.value, n.description])
        .flatten()
        .map(|l| l.resolve(app.ui.translator()).into_owned())
        .collect();
    texts.join("\n")
}

/// Renders the window; nothing may reach over its edge. With `ULTAR_SHOTS` the picture is kept.
pub fn shot(app: &mut BackupApp, name: &str) {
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
