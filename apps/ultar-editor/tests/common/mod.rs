//! Helpers of the editor's window tests: an editor over a temporary "areas" folder, keys and
//! clicks delivered the way the window delivers them (the text takes the keys while it has
//! the focus; otherwise the widget tree first, then the editor what the tree did not use).
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use ultar_editor::app::Editor;
use ultar_i18n::Lang;
use ultar_ui::event::{Action, Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::snapshot::{render, Image};
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::Label;
use ultar_ui::{Point, Size};

/// A fresh areas folder with `documents/`.
pub fn areas(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ultar-editor-t-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("documents")).unwrap();
    d
}

/// An Arabic editor window on `uri` (a new document without one).
pub fn editor(uri: Option<&str>, areas: &Path) -> Editor {
    editor_in(
        (Lang::Ar, ThemeKind::Dark),
        Size::new(900.0, 560.0),
        uri,
        areas,
    )
}

/// The same in another language and theme, `size` large; narrow ones are touched (a phone).
pub fn editor_in(
    (lang, theme): (Lang, ThemeKind),
    size: Size,
    uri: Option<&str>,
    areas: &Path,
) -> Editor {
    let mode = if size.w < 600.0 {
        InputMode::Touch
    } else {
        InputMode::Pointer
    };
    let env = PaintEnv::new(lang, theme);
    let ui = Ui::new(env, mode, size, ultar_editor::i18n::translator(lang)).unwrap();
    let (doc, failed) = Editor::open(uri, areas);
    assert_eq!(failed, None);
    let mut e = Editor::new(ui, doc, areas.to_path_buf()).unwrap();
    e.take_out();
    e
}

/// A key with these modifiers, as the window delivers it.
pub fn key_with(e: &mut Editor, key: Key, modifiers: Modifiers) {
    let ev = Event::Key { key, modifiers };
    if e.text_focused() && (key != Key::Tab || modifiers.ctrl) {
        e.key(ev).unwrap();
        return;
    }
    let r = e.ui.handle(ev);
    let mut actions: Vec<Action> = r.actions;
    actions.extend(e.ui.take_actions());
    e.actions(actions).unwrap();
    if !r.consumed {
        e.key(ev).unwrap();
    }
}

pub fn key(e: &mut Editor, key: Key, ctrl: bool) {
    let modifiers = Modifiers {
        ctrl,
        ..Modifiers::default()
    };
    key_with(e, key, modifiers);
}

/// Types `text` into whatever has the focus (the text or a field of a question).
pub fn type_text(e: &mut Editor, text: &str) {
    for c in text.chars() {
        key(e, if c == ' ' { Key::Space } else { Key::Char(c) }, false);
    }
}

/// The widget the screen reader names by the catalog key `name`.
pub fn node(e: &mut Editor, name: &str) -> NodeId {
    let wanted = Some(Label::key(name));
    e.ui.a11y_tree()
        .into_iter()
        .find(|n| n.name == wanted)
        .map(|n| n.id)
        .unwrap_or_else(|| panic!("no widget {name}"))
}

/// A click in the middle of the widget `name`, as the window delivers it (the pointer
/// events to the text first, then the tree's actions).
pub fn click(e: &mut Editor, name: &str) {
    let id = node(e, name);
    click_node(e, id);
}

/// A click in the middle of the widget `id`, as [`click`].
pub fn click_node(e: &mut Editor, id: NodeId) {
    e.ui.layout();
    let r = e.ui.rect(id).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let events = [
        Event::PointerMove { pos },
        Event::PointerDown {
            pos,
            button: PointerButton::Primary,
        },
        Event::PointerUp {
            pos,
            button: PointerButton::Primary,
        },
    ];
    let mut actions: Vec<Action> = Vec::new();
    for ev in events {
        actions.extend(e.ui.handle(ev).actions);
    }
    actions.extend(e.ui.take_actions());
    // as the window: the text sees the pointer first, then the widgets' actions follow
    for ev in events {
        e.pointer(ev).unwrap();
    }
    e.actions(actions).unwrap();
}

/// Paints the window; something is drawn, and with `$ULTAR_SHOTS` it is kept there as a picture.
pub fn shot(e: &mut Editor, name: &str) {
    e.ui.layout();
    let image = Image::from_canvas(&render(&mut e.ui).unwrap());
    let first = &image.rgba[..4];
    assert!(image.rgba.chunks(4).any(|p| p != first), "{name}: nothing");
    if let Ok(dir) = std::env::var("ULTAR_SHOTS") {
        let png = image.encode_png().unwrap();
        std::fs::write(Path::new(&dir).join(format!("{name}.png")), png).unwrap();
    }
}

/// `true` while a question is open.
pub fn asking(e: &Editor) -> bool {
    e.ui.open_dialog_node().is_some()
}

/// Everything the screen reader can read in the window, in the window's language.
pub fn shown(e: &mut Editor) -> String {
    e.ui.a11y_tree()
        .into_iter()
        .filter_map(|n| n.name)
        .map(|l| l.resolve(e.ui.translator()).into_owned())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The text of `key` in the window's language.
pub fn said(e: &Editor, key: &str) -> String {
    e.ui.translator().t(key).into_owned()
}

/// Writes `text` into `path` from outside (another program), keeping the file itself.
pub fn write_from_outside(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

/// The text of `key` with the number `n` in the window's language.
pub fn said_n(e: &Editor, key: &str, n: usize) -> String {
    let n = n.to_string();
    Label::key_with(key, &[("n", &n)])
        .resolve(e.ui.translator())
        .into_owned()
}
