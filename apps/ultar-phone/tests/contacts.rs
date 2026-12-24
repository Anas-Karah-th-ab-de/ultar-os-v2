//! The person's contacts in the phone: real pointer and key input on the built tree, the
//! effect checked on what the contacts service was asked to store, on the call request
//! sent and on the tree (names of known numbers).

mod common;

use common::*;
use ultar_bus::messages::call::{Dial, Direction, Phase, Way};
use ultar_phone::model::{Dialog, Page};
use ultar_phone::{Click, ContactsError, Request};
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

/// The phone with a contacts service that keeps `people`.
fn phone(people: &[(&str, &str)]) -> (App, FakeContacts) {
    let store = FakeContacts::with(people);
    let mut a = app(ready());
    a.set_contacts(Box::new(store.clone()), None).unwrap();
    (a, store)
}

fn press(app: &mut App, click: Click) {
    let id = node_of(app, click);
    common::click(app, id);
}

fn stored(store: &FakeContacts) -> Vec<(u64, String, String)> {
    let s = store.0.borrow();
    s.list
        .iter()
        .map(|c| (c.id, c.name.clone(), c.number.clone()))
        .collect()
}

/// Chooses the page tab `index` (0 dial, 1 calls, 2 contacts) with the keyboard, as a person
/// would: the arrows follow the reading direction.
fn choose_page(app: &mut App, index: usize) {
    let tabs = app.built().page.expect("page tabs");
    app.ui().focus(tabs).unwrap();
    let rtl = app.ui().env().direction == ultar_ui::Direction::Rtl;
    let now: usize = match app.model().page {
        Page::Dial => 0,
        Page::Log => 1,
        Page::Contacts => 2,
    };
    for _ in 0..now.abs_diff(index) {
        let towards_end = index > now;
        let key = if towards_end != rtl {
            Key::ArrowRight
        } else {
            Key::ArrowLeft
        };
        app.handle(Event::Key {
            key,
            modifiers: Modifiers::NONE,
        })
        .unwrap();
    }
}

fn shown(app: &mut App, text: &str) -> bool {
    names(app).iter().any(|n| n.contains(text))
}

#[test]
fn the_contacts_open_beside_the_dial_pad_and_a_new_one_is_stored() {
    let (mut a, store) = phone(&[]);
    // the history shows first; the contacts take its place and give it back
    assert!(has(&a, Click::Filter) && !has(&a, Click::ContactAdd));
    press(&mut a, Click::Contacts);
    assert_eq!(a.model().page, Page::Contacts);
    assert!(has(&a, Click::ContactAdd) && !has(&a, Click::Filter));
    assert!(
        !has(&a, Click::Call),
        "the contacts take the surface (board PhoneContacts)"
    );
    let empty = a
        .ui_ref()
        .translator()
        .t("phone.contacts.empty")
        .into_owned();
    assert!(shown(&mut a, &empty));
    // the page tabs lead back to the dial pad and the history, and to the contacts again
    choose_page(&mut a, 1);
    assert_eq!(a.model().page, Page::Log);
    assert!(has(&a, Click::Call) && has(&a, Click::Filter));
    press(&mut a, Click::Contacts);
    // the form: typed, stored by the service, listed again from the service
    press(&mut a, Click::ContactAdd);
    assert!(matches!(&a.model().dialog, Some(Dialog::Contact(d)) if d.id.is_none()));
    type_into(&mut a, Click::ContactName, "منى الحلبي");
    type_into(&mut a, Click::ContactNumber, "٠944 111");
    let lists = store.0.borrow().lists;
    press(&mut a, Click::ContactSave);
    assert_eq!(
        stored(&store),
        vec![(1, "منى الحلبي".to_owned(), "0944 111".to_owned())]
    );
    assert!(a.model().dialog.is_none());
    assert_eq!(a.toast_key(), Some("phone.contacts.saved"));
    assert_eq!(
        store.0.borrow().lists,
        lists + 1,
        "read again after the change"
    );
    // the stored contact is chosen: its card shows with its buttons
    assert_eq!(a.model().book.open, Some(1));
    assert!(has(&a, Click::ContactEdit(1)) && has(&a, Click::ContactCall(1)));
    assert!(has(&a, Click::ContactOpen(1)));
    assert!(shown(&mut a, "منى الحلبي") && shown(&mut a, "0944 111"));
}

