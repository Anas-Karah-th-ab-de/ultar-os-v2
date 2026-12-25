//! Typing without keys (`app/text.rs`): the browser says which text field is typed in – the
//! compositor's on-screen keyboard shows for it – and takes that keyboard's text; a remote
//! control types in a field only after OK. Headless over the test engine.

mod common;

use common::*;
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;
use ultar_web::app::Browser;
use ultar_web::engine::test_engine::{Recorded, TestEngine};
use ultar_web::engine::{EngineEvent, KeyInput, TabId};

/// Kind codes of the input method (`ultar-ime`).
const TEXT: u8 = 0;
const ADDRESS: u8 = 7;
const SEARCH: u8 = 8;
/// Linux key codes.
const ENTER: u16 = 28;
const BACK: u16 = 158;

fn press(b: &mut Browser<TestEngine>, code: u16, pressed: bool) {
    let ui_event = match (code, pressed) {
        (ENTER, true) => Some(Key::Enter),
        (BACK, true) => Some(Key::Escape),
        _ => None,
    }
    .map(|key| Event::Key {
        key,
        modifiers: Modifiers::NONE,
    });
    let key = KeyInput {
        code,
        character: 0,
        modifiers: 0,
        pressed,
    };
    b.key(key, ui_event).unwrap();
    b.pump(None).unwrap();
}

fn tap(b: &mut Browser<TestEngine>, code: u16) {
    press(b, code, true);
    press(b, code, false);
}

/// A browser on a page, the page with the keyboard; the engine's tab.
fn on_a_page(remote: bool) -> (Browser<TestEngine>, TabId) {
    let mut b = browser(Lang::En, ThemeKind::Light).with_remote(remote);
    open(&mut b, "a.example");
    open(&mut b, "b.example");
    let page = b.chrome().page.unwrap();
    b.ui_mut().focus(page).unwrap();
    let tab = b.state().tabs.active().unwrap().engine;
    (b, tab)
}

fn field(b: &mut Browser<TestEngine>, tab: TabId, kind: Option<u8>) {
    b.engine_event(EngineEvent::TextField { tab, field: kind })
        .unwrap();
}

