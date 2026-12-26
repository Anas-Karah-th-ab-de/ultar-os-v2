//! The toolbar and the tabs in a narrow window (draft boards BrowserCompact, BrowserCompactTyping,
//! BrowserTabs): a phone's, or one docked beside another. Before, the address had 6 points of the
//! 360, and a second tab lay outside of the window.

mod common;

use common::*;
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{A11yNode, NodeId, Role};
use ultar_ui::{Lang, Point, Rect};
use ultar_web::app::{Browser, Overlay};
use ultar_web::chrome::Act;
use ultar_web::engine::test_engine::TestEngine;
use ultar_web::engine::KeyInput;

const LANGS: [Lang; 3] = [Lang::Ar, Lang::De, Lang::En];
const WIDTHS: [f32; 4] = [320.0, 360.0, 480.0, 720.0];
/// The least size of a target for a finger and for a pointer (design/tokens.toml).
const TOUCH: f32 = 44.0;
const POINTER: f32 = 32.0;

const SITE: &str = "ein.example";
const PAGE: &str = "https://ein.example/";

fn narrow(lang: Lang, width: f32) -> Browser<TestEngine> {
    let mut b = browser(lang, ThemeKind::Light);
    resize(&mut b, width, 640.0);
    b
}

fn rect(b: &mut Browser<TestEngine>, node: NodeId) -> Rect {
    b.ui_mut().layout();
    b.ui().rect(node).expect("it is shown")
}

/// `true` when the node is in the window's tree.
fn stands(b: &Browser<TestEngine>, node: NodeId) -> bool {
    b.ui().widget(node).is_some()
}

fn address(b: &Browser<TestEngine>) -> String {
    let field = b.chrome().address;
    b.ui().text(field).unwrap().to_owned()
}

/// The marked part of the address.
fn marked(b: &mut Browser<TestEngine>) -> String {
    let field = b.chrome().address;
    let tree = b.ui_mut().a11y_tree();
    let node = tree.iter().find(|n| n.id == field).expect("in the tree");
    let (from, to) = b.ui().a11y_caret(node).unwrap();
    let text = address(b);
    text.chars().skip(from).take(to - from).collect()
}

/// A key as the window hands it on: its code, and what the toolkit makes of it.
fn key(b: &mut Browser<TestEngine>, code: u16, key: Key, shift: bool) {
    let input = KeyInput {
        code,
        character: 0,
        modifiers: u8::from(shift),
        pressed: true,
    };
    let modifiers = Modifiers {
        shift,
        ..Modifiers::NONE
    };
    b.key(input, Some(Event::Key { key, modifiers })).unwrap();
}

fn press(b: &mut Browser<TestEngine>, act: Act) {
    let node = b.chrome().node(act).expect("it is there");
    click(b, node);
}

/// What stands in the toolbar, in the order of reading.
fn bar(b: &mut Browser<TestEngine>) -> Vec<Rect> {
    let toolbar = b.chrome().toolbar;
    let parts = b.ui().children(toolbar).to_vec();
    parts.into_iter().map(|part| rect(b, part)).collect()
}

/// Every part of a bar lies in the window, beside the one before it, and is a whole target.
fn fits(parts: &[Rect], lang: Lang, width: f32, target: f32, what: &str) {
    let mut end = 0.0;
    for part in parts {
        let from = match lang {
            Lang::Ar => width - part.right(),
            _ => part.x,
        };
        assert!(from >= end && from + part.w <= width, "{what}: {parts:?}");
        assert!(part.w >= target && part.h >= target, "{what}: {parts:?}");
        end = from + part.w;
    }
}

