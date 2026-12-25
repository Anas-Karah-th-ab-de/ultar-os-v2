//! The contacts against their boards *PhoneContacts* (wide) and *CompactContacts* (compact),
//! OFFEN-PLAN 1.8 / B24: the app is built with the boards' contacts (Arabic, dark) and every
//! `phone.*` element of the boards' sections in docs/referenz/CLICKS.md must be there with its action
//! and its accessible name; then one test per new action of CLICKS.md (`phone.tab`,
//! `phone.contacts.*`, and `phone.call.video` on the card) with real pointer input, the effect
//! checked on the request sent, the service or the tree.

mod common;

use common::*;
use ultar_bus::messages::call::{Dial, Way};
use ultar_phone::model::{Dialog, Page};
use ultar_phone::{Click, Request};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

/// The contacts of the boards (design/boards/b16.py `CONTACTS`).
const BOARD: [(&str, &str); 5] = [
    ("بشير الأحمد", "UOS-2290-1184"),
    ("سامر", "UOS-7710-0042"),
    ("سلمى خوري", "+963 944 120 553"),
    ("ليلى حداد", "UOS-4821-7730"),
    ("مكتب KM Code Craft", "+963 11 555 0142"),
];

fn board_app(size: ultar_ui::Size) -> (App, FakeContacts) {
    let store = FakeContacts::with(&BOARD);
    let mut a = app_with(Lang::Ar, ThemeKind::Dark, size, ready());
    a.set_contacts(Box::new(store.clone()), None).unwrap();
    (a, store)
}

/// (action, name) of every `phone.*` row of the board's section in docs/referenz/CLICKS.md.
fn board_rows(board: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/referenz/CLICKS.md"),
    )
    .unwrap();
    let mut on = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with("## ") {
            on = line.starts_with(&format!("## {board} ("));
            continue;
        }
        let cells: Vec<&str> = line.split(" | ").collect();
        if on && cells.len() >= 3 && cells[2].starts_with("`phone.") {
            out.push((cells[2].trim_matches('`').to_owned(), cells[1].to_owned()));
        }
    }
    assert!(!out.is_empty(), "no section {board} in CLICKS.md");
    out
}

