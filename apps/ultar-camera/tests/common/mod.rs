//! A camera window over scripted cameras, for the tests of codes, zoom, self-timer and the
//! switch between cameras.
#![allow(dead_code)]

pub mod paper;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;
use ultar_camera::app::{CameraApp, Opener};
use ultar_camera::frame::Frame;
use ultar_camera::source::{Fault, Source};
use ultar_camera::store::Places;
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::Label;
use ultar_ui::Size;

/// 2026-12-01 14:03:09 UTC.
pub const WALL: u64 = 1_796_133_789;
pub const DESK: Size = Size { w: 900.0, h: 600.0 };

/// One camera: the pictures that wait, and why it ends.
#[derive(Clone, Default)]
pub struct Lens {
    pub waiting: Rc<RefCell<VecDeque<Vec<u8>>>>,
    pub end: Rc<Cell<Option<Fault>>>,
}

impl Lens {
    pub fn shows(&self, jpeg: Vec<u8>) {
        self.waiting.borrow_mut().push_back(jpeg);
    }
}

/// The cameras of a device and what was opened, in order.
#[derive(Clone, Default)]
pub struct Cameras {
    pub all: Rc<RefCell<Vec<Lens>>>,
    pub opened: Rc<RefCell<Vec<u8>>>,
    /// Streams that are open now, and the most there were at once.
    pub open: Rc<Cell<(usize, usize)>>,
    /// The next one is refused.
    pub refuse: Rc<Cell<Option<Fault>>>,
}

struct Stream {
    lens: Lens,
    from: Cameras,
}

impl Source for Stream {
    fn take(&mut self) -> Option<Vec<u8>> {
        self.lens.waiting.borrow_mut().pop_front()
    }

    fn ended(&mut self) -> Option<Fault> {
        self.lens.end.get()
    }

    fn cameras(&self) -> u8 {
        self.from.all.borrow().len() as u8
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let (now, most) = self.from.open.get();
        self.from.open.set((now - 1, most));
    }
}

impl Cameras {
    /// So many cameras, none of them with a picture yet.
    pub fn new(count: usize) -> Cameras {
        let cameras = Cameras::default();
        let all = (0..count).map(|_| Lens::default()).collect();
        cameras.all.replace(all);
        cameras
    }

    pub fn lens(&self, number: usize) -> Lens {
        self.all.borrow()[number].clone()
    }

    fn opener(&self) -> Opener {
        let from = self.clone();
        Box::new(move |number| {
            from.opened.borrow_mut().push(number);
            if let Some(fault) = from.refuse.take() {
                return Err(fault);
            }
            let lens = from.all.borrow().get(usize::from(number)).cloned();
            let lens = lens.ok_or(Fault::Missing)?;
            let (now, most) = from.open.get();
            from.open.set((now + 1, most.max(now + 1)));
            let from = from.clone();
            Ok(Box::new(Stream { lens, from }) as Box<dyn Source>)
        })
    }
}

/// The window as it stands on a surface of this size.
pub fn window(cameras: &Cameras, places: Places, lang: Lang, size: Size) -> CameraApp {
    let theme = if lang == Lang::Ar {
        ThemeKind::Dark
    } else {
        ThemeKind::Light
    };
    let texts = ultar_camera::i18n::translator(lang);
    let env = PaintEnv::new(lang, theme);
    let mode = if size.w < 600.0 || size.h < 480.0 {
        InputMode::Touch
    } else {
        InputMode::Pointer
    };
    let ui = Ui::new(env, mode, size, texts).unwrap();
    CameraApp::new(ui, cameras.opener(), places).unwrap()
}

pub fn desk(cameras: &Cameras, places: Places) -> CameraApp {
    window(cameras, places, Lang::En, DESK)
}

/// A folder tree of the person's places, empty.
pub fn root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-lens-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for area in ["media-pictures", "media-videos", "documents"] {
        std::fs::create_dir_all(dir.join(area)).unwrap();
    }
    dir
}