#[test]
fn what_cannot_be_stored_is_said_and_the_form_stays() {
    let (mut a, store) = phone(&[]);
    press(&mut a, Click::Contacts);
    press(&mut a, Click::ContactAdd);
    // no name
    type_into(&mut a, Click::ContactNumber, "112");
    press(&mut a, Click::ContactSave);
    assert_eq!(a.toast_key(), Some("phone.contacts.error.invalid"));
    assert!(matches!(&a.model().dialog, Some(Dialog::Contact(d)) if d.number == "112"));
    // a name, but no number a phone can dial (the field keeps what was typed)
    type_into(&mut a, Click::ContactName, "Mona");
    type_into(&mut a, Click::ContactNumber, "x");
    press(&mut a, Click::ContactSave);
    assert_eq!(a.toast_key(), Some("phone.contacts.error.invalid"));
    assert!(stored(&store).is_empty(), "the service was not even asked");
    // the service refuses (its store cannot be written): said, nothing lost from the form
    let field = node_of(&a, Click::ContactNumber);
    a.ui().focus(field).unwrap();
    a.handle(Event::Key {
        key: Key::Backspace,
        modifiers: Modifiers::NONE,
    })
    .unwrap();
    store.0.borrow_mut().fail = Some(ContactsError::Unavailable);
    press(&mut a, Click::ContactSave);
    assert_eq!(a.toast_key(), Some("phone.contacts.error.store"));
    assert!(matches!(&a.model().dialog, Some(Dialog::Contact(d)) if d.name == "Mona"));
    // Enter in a field stores as the button does
    store.0.borrow_mut().fail = None;
    let field = node_of(&a, Click::ContactName);
    a.ui().focus(field).unwrap();
    a.handle(Event::Key {
        key: Key::Enter,
        modifiers: Modifiers::NONE,
    })
    .unwrap();
    assert_eq!(
        stored(&store),
        vec![(1, "Mona".to_owned(), "112".to_owned())]
    );
    // cancel leaves everything as it was
    press(&mut a, Click::ContactAdd);
    type_into(&mut a, Click::ContactName, "never stored");
    press(&mut a, Click::CloseDialog);
    assert!(a.model().dialog.is_none());
    assert_eq!(stored(&store).len(), 1);
}

