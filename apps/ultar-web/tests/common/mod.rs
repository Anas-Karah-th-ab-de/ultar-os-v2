//! Helpers of the browser tests: a browser over the test engine at the board's window size.
#![allow(dead_code)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use ultar_ui::audit::{self, Problem};
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::{Lang, Point, Size};
use ultar_web::app::{Browser, Handoff, HandoffError, Paths};
use ultar_web::engine::test_engine::TestEngine;
use ultar_web::engine::{KeyInput, WebEngine};

/// Client area of the board's browser window (992 × 624 minus border and title bar).
pub const CLIENT: Size = Size { w: 990.0, h: 582.0 };

/// Records files handed to the Files app; `missing` answers like an absent app.
#[derive(Clone, Default)]
pub struct Files {
    pub shown: Rc<RefCell<Vec<PathBuf>>>,
    pub missing: bool,
}

impl Handoff for Files {
    fn show_in_folder(&mut self, file: &Path) -> Result<(), HandoffError> {
        if self.missing {
            return Err(HandoffError::Missing);
        }
        self.shown.borrow_mut().push(file.to_path_buf());
        Ok(())
    }
}

pub fn ui(lang: Lang, theme: ThemeKind) -> Ui {
    let tr = ultar_web::catalog::translator(lang).unwrap();
    let mut ui = Ui::new(PaintEnv::new(lang, theme), InputMode::Pointer, CLIENT, tr).unwrap();
    ui.set_direction(if lang == Lang::Ar {
        ultar_ui::Direction::Rtl
    } else {
        ultar_ui::Direction::Ltr
    });
    ui
}

pub fn browser(lang: Lang, theme: ThemeKind) -> Browser<TestEngine> {
    Browser::new(
        TestEngine::new(),
        ui(lang, theme),
        None,
        Box::new(Files::default()),
    )
    .unwrap()
}

