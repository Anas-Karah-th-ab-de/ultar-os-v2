//! The menu of every text field (OFFEN-PLAN 6.10, board *MeshClipboard*): a secondary click
//! or the menu key opens Cut, Copy, Paste and Select all, which act as their keys; when the
//! clipboard holds another device's entry, Paste names the device and a line says what it is.
//! A field with a menu of its own keeps that one; a password field gives nothing out.

mod common;

use common::center;
use ultar_ui::event::{ActionKind, Event, Key, Modifiers, PointerButton, Response};
use ultar_ui::geom::Point;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{edit_item, NodeId, PasteFrom, Ui};
use ultar_ui::widgets::{Label, Menu, MenuItem, TextField};
use ultar_ui::{Lang, Size};

fn secondary(ui: &mut Ui, pos: Point) -> Response {
    ui.handle(Event::PointerDown {
        pos,
        button: PointerButton::Secondary,
    })
}

fn key(ui: &mut Ui, key: Key) -> Response {
    ui.handle(Event::Key {
        key,
        modifiers: Modifiers::NONE,
    })
}

/// The texts of the open menu's items, as the screen reader hears them.
fn menu_texts(ui: &mut Ui) -> String {
    let tr = ui.translator().clone();
    let all = ui.a11y_tree();
    let texts: Vec<String> = all
        .iter()
        .map(|n| n.describe(&tr).replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    texts.join("\n")
}

fn field(lang: Lang, text: &str) -> (Ui, NodeId) {
    let mut ui = common::ui(lang, ThemeKind::Dark, Size::new(480.0, 360.0));
    let root = ui.root();
    let id = ui
        .add(root, TextField::new(Label::key("demo.name")).text(text))
        .unwrap();
    (ui, id)
}

fn km_one() -> PasteFrom {
    PasteFrom {
        device: "KM One".into(),
        image: false,
        size: 214,
        age_s: 20,
    }
}

/// Steps `n` times down the open menu by keyboard (opened by pointer nothing is highlighted:
/// one step reaches the first item) and chooses.
fn choose(ui: &mut Ui, n: usize) -> Response {
    for _ in 0..n {
        key(ui, Key::ArrowDown);
    }
    key(ui, Key::Enter)
}

/// Chooses the item `item` of the open menu of the field `f` by keyboard.
fn choose_item(ui: &mut Ui, f: NodeId, item: u32) -> Response {
    let menu = ui.edit_menu(f).expect("a text field");
    let at = menu.items.iter().position(|i| i.id == item).expect("item");
    for _ in 0..12 {
        if ui.menu_position().and_then(|p| p.1) == Some(at) {
            break;
        }
        key(ui, Key::ArrowDown);
    }
    assert_eq!(ui.menu_position().and_then(|p| p.1), Some(at));
    key(ui, Key::Enter)
}

#[test]
fn a_secondary_click_on_a_field_opens_its_menu_and_it_acts_as_the_keys() {
    let (mut ui, f) = field(Lang::En, "Ultar");
    let pos = center(&mut ui, f);
    let opened = secondary(&mut ui, pos);
    assert!(opened.consumed);
    assert_eq!(opened.actions[0].kind, ActionKind::Opened);
    assert_eq!(ui.menu_owner(), Some(f));
    assert_eq!(ui.focused(), Some(f), "the field has the focus");
    let t = menu_texts(&mut ui);
    for word in ["Cut", "Copy", "Paste", "Select all"] {
        assert!(t.contains(word), "{word}: {t}");
    }
    assert!(
        !t.contains("Paste from"),
        "nothing from another device: {t}"
    );
    // Select all (the 4th), then Copy from a new menu: the window gets the text
    let all = choose_item(&mut ui, f, edit_item::ALL);
    assert!(
        all.actions
            .iter()
            .all(|a| !matches!(a.kind, ActionKind::MenuChosen(_))),
        "the toolkit acts itself, the app sees no item"
    );
    assert!(ui.menu_owner().is_none(), "closed");
    secondary(&mut ui, pos);
    choose_item(&mut ui, f, edit_item::COPY);
    assert_eq!(ui.take_copy().as_deref(), Some("Ultar"));
    // Paste asks the window for the clipboard, as Ctrl+V
    secondary(&mut ui, pos);
    choose_item(&mut ui, f, edit_item::PASTE);
    assert!(ui.take_paste(), "Paste asks for the clipboard");
    // Cut takes the text out
    secondary(&mut ui, pos);
    let cut = choose_item(&mut ui, f, edit_item::CUT);
    assert!(cut
        .actions
        .iter()
        .any(|a| a.kind == ActionKind::TextChanged));
    assert_eq!(ui.take_copy().as_deref(), Some("Ultar"));
    assert_eq!(ui.text(f).unwrap(), "");
    // the menu key opens it too
    ui.focus(f).unwrap();
    assert_eq!(key(&mut ui, Key::Menu).actions[0].kind, ActionKind::Opened);
    assert_eq!(ui.menu_owner(), Some(f));
}

#[test]
fn another_devices_entry_is_named_in_every_fields_menu() {
    let (mut ui, f) = field(Lang::En, "");
    ui.set_paste_from(Some(km_one()));
    let pos = center(&mut ui, f);
    secondary(&mut ui, pos);
    let t = menu_texts(&mut ui);
    assert!(t.contains("Paste from KM One"), "{t}");
    assert!(
        t.contains("Text · 214 characters · 20 s ago · from a paired device"),
        "{t}"
    );
    // the line is no command: Paste is the 3rd item, the line the 4th
    let menu = ui.edit_menu(f).unwrap();
    let ids: Vec<u32> = menu.items.iter().map(|i| i.id).collect();
    assert_eq!(
        ids,
        [
            edit_item::CUT,
            edit_item::COPY,
            edit_item::PASTE,
            edit_item::ABOUT,
            edit_item::ALL
        ]
    );
    assert!(menu.items[3].disabled && menu.items[0].disabled && menu.items[1].disabled);
    // Arabic as on the board
    let (mut ar, f) = field(Lang::Ar, "");
    ar.set_paste_from(Some(km_one()));
    let pos = center(&mut ar, f);
    secondary(&mut ar, pos);
    let t = menu_texts(&mut ar);
    assert!(t.contains("لصق من KM One"), "{t}");
    assert!(
        t.contains("نص · 214 حرفاً · قبل 20 ثانية · من جهاز مقترن"),
        "{t}"
    );
    // counter-check: the entry withdrawn, a plain Paste again
    ui.close_menu();
    ui.set_paste_from(None);
    let pos = center(&mut ui, f);
    secondary(&mut ui, pos);
    let t = menu_texts(&mut ui);
    assert!(!t.contains("KM One") && t.contains("Paste"), "{t}");
}

#[test]
fn counter_check_a_fields_own_menu_and_a_password_field() {
    // a menu the app set on the field goes first
    let (mut ui, f) = field(Lang::En, "abc");
    let own = Menu::new(vec![MenuItem::new(7, Label::key("demo.name"))]);
    ui.set_context_menu(f, Some(own)).unwrap();
    let pos = center(&mut ui, f);
    secondary(&mut ui, pos);
    assert_eq!(
        choose(&mut ui, 1).actions[0].kind,
        ActionKind::MenuChosen(7)
    );
    // a password field: the menu is there, but Cut and Copy stay off with all selected
    let mut ui = common::ui(Lang::En, ThemeKind::Dark, Size::new(480.0, 360.0));
    let root = ui.root();
    let p = ui
        .add(root, TextField::password(Label::key("demo.name")))
        .unwrap();
    ui.set_text(p, "geheim").unwrap();
    ui.focus(p).unwrap();
    ui.handle(Event::Key {
        key: Key::Char('a'),
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        },
    });
    let menu = ui.edit_menu(p).unwrap();
    assert!(menu.items[0].disabled && menu.items[1].disabled);
    // not a text field: no menu
    assert!(ui.edit_menu(root).is_none());
}
