//! History and bookmarks (OFFEN-PLAN 11.8) as the board BrowserMenu shows them: two submenus
//! of the browser menu, on their own with Ctrl+H and Ctrl+Shift+O, and the suggestions of the
//! address field. Through the real window over the test engine.

mod common;

use common::*;
use ultar_ui::event::PointerButton;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{A11yNode, Role};
use ultar_ui::widgets::Label;
use ultar_ui::Lang;
use ultar_web::app::{Browser, Paths};
use ultar_web::engine::test_engine::TestEngine;

const H: u16 = 35;
const O: u16 = 24;
const CTRL: u8 = 2;
const CTRL_SHIFT: u8 = 3;

/// The rows of the open menu, as the person reads them.
fn rows(b: &mut Browser<TestEngine>) -> Vec<(String, A11yNode)> {
    let tree = b.ui_mut().a11y_tree();
    let tr = b.ui().translator();
    // the rows, not the menu around them
    let row = |n: &A11yNode| n.part.is_some() && n.role == Role::MenuItem;
    let parts = tree.into_iter().filter(row);
    parts
        .filter_map(|n| Some((n.name.clone()?.resolve(tr).into_owned(), n)))
        .collect()
}

fn said(b: &Browser<TestEngine>, key: &str) -> String {
    Label::key(key).resolve(b.ui().translator()).into_owned()
}

fn choose(b: &mut Browser<TestEngine>, name: &str) {
    let rows = rows(b);
    let row = rows.iter().find(|(n, _)| n.contains(name));
    let (_, node) = row.unwrap_or_else(|| panic!("no row {name}"));
    let at = node.rect.center();
    click_at(b, at, PointerButton::Primary);
}

fn shown(b: &Browser<TestEngine>) -> String {
    b.state().tabs.active().unwrap().url.clone()
}

fn reopened(paths: &Paths) -> Browser<TestEngine> {
    let ui = ui(Lang::En, ThemeKind::Light);
    let files = Box::new(Files::default());
    Browser::new(TestEngine::new(), ui, Some(paths.clone()), files).unwrap()
}

#[test]
fn the_history_lists_the_last_pages_and_opens_one() {
    let (mut b, _) = browser_with_profile("places-history", Files::default());
    shortcut(&mut b, H, CTRL);
    let empty = said(&b, "web.menu.history_empty");
    assert!(rows(&mut b).iter().any(|(n, _)| *n == empty));
    b.ui_mut().close_menu();
    for n in 1..=20 {
        open(&mut b, &format!("https://site{n}.example/"));
    }
    shortcut(&mut b, H, CTRL);
    let names = rows(&mut b);
    assert!(names.len() <= 16, "a menu holds 16 rows: {}", names.len());
    assert!(
        names[0].0.contains("site20"),
        "newest first: {}",
        names[0].0
    );
    // a page that goes on loading behind the menu moves the history: the row opens what it says
    choose(&mut b, "site18");
    assert_eq!(shown(&b), "https://site18.example/");
    shortcut(&mut b, H, CTRL);
    let clear = said(&b, "web.settings.clear");
    choose(&mut b, &clear);
    assert!(b.state().history.is_empty());
}

#[test]
fn a_page_is_kept_found_and_given_up_and_outlives_the_history() {
    let (mut b, paths) = browser_with_profile("places-bookmarks", Files::default());
    // on the start page there is nothing to keep
    shortcut(&mut b, O, CTRL_SHIFT);
    assert!(rows(&mut b)[0].1.state.disabled);
    b.ui_mut().close_menu();
    open(&mut b, "https://keep.example/");
    shortcut(&mut b, O, CTRL_SHIFT);
    let add = said(&b, "web.menu.bookmark_add");
    choose(&mut b, &add);
    assert!(b.state().bookmarks.has("https://keep.example/"));
    shortcut(&mut b, H, CTRL);
    let clear = said(&b, "web.settings.clear");
    choose(&mut b, &clear);
    drop(b);
    // written at once: the next window has it, the cleared history not
    let mut b = reopened(&paths);
    assert!(b.state().history.is_empty());
    let kept = b.state().bookmarks.newest().next().unwrap().clone();
    assert_eq!(kept.url, "https://keep.example/");
    // the address field suggests it
    let address = b.chrome().address;
    b.ui_mut().focus(address).unwrap();
    type_text(&mut b, "keep");
    shortcut(&mut b, 108, 0);
    choose(&mut b, "keep.example");
    assert_eq!(shown(&b), "https://keep.example/");
    shortcut(&mut b, O, CTRL_SHIFT);
    let remove = said(&b, "web.menu.bookmark_remove");
    choose(&mut b, &remove);
    assert_eq!(reopened(&paths).state().bookmarks.newest().count(), 0);
}

#[test]
fn the_browser_menu_holds_both_lists_as_the_board_shows() {
    let (mut b, _) = browser_with_profile("places-menu", Files::default());
    let menu = b.chrome().menu;
    click(&mut b, menu);
    let names: Vec<String> = rows(&mut b).into_iter().map(|r| r.0).collect();
    let at = |key: &str| {
        let name = said(&b, key);
        names.iter().position(|n| *n == name).expect("a row")
    };
    let order = [
        "web.menu.history",
        "web.menu.bookmarks",
        "web.menu.downloads",
    ]
    .map(at);
    assert!(order.is_sorted(), "{names:?}");
}