#[test]
fn the_address_has_half_of_the_window_and_every_button_is_a_whole_target() {
    for (lang, width) in LANGS.into_iter().flat_map(|l| WIDTHS.map(|w| (l, w))) {
        let what = format!("{lang:?} {width}");
        let mut b = narrow(lang, width);
        open(&mut b, PAGE);
        let compact = width < 600.0;
        let target = if compact { TOUCH } else { POINTER };
        let parts = bar(&mut b);
        fits(&parts, lang, width, target, &what);
        let (back, field, menu) = (b.chrome().back, b.chrome().address, b.chrome().menu);
        let field = rect(&mut b, field);
        assert!(field.w >= width / 2.0, "{what}: {field:?}");
        // "Back" stands first, the menu last, in the direction of the language
        assert_eq!(parts.first(), Some(&rect(&mut b, back)), "{what}");
        assert_eq!(parts.last(), Some(&rect(&mut b, menu)), "{what}");
        assert_eq!(parts.len(), if compact { 3 } else { 7 }, "{what}");
        let shown = if compact { SITE } else { PAGE };
        assert_eq!(address(&b), shown, "{what}");
        nothing_cut(&mut b, &format!("f1-schmal-{width}-{}", lang.code()));
    }
}

/// With the focus the address has the whole width, all of it stands there, and the first letter
/// takes its place.
#[test]
fn typing_gives_the_address_the_whole_width() {
    for (lang, width) in LANGS.into_iter().flat_map(|l| WIDTHS.map(|w| (l, w))) {
        let what = format!("{lang:?} {width}");
        let mut b = narrow(lang, width);
        open(&mut b, PAGE);
        let whole = bar(&mut b);
        press(&mut b, Act::Address);
        let field = b.chrome().address;
        assert_eq!(b.ui().focused(), Some(field), "{what}");
        assert_eq!(address(&b), PAGE, "{what}");
        let wide = rect(&mut b, field);
        if width >= 600.0 {
            assert_eq!(bar(&mut b), whole, "{what}: nothing moves");
            continue;
        }
        assert_eq!(bar(&mut b), [wide], "{what}: it is alone");
        let whole_width = wide.w >= width - 16.0;
        assert!(whole_width && wide.h >= TOUCH, "{what}: {wide:?}");
        assert_eq!(marked(&mut b), PAGE, "{what}");
        nothing_cut(&mut b, &format!("f1-schmal-tippen-{width}-{}", lang.code()));
        type_text(&mut b, "zwei");
        assert_eq!(address(&b), "zwei", "{what}");
        assert_eq!(bar(&mut b), [wide], "{what}: it stays so");
        // Escape: all as before, and the page has the keyboard
        key(&mut b, 1, Key::Escape, false);
        assert_eq!(bar(&mut b), whole, "{what}");
        assert_eq!(address(&b), SITE, "{what}");
        assert_eq!(b.ui().focused(), b.chrome().page, "{what}");
        // Ctrl+L leads there, too, and Enter away from it
        shortcut(&mut b, 38, 2);
        assert_eq!(bar(&mut b), [wide], "{what}");
        type_enter(&mut b, "zwei.example");
        assert_eq!(bar(&mut b), whole, "{what}");
        assert_eq!(address(&b), "zwei.example", "{what}");
        assert!(!b.ui().is_disabled(b.chrome().back), "{what}");
    }
}

/// The keyboard goes from the address to the buttons beside it, although they were gone.
#[test]
fn tab_leads_from_the_address_to_its_neighbours() {
    for lang in LANGS {
        let mut b = narrow(lang, 360.0);
        open(&mut b, PAGE);
        open(&mut b, "zwei.example");
        for (shift, next) in [(false, Act::Menu), (true, Act::Back)] {
            shortcut(&mut b, 38, 2);
            assert!(!stands(&b, b.chrome().menu) && !stands(&b, b.chrome().back));
            key(&mut b, 15, Key::Tab, shift);
            assert_eq!(b.ui().focused(), b.chrome().node(next), "{lang:?}");
            assert_eq!(bar(&mut b).len(), 3, "{lang:?}");
            // and back into it: it is marked, as after Ctrl+L
            key(&mut b, 15, Key::Tab, !shift);
            assert_eq!(b.ui().focused(), Some(b.chrome().address), "{lang:?}");
            assert_eq!(marked(&mut b), "https://zwei.example/", "{lang:?}");
            assert_eq!(bar(&mut b).len(), 1, "{lang:?}");
        }
    }
    // in a wide window the keyboard marks it, too: the caret stands behind the site
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "ein.example/weit/weg");
    let reload = b.chrome().reload;
    b.ui_mut().focus(reload).unwrap();
    key(&mut b, 15, Key::Tab, false);
    assert_eq!(marked(&mut b), "https://ein.example/weit/weg");
}

