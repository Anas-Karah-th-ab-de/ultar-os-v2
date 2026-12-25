//! The menu of the text with another device's entry on the clipboard (board *MeshClipboard*,
//! OFFEN-PLAN 6.10): a secondary click on the text opens Cut, Copy, "Paste from KM One" with a
//! line that says what came (text, its length, its age) and Select all; Cut and Copy are off
//! without a selection; choosing Paste asks the window for the clipboard as Ctrl+V does.
//! Counter-check: a copy made on this device shows a plain "Paste" and no line.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use ultar_editor::app::{menu_item, Editor, Out, PasteFrom};
use ultar_editor::keys;
use ultar_i18n::Lang;
use ultar_ui::event::{Action, Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::{Point, Size};

/// A folder of its own for every editor: the tests of this file run at the same time in one process.
fn areas() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("ultar-editor-paste-from-{}-{n}", std::process::id());
    let d = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("documents")).unwrap();
    d
}

fn editor(lang: Lang) -> Editor {
    let ui = ultar_ui::ui::Ui::new(
        PaintEnv::new(lang, ThemeKind::Dark),
        InputMode::Pointer,
        Size::new(800.0, 500.0),
        ultar_editor::i18n::translator(lang),
    )
    .unwrap();
    let areas = areas();
    let (doc, _) = Editor::open(None, &areas);
    let mut e = Editor::new(ui, doc, areas).unwrap();
    e.take_out();
    e
}

fn km_one() -> Option<PasteFrom> {
    Some(PasteFrom {
        device: "KM One".into(),
        image: false,
        size: 214,
        age_s: 20,
    })
}

/// The labels of the menu's items, resolved, with their disabled flag.
fn items(e: &Editor) -> Vec<(u32, String, bool)> {
    let tr = e.ui.translator();
    e.text_menu()
        .items
        .iter()
        .map(|i| {
            let label = i.label.resolve(tr).replace(['\u{2068}', '\u{2069}'], "");
            (i.id, label, i.disabled)
        })
        .collect()
}

/// A secondary click in the middle of the text, as the window delivers it.
fn secondary_click(e: &mut Editor) -> Vec<Action> {
    e.ui.layout();
    let text =
        e.ui.a11y_tree()
            .into_iter()
            .find(|n| n.name == Some(ultar_ui::widgets::Label::key("editor.text")))
            .map(|n| n.id)
            .expect("the text");
    let r = e.ui.rect(text).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let mut actions = Vec::new();
    for ev in [
        Event::PointerMove { pos },
        Event::PointerDown {
            pos,
            button: PointerButton::Secondary,
        },
        Event::PointerUp {
            pos,
            button: PointerButton::Secondary,
        },
    ] {
        actions.extend(e.ui.handle(ev).actions);
    }
    actions
}

#[test]
fn the_menu_names_the_device_kind_size_and_age() {
    let mut e = editor(Lang::En);
    e.set_paste_from(km_one()).unwrap();
    let got = items(&e);
    let ids: Vec<u32> = got.iter().map(|i| i.0).collect();
    assert_eq!(
        ids,
        [
            menu_item::CUT,
            menu_item::COPY,
            menu_item::PASTE,
            menu_item::ABOUT,
            menu_item::ALL
        ]
    );
    assert_eq!(got[2].1, "Paste from KM One");
    assert_eq!(
        got[3].1,
        "Text · 214 characters · 20 s ago · from a paired device"
    );
    assert!(got[0].2 && got[1].2, "no selection: Cut and Copy are off");
    assert!(got[3].2, "the line is no command");
    // Arabic as on the board
    let mut e = editor(Lang::Ar);
    e.set_paste_from(km_one()).unwrap();
    let got = items(&e);
    assert_eq!(got[2].1, "لصق من KM One");
    assert!(
        got[3].1.contains("214") && got[3].1.contains("قبل 20 ثانية"),
        "{}",
        got[3].1
    );
}

#[test]
fn counter_check_a_copy_of_this_device_is_a_plain_paste() {
    let mut e = editor(Lang::En);
    e.set_paste_from(km_one()).unwrap();
    e.set_paste_from(None).unwrap();
    let got = items(&e);
    assert_eq!(got.len(), 4);
    assert_eq!(got[2].1, "Paste");
    assert!(got.iter().all(|i| i.0 != menu_item::ABOUT));
}

#[test]
fn a_secondary_click_opens_the_menu_and_paste_asks_for_the_clipboard() {
    let mut e = editor(Lang::En);
    e.set_paste_from(km_one()).unwrap();
    secondary_click(&mut e);
    assert!(e.ui.menu_owner().is_some(), "the menu is open");
    // the open menu is the one of the text: choosing "Paste from KM One" reports its id
    let owner = e.ui.menu_owner().unwrap();
    e.ui.close_menu();
    e.actions(vec![Action {
        node: owner,
        kind: ultar_ui::event::ActionKind::MenuChosen(menu_item::PASTE),
    }])
    .unwrap();
    assert!(e.take_out().contains(&Out::Paste), "as Ctrl+V");
    // with a selection, Copy is on and puts it on the clipboard
    for c in "abc".chars() {
        e.key(Event::Key {
            key: Key::Char(c),
            modifiers: Modifiers::NONE,
        })
        .unwrap();
    }
    e.key(Event::Key {
        key: Key::Char('a'),
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        },
    })
    .unwrap();
    assert!(!items(&e)[1].2, "Copy on with a selection");
    let node =
        e.ui.a11y_tree()
            .into_iter()
            .find(|n| n.name == Some(ultar_ui::widgets::Label::key("editor.text")))
            .unwrap()
            .id;
    e.actions(vec![Action {
        node,
        kind: ultar_ui::event::ActionKind::MenuChosen(menu_item::COPY),
    }])
    .unwrap();
    assert!(e.take_out().contains(&Out::Copy("abc".into())));
}

/// A key as the window hands it on: to the text while that has the keyboard, else to the widgets.
fn press(e: &mut Editor, key: Key, shift: bool) {
    let modifiers = Modifiers {
        shift,
        ..Modifiers::NONE
    };
    let event = Event::Key { key, modifiers };
    if e.takes_keys() && keys::for_text(key, modifiers) {
        return e.key(event).unwrap();
    }
    e.ui.handle(Event::Modifiers { modifiers });
    let done = e.ui.handle(event);
    e.actions(done.actions).unwrap();
}

/// Without a mouse: Shift+F10 (or the menu key) opens the menu of the text, and the menu then has
/// the keys – the arrows choose in it, Enter takes, Escape closes. Before, the text swallowed them
/// all (two installed devices, 25.12.2026).
#[test]
fn the_menu_opens_and_is_used_from_the_keyboard() {
    let mut e = editor(Lang::En);
    e.set_paste_from(km_one()).unwrap();
    e.ui.layout();
    for (key, shift) in [(Key::F(10), true), (Key::Menu, false)] {
        press(&mut e, key, shift);
        assert!(e.ui.menu_owner().is_some(), "{key:?} opens the menu");
        press(&mut e, Key::Escape, false);
        assert!(e.ui.menu_owner().is_none(), "Escape closes it");
    }
    press(&mut e, Key::F(10), true);
    press(&mut e, Key::Enter, false);
    assert!(e.ui.menu_owner().is_none());
    assert!(
        e.take_out().contains(&Out::Paste),
        "the first item that is on"
    );
    assert_eq!(
        e.doc.buffer.text, "",
        "Enter was the menu's, not a new line"
    );
    press(&mut e, Key::Char('x'), false);
    assert!(e.doc.dirty(), "the text has the keys again");
}