/// The keys the page got, as (code, character, pressed).
fn page_keys(b: &Browser<TestEngine>) -> Vec<(u16, u32, bool)> {
    b.engine()
        .recorded()
        .iter()
        .filter_map(|r| match r {
            Recorded::Key(_, k) => Some((k.code, k.character, k.pressed)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_fields_of_the_window_are_said_to_the_keyboard() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    // a new tab starts in the search field of the start page
    assert_eq!(b.text_input(), Some(TEXT));
    let address = b.chrome().address;
    b.ui_mut().focus(address).unwrap();
    assert_eq!(b.text_input(), Some(ADDRESS));
    // the keyboard's text goes into the field, its Enter opens the address
    b.ui_mut().set_text(address, "").unwrap();
    b.text("a.example").unwrap();
    assert_eq!(b.ui().text(address).unwrap(), "a.example");
    tap(&mut b, ENTER);
    assert_eq!(b.state().tabs.active().unwrap().url, "https://a.example/");
    // the page has the keyboard now and no field of it was named: no keyboard on the screen
    assert_eq!(b.ui().focused(), b.chrome().page);
    assert_eq!(b.text_input(), None);
}

#[test]
fn a_field_of_the_page_is_typed_in_with_the_keyboard() {
    let (mut b, tab) = on_a_page(false);
    assert_eq!(b.text_input(), None);
    field(&mut b, tab, Some(SEARCH));
    assert_eq!(b.text_input(), Some(SEARCH));
    let before = page_keys(&b).len();
    b.text("hé\n").unwrap();
    // every character as a key press and release; a control character is no text
    assert_eq!(
        page_keys(&b)[before..],
        [
            (0, 'h' as u32, true),
            (0, 'h' as u32, false),
            (0, 'é' as u32, true),
            (0, 'é' as u32, false)
        ]
    );
    // with the address field focused the page's field is not the one typed in
    let address = b.chrome().address;
    b.ui_mut().focus(address).unwrap();
    assert_eq!(b.text_input(), Some(ADDRESS));
    let page = b.chrome().page.unwrap();
    b.ui_mut().focus(page).unwrap();
    assert_eq!(b.text_input(), Some(SEARCH));
    field(&mut b, tab, None);
    assert_eq!(b.text_input(), None);
    // a field of a tab that is not shown is not typed in; a crashed page has no field
    field(&mut b, TabId(4040), Some(TEXT));
    assert_eq!(b.text_input(), None);
    field(&mut b, tab, Some(TEXT));
    b.engine_event(EngineEvent::Crashed { tab }).unwrap();
    assert_eq!(b.text_input(), None);
}

#[test]
fn a_remote_types_in_a_field_of_the_page_only_after_ok() {
    let (mut b, tab) = on_a_page(true);
    // the page focused a field itself (or the arrows reached it): no keyboard yet
    field(&mut b, tab, Some(SEARCH));
    assert_eq!(b.text_input(), None);
    let before = page_keys(&b).len();
    // OK begins the typing; the page gets neither its press nor its release
    tap(&mut b, ENTER);
    assert_eq!(b.text_input(), Some(SEARCH));
    assert_eq!(page_keys(&b).len(), before);
    b.text("q").unwrap();
    // the keyboard's Enter goes to the field (it submits) and the typing is over
    tap(&mut b, ENTER);
    assert_eq!(
        page_keys(&b)[before..],
        [
            (0, 'q' as u32, true),
            (0, 'q' as u32, false),
            (ENTER, 0, true),
            (ENTER, 0, false)
        ]
    );
    assert_eq!(b.text_input(), None);
    // without a field OK is the page's key (it opens the focused link)
    field(&mut b, tab, None);
    let before = page_keys(&b).len();
    tap(&mut b, ENTER);
    assert_eq!(
        page_keys(&b)[before..],
        [(ENTER, 0, true), (ENTER, 0, false)]
    );
}

#[test]
fn back_ends_the_typing_of_a_remote_and_the_page_stays() {
    let (mut b, tab) = on_a_page(true);
    field(&mut b, tab, Some(TEXT));
    tap(&mut b, ENTER);
    assert_eq!(b.text_input(), Some(TEXT));
    tap(&mut b, BACK);
    assert_eq!(b.text_input(), None);
    assert_eq!(b.state().tabs.active().unwrap().url, "https://b.example/");
    // the field still has the page's focus: OK types again, the next Back goes back a page
    tap(&mut b, ENTER);
    assert_eq!(b.text_input(), Some(TEXT));
    tap(&mut b, BACK);
    tap(&mut b, BACK);
    assert_eq!(b.state().tabs.active().unwrap().url, "https://a.example/");
}

#[test]
fn a_field_the_person_pressed_is_typed_in_at_once() {
    let (mut b, tab) = on_a_page(true);
    let page = b.chrome().page.unwrap();
    let pos = center(&mut b, page);
    click_at(&mut b, pos, PointerButton::Primary);
    field(&mut b, tab, Some(TEXT));
    assert_eq!(b.text_input(), Some(TEXT));
    // a field the focus reaches after a key waits for OK again
    field(&mut b, tab, None);
    press(&mut b, 108, true);
    field(&mut b, tab, Some(TEXT));
    assert_eq!(b.text_input(), None);
}

#[test]
fn back_with_nothing_behind_opens_the_menu_for_a_remote() {
    let mut b = browser(Lang::En, ThemeKind::Light).with_remote(true);
    open(&mut b, "only.example");
    assert_eq!(b.ui().focused(), b.chrome().page);
    tap(&mut b, BACK);
    assert!(b.ui().menu_owner().is_some());
    assert_eq!(
        b.state().tabs.active().unwrap().url,
        "https://only.example/"
    );
    // without a remote control Back stays what it was
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "only.example");
    tap(&mut b, BACK);
    assert!(b.ui().menu_owner().is_none());
}

#[test]
fn a_remote_ends_and_begins_the_typing_in_a_field_of_the_window() {
    let mut b = browser(Lang::En, ThemeKind::Light).with_remote(true);
    let start = b.chrome().start_search.unwrap();
    // the browser put the focus into the search field itself: typed in at once
    assert_eq!(b.ui().focused(), Some(start));
    assert_eq!(b.text_input(), Some(TEXT));
    // Back ends the typing (the keyboard goes), the focus stays; no menu opens over it
    tap(&mut b, BACK);
    assert_eq!(b.ui().focused(), Some(start));
    assert_eq!(b.text_input(), None);
    assert!(b.ui().menu_owner().is_none());
    // OK begins it again
    tap(&mut b, ENTER);
    assert_eq!(b.text_input(), Some(TEXT));
}

/// The address reads left to right in an Arabic window too: the field's paragraph is LTR (it
/// showed `/https://…`, G1 18.12., OFFEN-PLAN 11.24 (d)); the window itself stays RTL.
#[test]
fn the_address_field_is_left_to_right_in_an_arabic_window() {
    use ultar_ui::widgets::{TextDirection, Widget};
    let b = browser(Lang::Ar, ThemeKind::Dark);
    let field = b.chrome().address;
    match b.ui().widget(field) {
        Some(Widget::TextField(f)) => {
            assert_eq!(f.direction, TextDirection::Ltr);
            assert!(f.is_search(), "still the search field of the board");
        }
        _ => panic!("the address field is no text field"),
    }
}

const V: u16 = 47;
const CTRL: u8 = 2;

fn ctrl_v(b: &mut Browser<TestEngine>) {
    for pressed in [true, false] {
        let key = KeyInput {
            code: V,
            character: 0,
            modifiers: CTRL,
            pressed,
        };
        let ui_event = pressed.then_some(Event::Key {
            key: Key::Char('v'),
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::NONE
            },
        });
        b.key(key, ui_event).unwrap();
    }
}

fn typed(b: &Browser<TestEngine>) -> String {
    page_keys(b)
        .iter()
        .filter(|(code, _, pressed)| *code == 0 && *pressed)
        .filter_map(|(_, c, _)| char::from_u32(*c))
        .collect()
}

/// The texts put into the page's field.
fn inserted(b: &Browser<TestEngine>) -> Vec<String> {
    let text = |r: &Recorded| match r {
        Recorded::Insert(_, text) => Some(text.clone()),
        _ => None,
    };
    b.engine().recorded().iter().filter_map(text).collect()
}

/// Whether the window shows the message of `key`.
fn said(b: &mut Browser<TestEngine>, key: &str) -> bool {
    let tr = b.ui().translator().clone();
    let wanted = tr.t(key).into_owned();
    let tree = b.ui_mut().a11y_tree();
    let mut names = tree.iter().filter_map(|n| n.name.as_ref());
    names.any(|n| n.resolve(&tr) == wanted)
}

fn pastes(b: &Browser<TestEngine>) -> usize {
    let paste = ultar_web::engine::page_ui::EditCommand::Paste;
    let of = |r: &&Recorded| matches!(r, Recorded::Edit(_, c) if *c == paste);
    b.engine().recorded().iter().filter(of).count()
}

/// OFFEN-PLAN 2.10b: a text copied in another program comes into the page's field (before, Ctrl+V
/// reached only the engine, which knows nothing but its own copies).
#[test]
fn ctrl_v_brings_the_systems_clipboard_into_the_pages_field() {
    let (mut b, tab) = on_a_page(false);
    // no field: the key is the page's
    ctrl_v(&mut b);
    assert!(!b.take_paste());
    assert_eq!(page_keys(&b).len(), 2);
    field(&mut b, tab, Some(TEXT));
    ctrl_v(&mut b);
    assert_eq!(
        page_keys(&b).len(),
        2,
        "neither press nor release reach the page"
    );
    assert!(b.take_paste() && !b.take_paste(), "asked once");
    b.pasted(Some("Grüße\r\nمرحبا\n")).unwrap();
    // as a whole, with its lines: the engine knows whether the field has several
    assert_eq!(inserted(&b), ["Grüße\nمرحبا\n"]);
    assert_eq!((typed(&b).as_str(), pastes(&b)), ("", 0));
    // what the page copied itself is pasted by the engine, with its formatting
    let text = "aus der Seite".to_owned();
    b.engine_event(EngineEvent::Copied { text }).unwrap();
    ctrl_v(&mut b);
    assert!(b.take_paste());
    b.pasted(Some("aus der Seite")).unwrap();
    assert_eq!((pastes(&b), inserted(&b).len()), (1, 1));
    // the person went to the address field before the text came: it is typed nowhere
    ctrl_v(&mut b);
    assert!(b.take_paste());
    let address = b.chrome().address;
    b.ui_mut().focus(address).unwrap();
    b.pasted(Some("zu spät")).unwrap();
    assert_eq!((typed(&b).as_str(), inserted(&b).len()), ("", 1));
}

/// The host of an older bundle cannot take a text as a whole: it is typed, in one line, so that
/// no line break sends a form.
#[test]
fn an_older_engine_gets_the_text_typed_in_one_line() {
    let (mut b, tab) = on_a_page(false);
    b.engine_mut().without_insert();
    field(&mut b, tab, Some(TEXT));
    ctrl_v(&mut b);
    assert!(b.take_paste());
    b.pasted(Some("Grüße\nمرحبا")).unwrap();
    assert_eq!(typed(&b), "Grüße مرحبا");
    assert!(inserted(&b).is_empty());
}

/// A long text goes in several messages, whole and in order; what no page takes at once is said.
#[test]
fn a_long_text_arrives_whole_and_a_cut_one_is_said() {
    use ultar_web::engine::page_ui::MAX_COPIED;
    let (mut b, tab) = on_a_page(false);
    field(&mut b, tab, Some(TEXT));
    let long = "Zeile ب\n".repeat(MAX_COPIED / 6);
    assert!(long.len() > MAX_COPIED && long.len() < 3 * MAX_COPIED);
    ctrl_v(&mut b);
    assert!(b.take_paste());
    b.pasted(Some(&long)).unwrap();
    let parts = inserted(&b);
    assert!(parts.len() > 1 && parts.iter().all(|p| p.len() <= MAX_COPIED));
    assert_eq!(parts.concat(), long);
    assert!(!said(&mut b, "web.paste.cut"));
    ctrl_v(&mut b);
    assert!(b.take_paste());
    b.pasted(Some(&"x".repeat(4 * MAX_COPIED))).unwrap();
    assert!(said(&mut b, "web.paste.cut"));
}

#[test]
fn the_address_field_pastes_and_copies_with_the_systems_clipboard() {
    let (mut b, _) = on_a_page(false);
    let address = b.chrome().address;
    b.ui_mut().focus(address).unwrap();
    b.ui_mut().set_text(address, "").unwrap();
    ctrl_v(&mut b);
    assert!(b.take_paste());
    b.pasted(Some("ultar.example/seite")).unwrap();
    assert_eq!(b.ui().text(address).unwrap(), "ultar.example/seite");
    for c in ['a', 'c'] {
        let modifiers = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        let key = Key::Char(c);
        b.ui_mut().handle(Event::Key { key, modifiers });
    }
    assert_eq!(b.take_copy().as_deref(), Some("ultar.example/seite"));
}