#[test]
fn a_contact_is_changed_and_removed_only_after_the_question() {
    let (mut a, store) = phone(&[("Badr", "0944 000 111"), ("Mona", "UOS-1234-5678")]);
    press(&mut a, Click::Contacts);
    // nothing chosen: no card, no buttons of one
    assert!(!has(&a, Click::ContactEdit(1)) && !has(&a, Click::ContactCall(1)));
    press(&mut a, Click::ContactOpen(1));
    press(&mut a, Click::ContactEdit(1));
    assert!(
        matches!(&a.model().dialog, Some(Dialog::Contact(d)) if d.id == Some(1) && d.name == "Badr")
    );
    type_into(&mut a, Click::ContactName, " Ali");
    press(&mut a, Click::ContactSave);
    assert_eq!(
        stored(&store)[0],
        (1, "Badr Ali".to_owned(), "0944 000 111".to_owned())
    );
    assert!(shown(&mut a, "Badr Ali"));
    // removing asks first; "cancel" keeps the contact
    press(&mut a, Click::ContactOpen(2));
    assert!(!has(&a, Click::ContactEdit(1)), "one card at a time");
    press(&mut a, Click::ContactEdit(2));
    press(&mut a, Click::ContactRemove);
    assert!(
        matches!(&a.model().dialog, Some(Dialog::RemoveContact { id: 2, name }) if name == "Mona")
    );
    press(&mut a, Click::CloseDialog);
    assert_eq!(stored(&store).len(), 2);
    press(&mut a, Click::ContactEdit(2));
    press(&mut a, Click::ContactRemove);
    press(&mut a, Click::ContactRemoveConfirm(2));
    assert_eq!(stored(&store).len(), 1);
    assert_eq!(a.toast_key(), Some("phone.contacts.removed"));
    assert!(!has(&a, Click::ContactOpen(2)) && has(&a, Click::ContactOpen(1)));
    assert!(
        !has(&a, Click::ContactEdit(2)),
        "the card of a removed contact goes"
    );
    press(&mut a, Click::ContactOpen(1));
    // a new contact has no "remove"
    press(&mut a, Click::ContactAdd);
    assert!(!has(&a, Click::ContactRemove));
    press(&mut a, Click::CloseDialog);
    // changed elsewhere meanwhile (the contact is gone): said, the list is read again
    press(&mut a, Click::ContactEdit(1));
    store.0.borrow_mut().list.clear();
    press(&mut a, Click::ContactSave);
    assert_eq!(a.toast_key(), Some("phone.contacts.error.gone"));
    assert!(a.model().dialog.is_none() && a.model().book.list.is_empty());
}

#[test]
fn a_contact_is_called_on_the_way_of_its_number() {
    let (mut a, _store) = phone(&[("Badr", "0944 000 111"), ("Mona", "UOS-1234-5678")]);
    press(&mut a, Click::Contacts);
    press(&mut a, Click::ContactOpen(2));
    press(&mut a, Click::ContactCall(2));
    assert_eq!(
        a.port().sent.last().cloned(),
        Some(Request::Dial(Dial {
            way: Way::Ultar,
            number: "UOS-1234-5678".into(),
            video: false
        }))
    );
    if has(&a, Click::Contacts) {
        press(&mut a, Click::Contacts);
    }
    press(&mut a, Click::ContactOpen(1));
    press(&mut a, Click::ContactCall(1));
    assert_eq!(
        a.port().sent.last().cloned(),
        Some(Request::Dial(Dial {
            way: Way::Cellular(1),
            number: "0944 000 111".into(),
            video: false
        }))
    );
    // a refused call is said, as from the history
    a.port().fail_next = Some(sent_error());
    if has(&a, Click::Contacts) {
        press(&mut a, Click::Contacts);
    }
    press(&mut a, Click::ContactOpen(1));
    press(&mut a, Click::ContactCall(1));
    assert_eq!(a.toast_key(), Some("phone.why.no_network"));
}

#[test]
fn known_numbers_show_their_names_in_the_history_and_on_a_call() {
    // board history: entries 3 (UOS-2290-1184) and 2 (+963 11 555 0142) have no name
    let (mut a, store) = phone(&[("خالد", "UOS-2290-1184")]);
    assert!(shown(&mut a, "خالد"), "the history names the known number");
    assert!(
        shown(&mut a, "+963 11 555 0142"),
        "an unknown one stays a number"
    );
    // "add to contacts" on a known number opens that contact, on an unknown one a new form
    let more = |a: &App, entry: u32| node_of(a, Click::EntryMore(entry));
    let choose_first = |a: &mut App| {
        for key in [Key::ArrowDown, Key::Enter] {
            a.handle(Event::Key {
                key,
                modifiers: Modifiers::NONE,
            })
            .unwrap();
        }
    };
    let n = more(&a, 3);
    click(&mut a, n);
    choose_first(&mut a);
    assert!(matches!(&a.model().dialog, Some(Dialog::Contact(d)) if d.id == Some(1)));
    press(&mut a, Click::CloseDialog);
    let n = more(&a, 2);
    click(&mut a, n);
    choose_first(&mut a);
    assert!(
        matches!(&a.model().dialog, Some(Dialog::Contact(d)) if d.id.is_none() && d.number == "+963 11 555 0142")
    );
    type_into(&mut a, Click::ContactName, "المكتب");
    press(&mut a, Click::ContactSave);
    assert_eq!(stored(&store).len(), 2);
    assert!(shown(&mut a, "المكتب"), "named in the history at once");
    // typing a part of the number suggests the contact
    for k in ['2', '2', '9', '0'] {
        let d = digit(&a, k);
        click(&mut a, d);
    }
    assert_eq!(a.model().suggestion(), Some(("خالد", "UOS-2290-1184")));
    press(&mut a, Click::Suggest);
    assert_eq!(a.model().number(), "UOS-2290-1184");
    // a call from the known number rings with the name (the call service sent none)
    let mut ringing = call(7, Phase::Ringing, false);
    ringing.number = "UOS-2290-1184".into();
    ringing.name = None;
    ringing.direction = Direction::Incoming;
    a.set_state(with_calls(vec![ringing]), 200_000).unwrap();
    assert!(shown(&mut a, "خالد") && shown(&mut a, "UOS-2290-1184"));
    // the service says the contacts changed (removed elsewhere): the name goes
    store.0.borrow_mut().list.clear();
    a.contacts_changed().unwrap();
    assert!(!shown(&mut a, "خالد"));
}

