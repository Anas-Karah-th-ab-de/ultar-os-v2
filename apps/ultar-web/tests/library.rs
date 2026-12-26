//! The library of the browser (board *BrowserLibrary*, OFFEN-PLAN 11.8): bookmarks and
//! history managed in one sheet – found, opened, renamed, removed, forgotten for the last hour or
//! today –, by pointer and by keyboard, and written at once. Through the real window over the
//! test engine.

mod common;

use common::*;
use ultar_ui::event::PointerButton;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::NodeId;
use ultar_ui::Lang;
use ultar_web::app::{Browser, Overlay, Paths};
use ultar_web::chrome::library::{LibrarySheet, Shelf, Span};
use ultar_web::engine::test_engine::TestEngine;
use ultar_web::model::history::now_s;

const H: u16 = 35;
const O: u16 = 24;
const CTRL: u8 = 2;
const CTRL_SHIFT: u8 = 3;
const DAY: u64 = 86_400;

/// A window in `lang` whose profile has three bookmarks and five visited pages: now, half an
/// hour ago, yesterday, 20 days ago, and one of a browser that kept no time.
fn library(name: &str, lang: Lang) -> (Browser<TestEngine>, Paths) {
    let base = std::env::temp_dir().join(format!("ultar-web-lib-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let paths = Paths {
        profile: base.join("profile"),
        downloads: base.join("Downloads"),
    };
    std::fs::create_dir_all(&paths.profile).unwrap();
    std::fs::create_dir_all(&paths.downloads).unwrap();
    let now = now_s();
    let visits = [
        ("https://old.example/", "Ohne Zeit", None),
        (
            "https://month.example/",
            "Vor drei Wochen",
            Some(now - 20 * DAY),
        ),
        (
            "https://yesterday.example/",
            "Gestern gelesen",
            Some(now - DAY),
        ),
        ("https://soon.example/", "مكتبة المدينة", Some(now - 1800)),
        ("https://now.example/lang/pfad", "", Some(now - 5)),
    ];
    let line = |(url, title, when): (&str, &str, Option<u64>)| match when {
        Some(when) => format!("{url}\t{title}\t2\t{when}\n"),
        None => format!("{url}\t{title}\t1\n"),
    };
    let text: String = visits.into_iter().map(line).collect();
    std::fs::write(paths.profile.join("history.tsv"), text).unwrap();
    let kept = "https://a.example/\tAlpha\nhttps://b.example/\tمكتبة\nhttps://c.example/\t\n";
    std::fs::write(paths.profile.join("bookmarks.tsv"), kept).unwrap();
    (window(&paths, lang), paths)
}

fn window(paths: &Paths, lang: Lang) -> Browser<TestEngine> {
    let ui = ui(lang, ThemeKind::Light);
    let files = Box::new(Files::default());
    Browser::new(TestEngine::new(), ui, Some(paths.clone()), files).unwrap()
}

fn sheet(b: &Browser<TestEngine>) -> LibrarySheet {
    match b.overlay() {
        Overlay::Library(p) => p.clone(),
        other => panic!("no library: {other:?}"),
    }
}

fn urls(b: &Browser<TestEngine>) -> Vec<String> {
    sheet(b).rows.iter().map(|r| r.url.clone()).collect()
}

/// Everything the window says, in its language.
fn texts(b: &mut Browser<TestEngine>) -> Vec<String> {
    let tree = b.ui_mut().a11y_tree();
    let tr = b.ui().translator();
    let labels = tree.iter().flat_map(|n| [n.name.clone(), n.value.clone()]);
    let marks = ['\u{2068}', '\u{2069}'];
    labels
        .flatten()
        .map(|l| l.resolve(tr).replace(marks, ""))
        .collect()
}

fn tr(b: &Browser<TestEngine>, key: &str) -> String {
    b.ui().translator().t(key).into_owned()
}

/// Chooses the row `key` of the open menu.
fn choose(b: &mut Browser<TestEngine>, key: &str) {
    let name = tr(b, key);
    let tree = b.ui_mut().a11y_tree();
    let resolved = |n: &ultar_ui::ui::A11yNode| {
        let label = n.name.clone()?;
        Some(label.resolve(b.ui().translator()).into_owned())
    };
    let row = tree
        .iter()
        .find(|n| n.part.is_some() && resolved(n).as_deref() == Some(&name));
    let at = row
        .unwrap_or_else(|| panic!("no menu row {name}"))
        .rect
        .center();
    click_at(b, at, PointerButton::Primary);
}

/// Opens the menu of the row of `url`.
fn row_menu(b: &mut Browser<TestEngine>, url: &str) {
    let rows = sheet(b).rows;
    let row = rows.iter().find(|r| r.url == url).expect("a row");
    b.ui_mut().scroll_into_view(row.menu).unwrap();
    click(b, row.menu);
}

fn focused(b: &Browser<TestEngine>) -> Option<NodeId> {
    b.ui().focused()
}

#[test]
fn the_history_opens_from_its_menu_and_stands_under_its_days() {
    for lang in [Lang::En, Lang::De, Lang::Ar] {
        let (mut b, _) = library("days", lang);
        shortcut(&mut b, H, CTRL);
        choose(&mut b, "web.menu.history_all");
        assert_eq!(sheet(&b).shelf, Shelf::History);
        let all = urls(&b);
        assert_eq!(all.len(), 5);
        assert_eq!(all[0], "https://now.example/lang/pfad", "newest first");
        let shown = texts(&mut b);
        for key in ["web.library.yesterday", "web.library.earlier"] {
            let heading = tr(&b, key);
            assert_eq!(shown.iter().filter(|t| **t == heading).count(), 1, "{key}");
        }
        assert!(
            !shown.iter().any(|t| t.starts_with("web.")),
            "{lang:?}: {shown:?}"
        );
        // a page without a title stands there by its address
        assert!(shown.iter().any(|t| t.contains("now.example")));
        whole(&mut b, &format!("ober-browser-verlauf-{}", lang.code()));
        // "Close" stands at the end also where the words need a second line
        let inset = b.ui_mut().dialog_inset().unwrap();
        let rect = |id: NodeId| b.ui().rect(id).expect("shown");
        let (all, close) = (rect(sheet(&b).dialog), rect(sheet(&b).close));
        let from_end = match lang {
            Lang::Ar => close.x - all.x,
            _ => all.right() - close.right(),
        };
        assert!(
            (from_end - inset).abs() < 1.5,
            "{lang:?}: {from_end}, {inset}"
        );
    }
}

/// Nothing in the sheet is cut or sticks to its edge; with `ULTAR_TAFELN=<dir>` it is written as
/// a picture.
fn whole(b: &mut Browser<TestEngine>, name: &str) {
    let inset = b.ui_mut().dialog_inset().expect("the sheet");
    assert!(inset >= 16.0, "{name}: {inset}");
    nothing_cut(b, name);
}

#[test]
fn a_page_is_found_as_it_is_typed_and_opened() {
    let (mut b, _) = library("search", Lang::En);
    b.open_library(Shelf::History).unwrap();
    assert_eq!(
        focused(&b),
        Some(sheet(&b).search),
        "typing searches at once"
    );
    type_text(&mut b, "yester");
    assert_eq!(urls(&b), ["https://yesterday.example/"]);
    assert_eq!(
        focused(&b),
        Some(sheet(&b).search),
        "the list alone was built again"
    );
    type_text(&mut b, "xx");
    assert!(urls(&b).is_empty());
    let none = tr(&b, "web.library.not_found");
    assert!(texts(&mut b).contains(&none));
    // Arabic letter forms are one; Enter opens the first page found
    b.open_library(Shelf::History).unwrap();
    type_enter(&mut b, "مكتبه");
    assert!(matches!(b.overlay(), Overlay::None));
    assert_eq!(
        b.state().tabs.active().unwrap().url,
        "https://soon.example/"
    );
    // a click does too, the middle button in a new tab
    b.open_library(Shelf::Bookmarks).unwrap();
    let row = sheet(&b).rows[0].open;
    click(&mut b, row);
    assert_eq!(b.state().tabs.active().unwrap().url, "https://c.example/");
    b.open_library(Shelf::Bookmarks).unwrap();
    let row = sheet(&b).rows[1].open;
    let at = center(&mut b, row);
    click_at(&mut b, at, PointerButton::Middle);
    assert_eq!(b.state().tabs.len(), 2);
    assert_eq!(b.state().tabs.active().unwrap().url, "https://b.example/");
}

#[test]
fn a_bookmark_is_renamed_removed_and_brought_back() {
    let (mut b, paths) = library("rename", Lang::De);
    shortcut(&mut b, O, CTRL_SHIFT);
    choose(&mut b, "web.menu.bookmarks_all");
    assert_eq!(urls(&b).len(), 3);
    whole(&mut b, "ober-browser-lesezeichen-de");
    row_menu(&mut b, "https://a.example/");
    choose(&mut b, "web.library.rename");
    let renaming = sheet(&b).renaming.expect("the name in a field");
    assert_eq!(b.ui().text(renaming.field).unwrap(), "Alpha");
    assert_eq!(focused(&b), Some(renaming.field));
    whole(&mut b, "ober-browser-umbenennen-de");
    b.ui_mut().set_text(renaming.field, "").unwrap();
    type_enter(&mut b, "Nachrichten");
    assert!(texts(&mut b).iter().any(|t| t == "Nachrichten"));
    let kept = window(&paths, Lang::De);
    let named = kept
        .state()
        .bookmarks
        .newest()
        .any(|m| m.title == "Nachrichten");
    assert!(named, "written at once");
    // "cancel" leaves the name
    row_menu(&mut b, "https://a.example/");
    choose(&mut b, "web.library.rename");
    let renaming = sheet(&b).renaming.unwrap();
    b.ui_mut().set_text(renaming.field, "anders").unwrap();
    click(&mut b, renaming.cancel);
    assert!(b
        .state()
        .bookmarks
        .newest()
        .any(|m| m.title == "Nachrichten"));
    // removed: the keyboard goes on at the next page, the message brings it back
    row_menu(&mut b, "https://b.example/");
    choose(&mut b, "web.menu.bookmark_remove");
    assert_eq!(urls(&b), ["https://c.example/", "https://a.example/"]);
    assert_eq!(focused(&b), Some(sheet(&b).rows[1].open));
    assert_eq!(
        window(&paths, Lang::De).state().bookmarks.newest().count(),
        2
    );
    let undo = tr(&b, "web.library.undo");
    let tree = b.ui_mut().a11y_tree();
    let button = tree.iter().find(|n| {
        let name = n
            .name
            .clone()
            .map(|l| l.resolve(b.ui().translator()).into_owned());
        name.as_deref() == Some(undo.as_str())
    });
    let at = button.expect("undo").rect.center();
    click_at(&mut b, at, PointerButton::Primary);
    let order = [
        "https://c.example/",
        "https://b.example/",
        "https://a.example/",
    ];
    assert_eq!(urls(&b), order, "at its place");
}

#[test]
fn a_part_of_the_history_is_forgotten_and_one_page_alone() {
    let (mut b, paths) = library("forget", Lang::En);
    b.open_library(Shelf::History).unwrap();
    // "Close" ends the row of "Forget" where the sheet has room for both (board BrowserLibrary)
    b.ui_mut().layout();
    let rect = |id: NodeId| b.ui().rect(id).expect("shown");
    let (first, last) = (rect(sheet(&b).forget.unwrap().1), rect(sheet(&b).close));
    assert!((first.y - last.y).abs() < 1.0 && last.x > first.right() + 8.0);
    row_menu(&mut b, "https://month.example/");
    choose(&mut b, "web.library.forget_page");
    assert_eq!(b.state().history.len(), 4);
    let forget = |b: &mut Browser<TestEngine>, span: Span| {
        let (choice, button) = sheet(b).forget.expect("the choice");
        let at = Span::ALL.iter().position(|s| *s == span).unwrap();
        b.ui_mut().set_selected(choice, at).unwrap();
        click(b, button);
    };
    forget(&mut b, Span::Hour);
    assert_eq!(
        urls(&b),
        ["https://yesterday.example/", "https://old.example/"]
    );
    assert_eq!(
        window(&paths, Lang::En).state().history.len(),
        2,
        "written at once"
    );
    forget(&mut b, Span::All);
    assert!(b.state().history.is_empty());
    assert_eq!(
        b.state().bookmarks.newest().count(),
        3,
        "the bookmarks stay"
    );
    // Escape closes
    let sheet_open = |b: &Browser<TestEngine>| matches!(b.overlay(), Overlay::Library(_));
    assert!(sheet_open(&b));
    let close = sheet(&b).close;
    click(&mut b, close);
    assert!(!sheet_open(&b));
}

#[test]
fn an_address_is_copied_and_the_tabs_change_the_list() {
    let (mut b, _) = library("copy", Lang::En);
    b.open_library(Shelf::Bookmarks).unwrap();
    row_menu(&mut b, "https://a.example/");
    choose(&mut b, "web.library.copy");
    assert_eq!(b.take_copy().as_deref(), Some("https://a.example/"));
    let tabs = sheet(&b).tabs;
    b.ui_mut().focus(tabs).unwrap();
    b.key(
        ultar_web::engine::KeyInput {
            code: 106,
            character: 0,
            modifiers: 0,
            pressed: true,
        },
        Some(ultar_ui::event::Event::Key {
            key: ultar_ui::event::Key::ArrowRight,
            modifiers: ultar_ui::event::Modifiers::NONE,
        }),
    )
    .unwrap();
    assert_eq!(sheet(&b).shelf, Shelf::History);
}
