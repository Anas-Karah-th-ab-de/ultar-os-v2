//! Helpers of the tests that drive the dialog's real widget tree without a compositor:
//! a headless UI, clicks, keys, pictures.

use super::{strings, Tmp};
use std::sync::atomic::{AtomicU32, Ordering};
use ultar_i18n::Lang;
use ultar_office_pick::action::Target;
use ultar_office_pick::args::{self, Request};
use ultar_office_pick::output::EXIT_CHOSEN;
use ultar_office_pick::App;
use ultar_ui::event::{Action, Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::snapshot::{render, Image};
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::{Point, Size};

/// The size of the dialog's window in the tests.
pub const WINDOW: Size = Size::new(832.0, 520.0);

/// A phone held upright.
pub const PHONE: Size = Size::new(360.0, 720.0);

pub fn request(line: &[&str]) -> Request {
    args::parse(strings(line)).unwrap()
}

pub fn sample() -> Tmp {
    let t = Tmp::new();
    for d in ["مشاريع", "عقود", "فواتير"] {
        t.dir(&format!("documents/{d}"));
    }
    t.write("documents/تقرير.docx");
    t.write("documents/ميزانية.xlsx");
    t.write("documents/report-mixed تقرير 2026.docx");
    t.write("documents/عقود/عقد.docx");
    t
}

pub fn ui(lang: Lang, theme: ThemeKind, size: Size) -> Ui {
    let mut ui = Ui::new(
        PaintEnv::new(lang, theme),
        InputMode::Pointer,
        size,
        ultar_office_pick::i18n::translator(lang),
    )
    .unwrap();
    ui.set_direction(if lang == Lang::Ar {
        ultar_ui::Direction::Rtl
    } else {
        ultar_ui::Direction::Ltr
    });
    ui
}

/// A dialog on `t` with its tree.
pub fn dialog(t: &Tmp, lang: Lang, theme: ThemeKind, size: Size, line: &[&str]) -> (App, Ui) {
    let mut ui = ui(lang, theme, size);
    let app = App::new(&mut ui, t.roots(), request(line)).unwrap();
    ui.layout();
    (app, ui)
}

pub fn open(t: &Tmp, lang: Lang, line: &[&str]) -> (App, Ui) {
    dialog(t, lang, ThemeKind::Dark, WINDOW, line)
}

pub fn shot(ui: &mut Ui, name: &str) {
    ui.layout();
    let canvas = render(ui).unwrap();
    let img = Image::from_canvas(&canvas);
    let first = &img.rgba[..4];
    assert!(
        img.rgba.chunks(4).any(|p| p != first),
        "{name}: something is painted"
    );
    if let Ok(dir) = std::env::var("ULTAR_OFFICE_PICK_SHOTS") {
        let png = img.encode_png().unwrap();
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        ultar_ui::snapshot::write_atomic(&path, &png).unwrap();
    }
}

pub fn node(app: &App, target: &Target) -> NodeId {
    app.built()
        .node(target)
        .unwrap_or_else(|| panic!("no node for {target:?}"))
}

/// Where a pointer goes.
#[derive(Clone, Copy)]
pub enum At {
    /// The centre of a node.
    Node(NodeId),
    /// The name cell of a row of the table.
    Row(usize),
    /// A column header of the table.
    Header(usize),
}

impl From<NodeId> for At {
    fn from(id: NodeId) -> At {
        At::Node(id)
    }
}

/// The row of the entry called `name`.
pub fn item(app: &App, name: &str) -> At {
    let row = app.built().rows.iter().position(|n| n == name);
    At::Row(row.unwrap_or_else(|| panic!("no row for {name}")))
}

pub fn has_item(app: &App, name: &str) -> bool {
    app.built().rows.iter().any(|n| n == name)
}

pub fn point(app: &App, ui: &Ui, at: At) -> Point {
    let table = || ui.rect(app.built().items.expect("the table")).unwrap();
    let h = InputMode::Pointer.min_target();
    // the first column is at the start side: on the right in Arabic
    let column = |r: ultar_ui::Rect, c: usize| {
        let x = r.w * (0.25 + 0.5 * c as f32);
        if ui.env().lang == Lang::Ar {
            r.right() - x
        } else {
            r.x + x
        }
    };
    match at {
        At::Node(id) => {
            let r = ui.rect(id).unwrap();
            Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
        }
        At::Row(row) => Point::new(column(table(), 0), table().y + h * (row as f32 + 1.5)),
        At::Header(c) => Point::new(column(table(), c), table().y + h * 0.5),
    }
}

static NOW: AtomicU32 = AtomicU32::new(0);

pub fn press(app: &mut App, ui: &mut Ui, at: At, advance: bool) {
    if advance {
        let t = NOW.fetch_add(1000, Ordering::Relaxed) + 1000;
        ui.advance_to(u64::from(t) * 10);
    }
    ui.layout();
    let pos = point(app, ui, at);
    let button = PointerButton::Primary;
    let mut actions: Vec<Action> = Vec::new();
    actions.extend(ui.handle(Event::PointerMove { pos }).actions);
    actions.extend(ui.handle(Event::PointerDown { pos, button }).actions);
    actions.extend(ui.handle(Event::PointerUp { pos, button }).actions);
    actions.extend(ui.take_actions());
    app.actions(ui, actions).unwrap();
    ui.layout();
}

/// Clicks like a pointer.
pub fn click(app: &mut App, ui: &mut Ui, at: impl Into<At>) {
    press(app, ui, at.into(), true)
}

pub fn double_click(app: &mut App, ui: &mut Ui, at: impl Into<At>) {
    let at = at.into();
    press(app, ui, at, true);
    press(app, ui, at, false);
}

/// A key press: the tree first, then the dialog's own keys if the tree did not use it.
pub fn key(app: &mut App, ui: &mut Ui, key: Key, modifiers: Modifiers) {
    let ev = Event::Key { key, modifiers };
    if ultar_office_pick::app::is_shortcut(&ev) {
        app.keys(ui, vec![ev]).unwrap();
        return;
    }
    let r = ui.handle(ev);
    let mut actions = r.actions;
    actions.extend(ui.take_actions());
    app.actions(ui, actions).unwrap();
    if !r.consumed {
        app.keys(ui, vec![ev]).unwrap();
    }
    ui.layout();
}

pub fn plain(app: &mut App, ui: &mut Ui, k: Key) {
    key(app, ui, k, Modifiers::default())
}

pub fn type_text(app: &mut App, ui: &mut Ui, text: &str) {
    for c in text.chars() {
        plain(app, ui, Key::Char(c));
    }
}

pub fn stdout(app: &App) -> String {
    let answer = app.answer().expect("the dialog is done").unwrap();
    assert_eq!(answer.code, EXIT_CHOSEN);
    answer.stdout
}