/// What ends the typing: a press on the page, one beside everything, the key Back; the phone's
/// keyboard goes with it.
#[test]
fn a_press_elsewhere_and_the_key_back_end_the_typing() {
    let mut b = narrow(Lang::De, 360.0);
    let below = Point::new(180.0, 600.0);
    let types = |b: &mut Browser<TestEngine>| {
        press(b, Act::Address);
        type_text(b, "zwei");
        assert!(b.chrome().is_typing() && b.text_input().is_some());
    };
    let over = |b: &mut Browser<TestEngine>, how: &str| {
        assert!(!b.chrome().is_typing(), "{how}");
        assert_eq!(b.text_input(), None, "{how}");
        assert_eq!(bar(b).len(), 3, "{how}");
    };
    // the start page has no page that could take the keyboard
    types(&mut b);
    click_at(&mut b, below, PointerButton::Primary);
    over(&mut b, "beside, start page");
    assert_eq!(address(&b), "");
    types(&mut b);
    b.pointer(Event::TouchDown { id: 1, pos: below }).unwrap();
    b.pointer(Event::TouchUp { id: 1, pos: below }).unwrap();
    over(&mut b, "a finger, start page");
    types(&mut b);
    shortcut(&mut b, 158, 0);
    over(&mut b, "Back, start page");
    // its field is another one: there the typing goes on
    types(&mut b);
    press(&mut b, Act::StartSearch);
    assert!(!b.chrome().is_typing() && b.text_input().is_some());
    open(&mut b, PAGE);
    types(&mut b);
    click_at(&mut b, below, PointerButton::Primary);
    over(&mut b, "a press on the page");
    assert_eq!(address(&b), SITE);
    types(&mut b);
    shortcut(&mut b, 158, 0);
    over(&mut b, "Back, page");
    assert_eq!(b.state().tabs.active().unwrap().url, PAGE, "it stays");
    // a press on another tab leads there
    types(&mut b);
    press(&mut b, Act::NewTab);
    assert!(!b.chrome().is_typing());
    assert_eq!(b.state().tabs.len(), 2);
}

/// An address that is not opened: the card can be read, no keyboard covers it.
#[test]
fn a_card_in_place_of_the_page_ends_the_typing() {
    let addresses = [
        "192.168.0.1",
        "http://localhost:8080/",
        "ein.example/certificate/3",
    ];
    for address in addresses {
        let mut b = narrow(Lang::De, 360.0);
        open(&mut b, address);
        assert!(b.state().tabs.active().unwrap().refused.is_some());
        assert!(!b.chrome().is_typing(), "{address}");
        assert_eq!(b.text_input(), None, "{address}");
        assert_eq!(bar(&mut b).len(), 3, "{address}");
        let has = b.ui().focused().and_then(|n| b.chrome().act(n));
        let keyboard = [Some(Act::Menu), Some(Act::LeaveRefused)];
        assert!(keyboard.contains(&has), "{address}: {has:?}");
    }
}

/// The rows of the open menu: (what they are called, whether they can be chosen).
fn menu_rows(b: &mut Browser<TestEngine>) -> Vec<(String, bool)> {
    let tree = b.ui_mut().a11y_tree();
    let tr = b.ui().translator();
    let said = |n: A11yNode| {
        let name = n.name.map(|l| l.resolve(tr).into_owned());
        (name.unwrap_or_default(), !n.state.disabled)
    };
    let rows = tree.into_iter().filter(|n| n.role == Role::MenuItem);
    rows.map(said).collect()
}

/// Opens the browser menu, reads it and closes it again.
fn menu(b: &mut Browser<TestEngine>) -> Vec<(String, bool)> {
    press(b, Act::Menu);
    let rows = menu_rows(b);
    b.escape().unwrap();
    rows
}