/// A picture whose middle half is light on a dark ground, `w` × `h`.
pub fn middle(w: u32, h: u32) -> Vec<u8> {
    let at = |i: u32| {
        let (x, y) = (i % w, i / w);
        let inside = (w / 4..w * 3 / 4).contains(&x) && (h / 4..h * 3 / 4).contains(&y);
        [if inside { 230 } else { 30 }; 3]
    };
    let rgb = (0..w * h).flat_map(at).collect();
    Frame::new(w, h, rgb).unwrap().to_jpeg(92, false).unwrap()
}

/// Grey pixels as the camera's JPEG.
pub fn grey(gray: &[u8], w: u32, h: u32) -> Vec<u8> {
    let rgb = gray.iter().flat_map(|v| [*v; 3]).collect();
    Frame::new(w, h, rgb).unwrap().to_jpeg(92, false).unwrap()
}

/// A camera picture of a QR code saying `text`, with a quiet border.
pub fn qr(text: &str) -> Vec<u8> {
    let code = qrcode::QrCode::new(text.as_bytes()).unwrap();
    let (n, dark) = (code.width(), code.to_colors());
    let (scale, border) = (6usize, 40usize);
    let side = n * scale + 2 * border;
    let at = |i: usize| {
        let (x, y) = (
            (i % side).wrapping_sub(border),
            (i / side).wrapping_sub(border),
        );
        let inside = x < n * scale && y < n * scale;
        let on = inside && dark[(y / scale) * n + x / scale] == qrcode::Color::Dark;
        if on {
            20
        } else {
            235
        }
    };
    let gray: Vec<u8> = (0..side * side).map(at).collect();
    grey(&gray, side as u32, side as u32)
}

pub fn named(app: &mut CameraApp, name: &Label) -> Option<NodeId> {
    let tree = app.ui.a11y_tree();
    let node = tree.into_iter().find(|n| n.name.as_ref() == Some(name));
    node.map(|n| n.id)
}

pub fn find(app: &mut CameraApp, key: &str) -> Option<NodeId> {
    named(app, &Label::key(key))
}

pub fn act(app: &mut CameraApp, key: &str, kind: ActionKind) {
    let node = find(app, key).unwrap_or_else(|| panic!("no {key}"));
    act_at(app, node, kind, Instant::now());
}

pub fn act_at(app: &mut CameraApp, node: NodeId, kind: ActionKind, now: Instant) {
    let actions = vec![Action { node, kind }];
    app.actions(actions, WALL, now).unwrap();
}

pub fn press(app: &mut CameraApp, key: &str) {
    act(app, key, ActionKind::Activated);
}

/// Presses the button `key` with the pointer; the way to let go of it.
pub fn hold(app: &mut CameraApp, key: &str) -> Event {
    let node = find(app, key).unwrap_or_else(|| panic!("no {key}"));
    app.ui.layout();
    let pos = app.ui.rect(node).unwrap().center();
    let button = PointerButton::Primary;
    app.ui.handle(Event::PointerDown { pos, button });
    Event::PointerUp { pos, button }
}

pub fn choose(app: &mut CameraApp, key: &str, index: usize) {
    act(app, key, ActionKind::Selected(index));
}

pub fn key(app: &mut CameraApp, key: Key) {
    let modifiers = Modifiers::NONE;
    let event = Event::Key { key, modifiers };
    app.key(event, WALL, Instant::now()).unwrap();
}

/// The camera shows `jpeg` and the window takes it.
pub fn show(app: &mut CameraApp, lens: &Lens, jpeg: Vec<u8>) {
    lens.shows(jpeg);
    app.poll(Instant::now()).unwrap();
}

/// With `ULTAR_CAMERA_OUT` set, the window as a picture (to look at by hand).
pub fn dump(app: &mut CameraApp, name: &str) {
    use ultar_ui::snapshot::{render, Image};
    let Some(dir) = std::env::var_os("ULTAR_CAMERA_OUT") else {
        return;
    };
    let png = Image::from_canvas(&render(&mut app.ui).unwrap()).encode_png();
    std::fs::create_dir_all(&dir).unwrap();
    let file = std::path::Path::new(&dir).join(format!("{name}.png"));
    std::fs::write(file, png.unwrap()).unwrap();
}
