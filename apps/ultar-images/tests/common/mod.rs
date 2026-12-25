//! What the window tests share: a real temporary folder with pictures, a window on it, keys,
//! clicks and the pointer.
#![allow(clippy::unwrap_used, dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp, Shown};
use ultar_images::reader::{Reader, FLAG};
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::snapshot;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::{Point, Size};

static N: AtomicU32 = AtomicU32::new(0);

pub const TRIP: &str = "media-pictures/رحلة";
pub const B: &str = "files://media-pictures/%D8%B1%D8%AD%D9%84%D8%A9/b.png";
pub const WIDE: Size = Size { w: 900.0, h: 600.0 };
pub const PHONE: Size = Size { w: 360.0, h: 640.0 };

/// The person's places in a folder of its own, gone with the test.
pub struct Root(pub PathBuf);

impl Root {
    pub fn new() -> Root {
        let name = format!(
            "ultar-images-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        );
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(TRIP)).unwrap();
        Root(dir)
    }

    /// A picture of one colour.
    pub fn picture(&self, rel: &str, width: u32, height: u32, colour: [u8; 3]) {
        image::RgbImage::from_pixel(width, height, image::Rgb(colour))
            .save(self.0.join(rel))
            .unwrap();
    }

    pub fn write(&self, rel: &str, bytes: &[u8]) {
        std::fs::write(self.0.join(rel), bytes).unwrap();
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Three pictures of one folder, with a text and a hidden file beside them.
pub fn trip() -> Root {
    let root = Root::new();
    let at = |name: &str| format!("{TRIP}/{name}");
    root.picture(&at("b.png"), 400, 200, [200, 30, 30]);
    root.picture(&at("A.jpg"), 64, 64, [30, 200, 30]);
    root.picture(&at("c.bmp"), 2000, 1000, [30, 30, 200]);
    root.write(&at("notes.txt"), b"x");
    root.write(&at(".hidden.png"), b"x");
    root
}

pub fn ui(lang: Lang, size: Size) -> Ui {
    let env = PaintEnv::new(lang, ThemeKind::Dark);
    let mode = if size.w < 600.0 {
        InputMode::Touch
    } else {
        InputMode::Pointer
    };
    Ui::new(env, mode, size, ultar_images::i18n::translator(lang)).unwrap()
}

pub fn window(root: &Root, uri: Option<&str>, lang: Lang, size: Size) -> ImagesApp {
    let mut app = ImagesApp::with(ui(lang, size), root.0.clone(), uri, true).unwrap();
    app.ui.layout();
    app
}

/// The reader the program has: each file in a process apart.
pub fn apart() -> Reader {
    Reader::apart(PathBuf::from(env!("CARGO_BIN_EXE_ultar-images")))
}

/// A window on the picture `name` that `reader` reads, off this thread.
pub fn on(root: &Root, name: &str, reader: Reader) -> ImagesApp {
    let uri = format!("files://media-pictures/{name}");
    ImagesApp::new(ui(Lang::En, WIDE), root.0.clone(), Some(&uri), reader).unwrap()
}

/// How many helper processes this test process has: the one that is ready for the next file, and
/// those at work.
pub fn helpers() -> usize {
    let own = std::process::id().to_string();
    let entries = std::fs::read_dir("/proc").unwrap().flatten();
    let of_mine = entries.filter(|e| {
        let status = std::fs::read_to_string(e.path().join("status")).unwrap_or_default();
        let parent = status.lines().find_map(|l| l.strip_prefix("PPid:"));
        let line = std::fs::read(e.path().join("cmdline")).unwrap_or_default();
        let line = String::from_utf8_lossy(&line).into_owned();
        parent.is_some_and(|p| p.trim() == own) && line.contains(FLAG)
    });
    of_mine.count()
}

/// Activates `node`.
pub fn press(app: &mut ImagesApp, node: NodeId) {
    act(app, node, ActionKind::Activated);
}

pub fn act(app: &mut ImagesApp, node: NodeId, kind: ActionKind) {
    app.actions(vec![Action { node, kind }]).unwrap();
    app.ui.layout();
}

pub fn click(app: &mut ImagesApp, command: Command) {
    let node = app.button(command);
    press(app, node.unwrap_or_else(|| panic!("{command:?}")));
}

pub fn key(app: &mut ImagesApp, key: Key) {
    key_with(app, key, Modifiers::NONE);
}

pub fn key_with(app: &mut ImagesApp, key: Key, modifiers: Modifiers) {
    app.key(Event::Key { key, modifiers }).unwrap();
    app.ui.layout();
}

pub fn ctrl() -> Modifiers {
    Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    }
}

pub fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::NONE
    }
}

/// Drags the pointer from `from` to `to` (points of the window).
pub fn drag(app: &mut ImagesApp, from: Point, to: Point) {
    let button = PointerButton::Primary;
    let middle = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    for event in [
        Event::PointerDown { pos: from, button },
        Event::PointerMove { pos: middle },
        Event::PointerMove { pos: to },
        Event::PointerUp { pos: to, button },
    ] {
        app.pointer(event).unwrap();
    }
}

pub fn size_of(app: &ImagesApp) -> (u32, u32) {
    match app.shown() {
        Shown::Picture(p) => (p.width, p.height),
        other => panic!("no picture: {other:?}"),
    }
}

/// The pixel of the picture shown.
pub fn pixel(app: &ImagesApp, x: u32, y: u32) -> [u8; 4] {
    match app.shown() {
        Shown::Picture(p) => p.pixel(x, y),
        other => panic!("no picture: {other:?}"),
    }
}

/// Asks the window until `done`.
pub fn until(app: &mut ImagesApp, what: &str, done: impl Fn(&mut ImagesApp) -> bool) {
    let start = Instant::now();
    while !done(app) {
        assert!(start.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(5));
        app.poll().unwrap();
    }
}

/// Every one of `nodes` lies whole in the window.
pub fn assert_inside(app: &mut ImagesApp, nodes: &[Option<NodeId>], what: &str) {
    app.ui.layout();
    let size = app.ui.size();
    for (i, node) in nodes.iter().enumerate() {
        let r = app.ui.rect(node.unwrap_or_else(|| panic!("{what}: {i}")));
        let r = r.unwrap_or_else(|| panic!("{what}: {i} has no place"));
        let inside =
            r.x >= -0.1 && r.y >= -0.1 && r.x + r.w <= size.w + 0.5 && r.y + r.h <= size.h + 0.5;
        assert!(inside && r.w > 0.0, "{what}: {i} at {r:?} in {size:?}");
    }
}

/// The texts of the window that are shortened with "…".
pub fn shortened(app: &mut ImagesApp) -> Vec<String> {
    let (_, seen) = ultar_ui::audit::record(|| snapshot::render(&mut app.ui).unwrap());
    let cut = seen.texts.into_iter().filter(|t| t.truncated);
    cut.map(|t| t.text).collect()
}

/// The window as it looks; kept as a file below `ULTAR_IMAGES_SHOTS`.
pub fn shot(app: &mut ImagesApp, name: &str) -> snapshot::Image {
    let image = snapshot::Image::from_canvas(&snapshot::render(&mut app.ui).unwrap());
    if let Ok(dir) = std::env::var("ULTAR_IMAGES_SHOTS") {
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        snapshot::write_atomic(&path, &image.encode_png().unwrap()).unwrap();
    }
    image
}