/// Chooses a row of the browser menu with the pointer.
fn choose(b: &mut Browser<TestEngine>, name: &str) {
    press(b, Act::Menu);
    let tree = b.ui_mut().a11y_tree();
    let tr = b.ui().translator();
    let named = |n: &&A11yNode| n.name.as_ref().is_some_and(|l| l.resolve(tr) == name);
    let mut rows = tree.iter().filter(|n| n.role == Role::MenuItem);
    let row = rows.find(named).expect("the row").rect;
    assert!(row.h >= TOUCH && row.x >= 0.0, "{name}: {row:?}");
    click_at(b, row.center(), PointerButton::Primary);
}

/// What has no button in a compact window stands in its menu, and does the same there.
#[test]
fn forward_and_reload_move_into_the_menu() {
    for (lang, width) in LANGS.into_iter().flat_map(|l| WIDTHS.map(|w| (l, w))) {
        let what = format!("{lang:?} {width}");
        let mut b = narrow(lang, width);
        let words = ["web.forward", "web.reload", "web.stop"];
        let words = words.map(|key| b.ui().translator().t(key).into_owned());
        let [forward, reload, stop] = words;
        if width >= 600.0 {
            let rows = menu(&mut b);
            assert!(!rows.iter().any(|(n, _)| [&forward, &reload].contains(&n)));
            continue;
        }
        let first = |b: &mut Browser<TestEngine>| [0, 1].map(|n| menu(b)[n].clone());
        let rows = [(forward.clone(), false), (reload.clone(), false)];
        assert_eq!(first(&mut b), rows, "{what}: nothing to load");
        open(&mut b, "a.example");
        open(&mut b, "b.example");
        press(&mut b, Act::Back);
        assert_eq!(address(&b), "a.example", "{what}");
        let rows = [(forward.clone(), true), (reload.clone(), true)];
        assert_eq!(first(&mut b), rows, "{what}");
        press(&mut b, Act::Menu);
        nothing_cut(&mut b, &format!("f1-schmal-menue-{width}-{}", lang.code()));
        b.escape().unwrap();
        choose(&mut b, &forward);
        assert_eq!(address(&b), "b.example", "{what}");
        // while a page loads the same row stops it
        open(&mut b, "c.example/slow");
        assert!(b.state().tabs.active().unwrap().loading, "{what}");
        let rows = [(forward.clone(), false), (stop.clone(), true)];
        assert_eq!(first(&mut b), rows, "{what}");
        choose(&mut b, &stop);
        assert!(!b.state().tabs.active().unwrap().loading, "{what}");
        choose(&mut b, &reload);
        assert!(!b.state().tabs.active().unwrap().crashed, "{what}");
    }
}

/// What stands in the tab strip, in the order of reading.
fn strip(b: &mut Browser<TestEngine>) -> Vec<Rect> {
    let strip = b.chrome().strip;
    let parts = b.ui().children(strip).to_vec();
    parts.into_iter().map(|part| rect(b, part)).collect()
}