/// A browser with a profile in a fresh temporary folder.
pub fn browser_with_profile(name: &str, files: Files) -> (Browser<TestEngine>, Paths) {
    let base = std::env::temp_dir().join(format!("ultar-web-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let paths = Paths {
        profile: base.join("profile"),
        downloads: base.join("Downloads"),
    };
    std::fs::create_dir_all(&paths.downloads).unwrap();
    let b = Browser::new(
        TestEngine::new(),
        ui(Lang::En, ThemeKind::Light),
        Some(paths.clone()),
        Box::new(files),
    )
    .unwrap();
    (b, paths)
}

/// The window gets another size, as from the compositor.
pub fn resize<E: WebEngine>(b: &mut Browser<E>, w: f32, h: f32) {
    b.ui_mut().set_size(Size::new(w, h)).unwrap();
    b.refresh().unwrap();
}

/// Every text of the window, in its language.
pub fn texts<E: WebEngine>(b: &mut Browser<E>) -> Vec<String> {
    let tree = b.ui_mut().a11y_tree();
    let tr = b.ui().translator();
    let said = tree.into_iter().flat_map(|n| [n.name, n.value]);
    let said = said.flatten().map(|l| l.resolve(tr).into_owned());
    said.collect()
}

/// The window says the text `key`.
pub fn says<E: WebEngine>(b: &mut Browser<E>, key: &str) -> bool {
    let wanted = b.ui().translator().t(key).into_owned();
    texts(b).iter().any(|t| t.contains(&wanted))
}

/// The texts of the window that are cut; with `ULTAR_TAFELN=<dir>` it is written as a picture.
pub fn cut(b: &mut Browser<TestEngine>, name: &str) -> Vec<String> {
    let (canvas, drawn) = audit::record(|| ultar_ui::snapshot::render(b.ui_mut()).unwrap());
    if let Some(dir) = std::env::var_os("ULTAR_TAFELN") {
        let png = ultar_ui::snapshot::Image::from_canvas(&canvas).encode_png();
        std::fs::write(Path::new(&dir).join(format!("{name}.png")), png.unwrap()).unwrap();
    }
    let problems = audit::problems(&drawn);
    let cut = |p: &&Problem| matches!(p, Problem::Cut { .. });
    problems.iter().filter(cut).map(|p| p.to_string()).collect()
}

/// Nothing the window shows is cut.
pub fn nothing_cut(b: &mut Browser<TestEngine>, name: &str) {
    let cut = cut(b, name);
    assert!(cut.is_empty(), "{name}: {cut:?}");
}

pub fn center(b: &mut Browser<TestEngine>, node: NodeId) -> Point {
    b.ui_mut().layout();
    b.ui().rect(node).expect("node is shown").center()
}

pub fn click_at(b: &mut Browser<TestEngine>, pos: Point, button: PointerButton) {
    b.pointer(Event::PointerMove { pos }).unwrap();
    b.pointer(Event::PointerDown { pos, button }).unwrap();
    b.pointer(Event::PointerUp { pos, button }).unwrap();
    b.pump(None).unwrap();
}

pub fn click(b: &mut Browser<TestEngine>, node: NodeId) {
    let pos = center(b, node);
    click_at(b, pos, PointerButton::Primary);
}

/// Types text into the focused field.
pub fn type_text<E: WebEngine>(b: &mut Browser<E>, text: &str) {
    for c in text.chars() {
        b.key(
            KeyInput {
                code: 0,
                character: c as u32,
                modifiers: 0,
                pressed: true,
            },
            Some(Event::Key {
                key: Key::Char(c),
                modifiers: Modifiers::NONE,
            }),
        )
        .unwrap();
    }
}

/// Types text into the focused field and presses Enter.
pub fn type_enter<E: WebEngine>(b: &mut Browser<E>, text: &str) {
    type_text(b, text);
    b.key(
        KeyInput {
            code: 28,
            character: 13,
            modifiers: 0,
            pressed: true,
        },
        Some(Event::Key {
            key: Key::Enter,
            modifiers: Modifiers::NONE,
        }),
    )
    .unwrap();
    b.pump(None).unwrap();
}

/// A shortcut by Linux key code and modifier bits.
pub fn shortcut(b: &mut Browser<TestEngine>, code: u16, modifiers: u8) {
    b.key(
        KeyInput {
            code,
            character: 0,
            modifiers,
            pressed: true,
        },
        None,
    )
    .unwrap();
    b.pump(None).unwrap();
}

/// Opens `url` through the address field.
pub fn open<E: WebEngine>(b: &mut Browser<E>, url: &str) {
    let field = b.chrome().address;
    b.ui_mut().focus(field).unwrap();
    b.ui_mut().set_text(field, "").unwrap();
    type_enter(b, url);
}

/// The system dialog as the tests play it: records every question; the next answer is set
/// by the test (`None`: the person has not decided yet).
#[derive(Clone, Default)]
pub struct Dialog {
    pub asked: Rc<RefCell<Vec<(String, ultar_web::engine::PermissionKind)>>>,
    /// The devices of the home network it was asked about.
    pub homes: Rc<RefCell<Vec<String>>>,
    pub next: Rc<RefCell<Option<ultar_web::app::SystemAnswer>>>,
}

impl ultar_web::app::Asker for Dialog {
    fn start(&mut self, host: &str, kind: ultar_web::engine::PermissionKind) -> bool {
        self.asked.borrow_mut().push((host.to_owned(), kind));
        true
    }

    fn start_home(&mut self, device: &str) -> bool {
        self.homes.borrow_mut().push(device.to_owned());
        true
    }

    fn poll(&mut self) -> Option<ultar_web::app::SystemAnswer> {
        self.next.borrow_mut().take()
    }
}

impl Dialog {
    /// The person answers `answer` to the open question; the browser takes it.
    pub fn answer(&self, b: &mut Browser<TestEngine>, answer: ultar_web::app::SystemAnswer) {
        *self.next.borrow_mut() = Some(answer);
        b.answers().unwrap();
    }
}