/// Accessible names without the direction marks Fluent puts around inserted values.
fn plain_names(a: &mut App) -> Vec<String> {
    names(a)
        .into_iter()
        .map(|n| n.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// Goes to the contacts as a person does: on a wide surface with the button beside the
/// history, on a phone with the page tabs (keyboard, Arabic: the next tab lies to the left).
fn opens_contacts(a: &mut App) {
    if a.model().page == Page::Contacts {
        return;
    }
    if has(a, Click::Contacts) {
        click(a, node_of(a, Click::Contacts));
        return;
    }
    let tabs = a.built().page.expect("page tabs");
    a.ui().focus(tabs).unwrap();
    while a.model().page != Page::Contacts {
        a.handle(ultar_ui::event::Event::Key {
            key: ultar_ui::event::Key::ArrowLeft,
            modifiers: ultar_ui::event::Modifiers::NONE,
        })
        .unwrap();
    }
}

fn check_board(board: &str, a: &mut App) {
    let shown = plain_names(a);
    for (action, name) in board_rows(board) {
        assert!(
            !nodes(a, &action).is_empty(),
            "{board}: no element with the action {action}"
        );
        assert!(
            shown.iter().any(|n| n.contains(&name)),
            "{board}: no element named {name:?} ({action})"
        );
    }
}

#[test]
fn the_wide_contacts_have_every_element_of_their_board() {
    let (mut a, _) = board_app(WIDE);
    opens_contacts(&mut a);
    // the board shows the card of ليلى حداد
    let node = node_of(&a, Click::ContactOpen(4));
    click(&mut a, node);
    check_board("PhoneContacts", &mut a);
    // counter-check: without a chosen contact the card's buttons are missing
    let (mut a, _) = board_app(WIDE);
    opens_contacts(&mut a);
    assert!(nodes(&a, "phone.contacts.call").is_empty());
    let rows = board_rows("PhoneContacts");
    let all = rows.iter().all(|(act, _)| !nodes(&a, act).is_empty());
    assert!(!all, "the check would notice a missing card");
}

#[test]
fn the_compact_contacts_have_every_element_of_their_board() {
    let (mut a, _) = board_app(PHONE);
    // the board shows the list (no contact chosen); the tabs lead there
    opens_contacts(&mut a);
    assert_eq!(a.model().page, Page::Contacts);
    check_board("CompactContacts", &mut a);
    // the list is grouped by the first letter as on the board: ب س ل م (each a list named so)
    let tree = a.ui().a11y_tree();
    for letter in ["ب", "س", "ل", "م"] {
        let named = tree
            .iter()
            .any(|n| n.name == Some(ultar_ui::widgets::Label::data(letter)));
        assert!(named, "letter {letter}");
    }
}

#[test]
fn phone_tab_shows_dial_calls_or_contacts() {
    let (mut a, _) = board_app(WIDE);
    opens_contacts(&mut a);
    assert_eq!(a.model().page, Page::Contacts);
    assert!(!has(&a, Click::Call));
    let tabs = node(&a, "phone.tab");
    a.ui().focus(tabs).unwrap();
    // Arabic: the next tab lies to the left, the one before to the right
    a.handle(ultar_ui::event::Event::Key {
        key: ultar_ui::event::Key::ArrowRight,
        modifiers: ultar_ui::event::Modifiers::NONE,
    })
    .unwrap();
    assert_eq!(a.model().page, Page::Log);
    assert!(has(&a, Click::Call) && has(&a, Click::Filter));
}

#[test]
fn phone_contacts_search_filters_by_name_or_number() {
    let (mut a, _) = board_app(WIDE);
    opens_contacts(&mut a);
    type_into(&mut a, Click::ContactSearch, "س");
    assert!(has(&a, Click::ContactOpen(2)) && has(&a, Click::ContactOpen(3)));
    assert!(!has(&a, Click::ContactOpen(1)) && !has(&a, Click::ContactOpen(4)));
    type_into(&mut a, Click::ContactSearch, "x");
    assert!(!(1..=5).any(|id| has(&a, Click::ContactOpen(id))));
}

#[test]
fn phone_contacts_add_opens_the_empty_form() {
    for size in [WIDE, PHONE] {
        let (mut a, _) = board_app(size);
        opens_contacts(&mut a);
        click_action(&mut a, "phone.contacts.add");
        assert!(
            matches!(&a.model().dialog, Some(Dialog::Contact(d)) if d.id.is_none() && d.name.is_empty() && d.number.is_empty())
        );
    }
}

#[test]
fn phone_contacts_open_shows_the_card_at_the_end_or_as_a_page() {
    let (mut a, _) = board_app(WIDE);
    opens_contacts(&mut a);
    let row = nodes(&a, "phone.contacts.open")[3];
    click(&mut a, row);
    assert_eq!(a.model().book.open, Some(4));
    assert!(
        has(&a, Click::ContactSearch),
        "wide: the list stays beside the card"
    );
    assert!(plain_names(&mut a)
        .iter()
        .any(|n| n.contains("UOS-4821-7730")));
    let (mut a, _) = board_app(PHONE);
    opens_contacts(&mut a);
    let row = nodes(&a, "phone.contacts.open")[3];
    click(&mut a, row);
    assert!(has(&a, Click::ContactEdit(4)) && !has(&a, Click::ContactSearch));
}

#[test]
fn phone_contacts_call_and_video_call_the_contact() {
    let (mut a, _) = board_app(WIDE);
    opens_contacts(&mut a);
    let node = node_of(&a, Click::ContactOpen(4));
    click(&mut a, node);
    click_action(&mut a, "phone.contacts.call");
    assert_eq!(
        a.port().sent.last().cloned(),
        Some(Request::Dial(Dial {
            way: Way::Ultar,
            number: "UOS-4821-7730".into(),
            video: false
        }))
    );
    opens_contacts(&mut a);
    let node = node_of(&a, Click::ContactOpen(4));
    click(&mut a, node);
    let video = node_of(&a, Click::ContactVideo(4));
    click(&mut a, video);
    assert_eq!(
        a.port().sent.last().cloned(),
        Some(Request::Dial(Dial {
            way: Way::Ultar,
            number: "UOS-4821-7730".into(),
            video: true
        }))
    );
    // a mobile number has no video call: the button is off and sends nothing
    opens_contacts(&mut a);
    let node = node_of(&a, Click::ContactOpen(3));
    click(&mut a, node);
    let video = node_of(&a, Click::ContactVideo(3));
    assert!(a.ui_ref().is_disabled(video));
    let sent = a.port().sent.len();
    click(&mut a, video);
    assert_eq!(a.port().sent.len(), sent);
}

#[test]
fn phone_contacts_edit_opens_the_form_with_name_and_number() {
    let (mut a, _) = board_app(WIDE);
    opens_contacts(&mut a);
    let node = node_of(&a, Click::ContactOpen(4));
    click(&mut a, node);
    click_action(&mut a, "phone.contacts.edit");
    assert!(
        matches!(&a.model().dialog, Some(Dialog::Contact(d)) if d.id == Some(4) && d.name == "ليلى حداد" && d.number == "UOS-4821-7730")
    );
}

#[test]
fn phone_contacts_remove_asks_first_and_keeps_the_calls() {
    let (mut a, store) = board_app(WIDE);
    opens_contacts(&mut a);
    let node = node_of(&a, Click::ContactOpen(4));
    click(&mut a, node);
    click_action(&mut a, "phone.contacts.remove");
    assert!(
        matches!(&a.model().dialog, Some(Dialog::RemoveContact { id: 4, name }) if name == "ليلى حداد")
    );
    assert_eq!(
        store.0.borrow().list.len(),
        5,
        "nothing removed before the answer"
    );
    let body = a
        .ui_ref()
        .translator()
        .t("phone.contacts.remove.body")
        .into_owned();
    assert!(names(&mut a).iter().any(|n| n.contains(&body)));
    let node = node_of(&a, Click::ContactRemoveConfirm(4));
    click(&mut a, node);
    assert_eq!(store.0.borrow().list.len(), 4);
    assert!(!has(&a, Click::ContactOpen(4)) && !has(&a, Click::ContactEdit(4)));
}