#[test]
fn the_search_narrows_the_list() {
    let (mut a, _store) = phone(&[
        ("Badr", "0944 000 111"),
        ("Mona", "UOS-1234-5678"),
        ("منى", "0933 555"),
    ]);
    press(&mut a, Click::Contacts);
    assert!((1..=3).all(|id| has(&a, Click::ContactOpen(id))));
    type_into(&mut a, Click::ContactSearch, "mo");
    assert_eq!(a.model().book.search, "mo");
    assert!(has(&a, Click::ContactOpen(2)));
    assert!(!has(&a, Click::ContactOpen(1)) && !has(&a, Click::ContactOpen(3)));
    // the field keeps the focus and what was typed while the list changes under it
    let field = node_of(&a, Click::ContactSearch);
    assert_eq!(a.ui_ref().focused(), Some(field));
    assert_eq!(a.ui().text(field).unwrap(), "mo");
    type_into(&mut a, Click::ContactSearch, "x");
    assert!(!(1..=3).any(|id| has(&a, Click::ContactOpen(id))));
    let none = a
        .ui_ref()
        .translator()
        .t("phone.contacts.none_found")
        .into_owned();
    assert!(shown(&mut a, &none));
}

#[test]
fn without_the_persons_contacts_nothing_is_shown_or_stored() {
    // no contacts service at all (the app as it starts)
    let mut a = app(ready());
    press(&mut a, Click::Contacts);
    assert_eq!(a.model().book.problem, Some(ContactsError::Unreachable));
    let add = node_of(&a, Click::ContactAdd);
    assert!(a.ui_ref().is_disabled(add));
    // nobody signed in, a damaged store: said in the person's language, no list from before
    let (mut a, store) = phone(&[("Badr", "0944 000 111")]);
    press(&mut a, Click::Contacts);
    assert!(has(&a, Click::ContactOpen(1)));
    for (problem, key) in [
        (ContactsError::NoUser, "phone.contacts.error.no_user"),
        (ContactsError::Unavailable, "phone.contacts.error.store"),
        (ContactsError::Unreachable, "phone.contacts.error.service"),
    ] {
        store.0.borrow_mut().fail = Some(problem);
        a.contacts_changed().unwrap();
        assert!(a.model().book.list.is_empty());
        assert!(!has(&a, Click::ContactOpen(1)) && !has(&a, Click::ContactSearch));
        let text = a.ui_ref().translator().t(key).into_owned();
        assert!(shown(&mut a, &text), "{key}");
        assert!(!shown(&mut a, "Badr"));
    }
    store.0.borrow_mut().fail = None;
    a.contacts_changed().unwrap();
    assert!(has(&a, Click::ContactOpen(1)));
}