/// However many tabs there are: what the strip shows lies in the window, the shown tab and "New
/// tab" always, and the list has them all.
#[test]
fn every_tab_can_be_reached_however_many_there_are() {
    let counts = [1, 2, 3, 8];
    let windows = LANGS.into_iter().flat_map(|l| WIDTHS.map(|w| (l, w)));
    for ((lang, width), count) in windows.flat_map(|w| counts.map(|c| (w, c))) {
        let what = format!("{lang:?} {width}, {count} tabs");
        let mut b = narrow(lang, width);
        for n in 1..=count {
            if n > 1 {
                press(&mut b, Act::NewTab);
            }
            let page = format!("https://seite{n}.example/title/Eine-lange-Seite-{n}");
            open(&mut b, &page);
        }
        let target = if width < 600.0 { TOUCH } else { POINTER };
        fits(&strip(&mut b), lang, width, target, &what);
        for active in 0..count {
            // (as with Ctrl+Tab: from tab to tab, also to one that has no room)
            b.select_tab(active).unwrap();
            fits(&strip(&mut b), lang, width, target, &what);
            let [tab, close] = [Act::Tab(active), Act::TabClose(active)].map(|act| {
                let node = b.chrome().node(act).expect("the shown tab");
                rect(&mut b, node)
            });
            let whole = close.w >= target && close.h >= target;
            assert!(tab.w >= 64.0 && whole, "{what}");
        }
        let all = b.chrome().tabs.len() == count;
        let list = b.chrome().node(Act::AllTabs);
        assert_eq!(list.is_none(), all, "{what}");
        assert!(!all || count < 8 || width > 700.0, "{what}");
        let picture = format!("{count}-{width}-{}", lang.code());
        nothing_cut(&mut b, &format!("f1-schmal-tabs-{picture}"));
        if all {
            continue;
        }
        press(&mut b, Act::AllTabs);
        let Overlay::Tabs(list) = b.overlay().clone() else {
            panic!("{what}: no list");
        };
        assert_eq!(list.rows.len(), count, "{what}");
        assert_eq!(b.ui().focused(), Some(list.rows[count - 1].0), "{what}");
        nothing_cut(&mut b, &format!("f1-schmal-liste-{picture}"));
        // the first is out of the strip: the list leads there
        assert!(b.chrome().node(Act::Tab(0)).is_none(), "{what}");
        click(&mut b, list.rows[0].0);
        assert_eq!(b.state().tabs.active_index(), 0, "{what}");
        assert!(matches!(b.overlay(), Overlay::None), "{what}");
        assert!(b.chrome().node(Act::Tab(0)).is_some(), "{what}");
    }
}

/// Tabs are closed from the list, too, one after the other; it goes when the strip has room for
/// all that are left.
#[test]
fn tabs_are_closed_from_the_list() {
    let mut b = narrow(Lang::De, 360.0);
    for n in 1..=4 {
        if n > 1 {
            press(&mut b, Act::NewTab);
        }
        open(&mut b, &format!("https://seite{n}.example/"));
    }
    press(&mut b, Act::AllTabs);
    let Overlay::Tabs(list) = b.overlay().clone() else {
        panic!("no list");
    };
    click(&mut b, list.close);
    assert!(matches!(b.overlay(), Overlay::None) && b.state().tabs.len() == 4);
    press(&mut b, Act::AllTabs);
    for left in [3, 2] {
        let Overlay::Tabs(list) = b.overlay().clone() else {
            panic!("no list with {left} left");
        };
        click(&mut b, list.rows[0].1);
        assert_eq!(b.state().tabs.len(), left);
    }
    assert!(matches!(b.overlay(), Overlay::None) && b.chrome().node(Act::AllTabs).is_none());
    let left = b.state().tabs.list().iter().map(|t| t.url.as_str());
    let left: Vec<&str> = left.collect();
    assert_eq!(left, ["https://seite3.example/", "https://seite4.example/"]);
    assert_eq!(b.state().tabs.active_index(), 1, "it is still shown");
}

/// The tabs that stand in the strip stay there while the shown one is among them: none runs away
/// from under the pointer.
#[test]
fn the_strip_moves_only_when_it_must() {
    let mut b = narrow(Lang::En, 480.0);
    for n in 1..=6 {
        if n > 1 {
            press(&mut b, Act::NewTab);
        }
        open(&mut b, &format!("https://seite{n}.example/"));
    }
    let shown = |b: &Browser<TestEngine>| {
        let there = (0..6).filter(|n| b.chrome().node(Act::Tab(*n)).is_some());
        there.collect::<Vec<usize>>()
    };
    let last = shown(&b);
    assert!(last.len() >= 2 && last.last() == Some(&5), "{last:?}");
    b.select_tab(last[0]).unwrap();
    assert_eq!(shown(&b), last, "it stood there already");
    b.select_tab(0).unwrap();
    assert_eq!(shown(&b)[0], 0);
    b.select_tab(1).unwrap();
    assert_eq!(shown(&b)[0], 0);
}