#[test]
fn the_phone_sized_surface_has_a_page_for_the_contacts() {
    let store = FakeContacts::with(&[("Badr", "0944 000 111")]);
    let mut a = app_with(Lang::Ar, ThemeKind::Dark, PHONE, ready());
    a.set_contacts(Box::new(store), None).unwrap();
    assert!(
        !has(&a, Click::Contacts),
        "a tab, not a button beside the history"
    );
    let tabs = a.built().page.expect("page tabs");
    a.ui().focus(tabs).unwrap();
    // the tabs follow the keyboard in reading order (Arabic: towards the left)
    for _ in 0..2 {
        a.handle(Event::Key {
            key: Key::ArrowLeft,
            modifiers: Modifiers::NONE,
        })
        .unwrap();
    }
    assert_eq!(a.model().page, Page::Contacts);
    assert!(has(&a, Click::ContactOpen(1)) && has(&a, Click::ContactAdd));
    assert!(!has(&a, Click::Call) && !has(&a, Click::ContactEdit(1)));
    // a contact opens as a page of its own; Back returns to the list
    press(&mut a, Click::ContactOpen(1));
    assert!(has(&a, Click::ContactEdit(1)) && has(&a, Click::ContactClose));
    assert!(
        !has(&a, Click::ContactSearch),
        "the list is not beside the card"
    );
    press(&mut a, Click::ContactClose);
    assert!(has(&a, Click::ContactSearch) && a.model().book.open.is_none());
}

#[test]
fn every_contacts_text_exists_in_the_three_languages() {
    let keys = |source: &str| -> Vec<String> {
        source
            .lines()
            .filter_map(|l| l.split_once(" = "))
            .map(|(k, _)| k.trim().to_owned())
            .filter(|k| k.starts_with("phone.contacts.") || k == "phone.tab.contacts")
            .collect()
    };
    let (ar, en, de) = (
        keys(ultar_phone::text::AR),
        keys(ultar_phone::text::EN),
        keys(ultar_phone::text::DE),
    );
    assert!(ar.len() >= 27, "{}", ar.len());
    assert_eq!(ar, en);
    assert_eq!(ar, de);
    // every key the code names resolves to a text of its own in each language
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let tr = ultar_phone::text::translator(lang).unwrap();
        for key in &ar {
            let text = tr.t(key);
            assert!(!text.is_empty() && text != key.as_str(), "{lang:?} {key}");
        }
        for problem in [
            ContactsError::Unreachable,
            ContactsError::NoUser,
            ContactsError::Unavailable,
            ContactsError::Invalid,
            ContactsError::Full,
            ContactsError::Gone,
        ] {
            assert!(ar.iter().any(|k| k == problem.key()), "{problem:?}");
        }
    }
}

/// Found at the device (G1, 24.12.2026): title, fields and buttons of "New contact" stuck to the
/// edge of the card. Every dialog of the phone, on a wide window and on a phone.
#[test]
fn every_dialog_keeps_off_the_edge_of_its_card() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        for size in [WIDE, PHONE] {
            let mut a = app_with(lang, ThemeKind::Dark, size, ready());
            let store = FakeContacts::with(&[("Badr", "0933 111 222")]);
            a.set_contacts(Box::new(store), None).unwrap();
            let off = |a: &mut App, what: &str| {
                let inset = a.ui().dialog_inset().expect("a dialog");
                assert!(inset >= 16.0, "{lang:?} {size:?} {what}: {inset}");
            };
            if size == PHONE {
                choose_page(&mut a, 2);
            } else {
                press(&mut a, Click::Contacts);
            }
            press(&mut a, Click::ContactAdd);
            off(&mut a, "new contact");
            press(&mut a, Click::CloseDialog);
            press(&mut a, Click::ContactOpen(1));
            press(&mut a, Click::ContactEdit(1));
            off(&mut a, "change contact");
            press(&mut a, Click::ContactRemove);
            off(&mut a, "remove contact");
        }
    }
}
