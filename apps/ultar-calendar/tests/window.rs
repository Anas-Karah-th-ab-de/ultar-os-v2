//! The calendar window on a calendar service in memory: what the person does and what comes of
//! it, in the service and on the screen.
#![allow(clippy::unwrap_used)]

mod kit;

use kit::*;
use ultar_bus::messages::calendar::Entry;
use ultar_calendar::fields::Field;
use ultar_calendar::sheet::Pick;
use ultar_calendar::view::Target;
use ultar_calendar::{CalendarApp, Effect, Sheet};
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::Size;

/// A field of the form.
const fn field(field: Field) -> Target {
    Target::Form(field)
}

fn weekly(title: &str) -> Entry {
    Entry {
        rule: "FREQ=WEEKLY".into(),
        ..event(title, on(2027, 1, 5), 10 * 60, 60)
    }
}

/// Presses the event called `title`.
fn choose(app: &mut CalendarApp, title: &str) {
    let mut i = 0;
    while !matches!(app.sheet(), Some(Sheet::Event(..))) {
        assert!(
            app.node(&Target::Event(i)).is_some() || i < 40,
            "{title} is not there"
        );
        if app.node(&Target::Event(i)).is_some() {
            press(app, Target::Event(i));
            if matches!(app.sheet(), Some(Sheet::Event(o, _)) if o.title == title) {
                return;
            }
            press(app, Target::Cancel);
        }
        i += 1;
    }
}

fn undo(app: &mut CalendarApp) {
    let node = app.ui.root();
    let kind = ActionKind::ToastAction(1);
    app.actions(vec![Action { node, kind }]).unwrap();
    app.poll().unwrap();
}

#[test]
fn a_new_event_is_typed_and_kept() {
    let books = Books::default();
    let mut app = open(Lang::De, WIDE, &books);
    assert!(says(&mut app, "Dienstag, 5. Januar"));
    assert!(says(&mut app, "Keine Termine"));
    press(&mut app, Target::New);
    // without a title nothing is kept, and the form says so
    press(&mut app, field(Field::Keep));
    assert!(books.borrow().events.is_empty());
    assert!(says(&mut app, "Gib einen Titel ein."));
    type_in(&mut app, field(Field::Title), "Zahnarzt");
    type_in(&mut app, field(Field::Place), "Praxis Dr. Haddad");
    type_in(&mut app, field(Field::Time(true)), "16:30");
    let end = app.node(&field(Field::Time(false))).unwrap();
    assert_eq!(app.ui.text(end).unwrap(), "17:30", "the end moved along");
    press(&mut app, field(Field::Keep));
    assert!(app.sheet().is_none(), "kept");
    let kept = books.borrow().events[&1].clone();
    assert_eq!(
        (kept.title.as_str(), kept.place.as_str()),
        ("Zahnarzt", "Praxis Dr. Haddad")
    );
    assert_eq!(
        (kept.date, kept.start_minute, kept.duration_minutes),
        (NOW.today, 990, 60)
    );
    // its day is a card: the time in front, the title, below it the place
    assert!(says(&mut app, "Heute, Dienstag, 5. Januar"));
    assert!(says(&mut app, "16:30–17:30, Zahnarzt") && says(&mut app, "Praxis Dr. Haddad"));
    assert!(!says(&mut app, "5. Januar 2027 · "));
}

/// What was typed is kept while the form is built anew, and the caret stays in its field.
#[test]
fn typing_goes_on_in_the_same_field() {
    let mut app = open(Lang::En, WIDE, &Books::default());
    press(&mut app, Target::New);
    type_in(&mut app, field(Field::Title), "Swimming");
    let time = field(Field::Time(true));
    app.ui.focus(app.node(&time).unwrap()).unwrap();
    type_in(&mut app, time, "18:00");
    assert_eq!(app.ui.focused(), app.node(&time));
    let title = app.node(&field(Field::Title)).unwrap();
    assert_eq!(app.ui.text(title).unwrap(), "Swimming");
}

/// Gives the window `events`, as it gets them from the person.
fn happens(app: &mut CalendarApp, events: &[Event]) {
    for event in events {
        let actions = app.ui.handle(*event).actions;
        app.actions(actions).unwrap();
        app.poll().unwrap();
    }
}

/// Found in the VM before the device run of 25 December 2026: the list of a choice was gone as
/// soon as it opened, with the form at its top again. No event could repeat, and every reminder
/// came ten minutes before.
#[test]
fn a_reminder_is_chosen_with_the_mouse_in_a_low_window() {
    let books = Books::default();
    let mut app = open(Lang::De, Size::new(1152.0, 590.0), &books);
    press(&mut app, Target::New);
    type_in(&mut app, field(Field::Title), "Zahnarzt");
    let place = |app: &mut CalendarApp| {
        app.ui.layout();
        let choice = app.node(&field(Field::Reminder)).unwrap();
        app.ui.rect(choice).unwrap()
    };
    let choice = app.node(&field(Field::Reminder)).unwrap();
    app.ui.scroll_into_view(choice).unwrap();
    let before = place(&mut app);
    let (pos, button) = (before.center(), PointerButton::Primary);
    let click = [
        Event::PointerMove { pos },
        Event::PointerDown { pos, button },
        Event::PointerUp { pos, button },
    ];
    happens(&mut app, &click);
    assert!(says(&mut app, "Zum Beginn"), "the list is open");
    let modifiers = Modifiers::NONE;
    let keys = [Key::ArrowUp, Key::Enter].map(|key| Event::Key { key, modifiers });
    happens(&mut app, &keys);
    assert!(
        !says(&mut app, "10 Minuten vorher"),
        "chosen, and the list closed"
    );
    assert_eq!(place(&mut app).y, before.y, "the form stays where it was");
    press(&mut app, field(Field::Keep));
    assert_eq!(books.borrow().events[&1].reminder, Some(0));
}

#[test]
fn a_day_is_chosen_in_the_small_month() {
    let books = Books::default();
    let mut app = open(Lang::De, WIDE, &books);
    press(&mut app, Target::New);
    type_in(&mut app, field(Field::Title), "Reise");
    act(&mut app, field(Field::AllDay), ActionKind::Toggled(true));
    assert!(
        app.node(&field(Field::Time(true))).is_none(),
        "whole days have no times"
    );
    press(&mut app, field(Field::Day(Pick::To)));
    press(&mut app, field(Field::Month(true)));
    // February 2027 begins on a Monday: the grid's first day is the 1st
    act(&mut app, field(Field::Days), ActionKind::Selected(2));
    assert!(
        app.node(&field(Field::Days)).is_none(),
        "the small month closed"
    );
    press(&mut app, field(Field::Keep));
    let kept = books.borrow().events[&1].clone();
    assert_eq!((kept.date, kept.duration_minutes), (NOW.today, 30 * 1440));
    // it is on the days after it, too
    act(&mut app, Target::Days, ActionKind::Selected(20));
    assert_eq!(app.day(), on(2027, 1, 17));
    assert!(says(&mut app, "Reise") && !says(&mut app, "Keine Termine"));
}

#[test]
fn a_series_asks_which_one_is_meant() {
    let books = Books::default();
    let id = books.borrow_mut().add(weekly("Chor"));
    let mut app = open(Lang::De, WIDE, &books);
    // only this one is another time
    choose(&mut app, "Chor");
    press(&mut app, Target::Edit);
    assert!(matches!(app.sheet(), Some(Sheet::Which(true, ..))));
    press(&mut app, Target::One);
    assert!(
        app.node(&field(Field::Repeat)).is_none(),
        "one of a series repeats nothing"
    );
    type_in(&mut app, field(Field::Time(true)), "11:00");
    press(&mut app, field(Field::Keep));
    assert_eq!(books.borrow().events[&id].skipped, [NOW.today]);
    let own = books.borrow().events[&2].clone();
    assert!(own.rule.is_empty() && own.start_minute == 660);
    // the whole series gets another name
    app.show(on(2027, 1, 12)).unwrap();
    app.poll().unwrap();
    choose(&mut app, "Chor");
    press(&mut app, Target::Edit);
    press(&mut app, Target::Whole);
    type_in(&mut app, field(Field::Title), "Chorprobe");
    press(&mut app, field(Field::Keep));
    let series = books.borrow().events[&id].clone();
    assert_eq!(
        (series.title.as_str(), series.rule.as_str()),
        ("Chorprobe", "FREQ=WEEKLY")
    );
    assert_eq!(
        series.skipped,
        [NOW.today],
        "the one that moved stays out of it"
    );
}

#[test]
fn what_was_removed_comes_back() {
    let books = Books::default();
    books
        .borrow_mut()
        .add(event("Friseur", on(2027, 1, 5), 900, 30));
    let id = books.borrow_mut().add(weekly("Chor"));
    let mut app = open(Lang::De, WIDE, &books);
    choose(&mut app, "Friseur");
    press(&mut app, Target::Remove);
    assert_eq!(
        books.borrow().events.len(),
        1,
        "no question: it can be undone"
    );
    assert!(says(&mut app, "Der Termin ist gelöscht."));
    undo(&mut app);
    assert!(books.borrow().events.values().any(|e| e.title == "Friseur"));
    // one of a series
    choose(&mut app, "Chor");
    press(&mut app, Target::Remove);
    press(&mut app, Target::One);
    assert_eq!(books.borrow().events[&id].skipped, [NOW.today]);
    undo(&mut app);
    assert!(books.borrow().events[&id].skipped.is_empty());
    // the whole series
    choose(&mut app, "Chor");
    press(&mut app, Target::Remove);
    press(&mut app, Target::Whole);
    assert!(!books.borrow().events.contains_key(&id));
    undo(&mut app);
    let back = books
        .borrow()
        .events
        .values()
        .find(|e| e.title == "Chor")
        .cloned();
    assert_eq!(back.unwrap().rule, "FREQ=WEEKLY");
}

const INVITATION: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//x//y//EN\r\n\
METHOD:REQUEST\r\nBEGIN:VEVENT\r\nUID:abc@example.org\r\nDTSTAMP:20270101T000000Z\r\n\
DTSTART:20270106T130000Z\r\nDTEND:20270106T140000Z\r\nSUMMARY:Planung\r\n\
LOCATION:Raum 3\r\nORGANIZER;CN=Mona:mailto:mona@example.org\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

#[test]
fn an_invitation_is_shown_before_it_is_taken_and_called_off_again() {
    let books = Books::default();
    let mut app = open(Lang::De, WIDE, &books);
    app.file("planung.ics", Some(INVITATION.as_bytes()))
        .unwrap();
    assert!(says(&mut app, "Planung") && says(&mut app, "Von Mona"));
    assert!(says(&mut app, "Mittwoch, 6. Januar, 14:00–15:00"));
    assert!(
        books.borrow().events.is_empty(),
        "nothing before the answer"
    );
    press(&mut app, Target::Take);
    assert!(app.sheet().is_none() && says(&mut app, "1 Termin ist übernommen."));
    assert_eq!(books.borrow().events[&1].uid, "abc@example.org");
    let off = INVITATION.replace("REQUEST", "CANCEL");
    let off = off.replace("SUMMARY", "STATUS:CANCELLED\r\nSUMMARY");
    app.file("absage.ics", Some(off.as_bytes())).unwrap();
    assert!(says(&mut app, "1 Termin wurde abgesagt"));
    press(&mut app, Target::Take);
    assert!(books.borrow().events.is_empty());
    // something else, or a file that could not be read
    for data in [Some(&b"%PDF-1.7"[..]), None] {
        app.file("x.pdf", data).unwrap();
        assert!(says(&mut app, "Das ist keine Kalenderdatei"));
        assert!(app.node(&Target::Take).is_none());
        press(&mut app, Target::Cancel);
    }
}

/// What is written is what is read again.
#[test]
fn one_event_or_all_go_into_a_file() {
    let books = Books::default();
    books
        .borrow_mut()
        .add(event("Friseur", on(2027, 1, 5), 900, 30));
    books.borrow_mut().add(weekly("Chor"));
    let mut app = open(Lang::De, WIDE, &books);
    choose(&mut app, "Chor");
    press(&mut app, Target::Export);
    let effects = app.effects();
    let [Effect::Save(name, text)] = &effects[..] else {
        panic!("{effects:?}");
    };
    assert!(name.ends_with(".ics") && name.contains("Chor"), "{name}");
    assert!(text.contains("RRULE:FREQ=WEEKLY"));
    press(&mut app, Target::Cancel);
    act(
        &mut app,
        Target::More,
        ActionKind::MenuChosen(ultar_calendar::view::MENU_WRITE),
    );
    let effects = app.effects();
    let [Effect::Save(_, text)] = &effects[..] else {
        panic!("{effects:?}");
    };
    let read = ultar_ical::read::read(text.as_bytes(), berlin(), "x").unwrap();
    assert_eq!(read.events.len(), 2);
    act(
        &mut app,
        Target::More,
        ActionKind::MenuChosen(ultar_calendar::view::MENU_READ),
    );
    assert_eq!(app.effects(), [Effect::Choose]);
}

#[test]
fn an_address_opens_its_event() {
    let books = Books::default();
    let id = books
        .borrow_mut()
        .add(event("Konzert", on(2027, 3, 9), 1200, 120));
    let mut app = open(Lang::En, WIDE, &books);
    app.open(&format!("calendar://event/{id}"));
    app.poll().unwrap();
    app.poll().unwrap();
    assert_eq!(app.day(), on(2027, 3, 9));
    assert!(matches!(app.sheet(), Some(Sheet::Event(o, Some(_))) if o.title == "Konzert"));
    press(&mut app, Target::Cancel);
    app.open("calendar://event/77");
    app.poll().unwrap();
    assert!(app.sheet().is_none() && says(&mut app, "This event no longer exists."));
    for odd in ["calendar://event/x", "calendar://", "https://example.org"] {
        app.open(odd);
        app.poll().unwrap();
        assert!(app.sheet().is_none());
    }
}

/// Signing out closes the windows (OFFEN-PLAN 1.6): what is typed and not kept is asked for.
#[test]
fn closing_loses_nothing_that_was_typed() {
    let books = Books::default();
    let mut app = open(Lang::De, WIDE, &books);
    assert!(app.may_close().unwrap());
    press(&mut app, Target::New);
    assert!(app.may_close().unwrap(), "nothing was typed yet");
    type_in(&mut app, field(Field::Title), "Umzug");
    assert!(!app.may_close().unwrap());
    assert!(says(&mut app, "„Umzug“ ist noch nicht gesichert."));
    assert!(!app.may_close().unwrap(), "still asked");
    press(&mut app, Target::Back);
    let title = app.node(&field(Field::Title)).unwrap();
    assert_eq!(app.ui.text(title).unwrap(), "Umzug", "all is still there");
    assert!(!app.may_close().unwrap());
    press(&mut app, Target::KeepAndClose);
    assert_eq!(app.effects(), [Effect::Close]);
    assert_eq!(books.borrow().events.len(), 1);
    // given up
    press(&mut app, Target::New);
    type_in(&mut app, field(Field::Title), "x");
    assert!(!app.may_close().unwrap());
    press(&mut app, Target::Discard);
    assert_eq!(app.effects(), [Effect::Close]);
    assert_eq!(books.borrow().events.len(), 1);
}

/// "Cancel" and Escape ask before something typed is lost (board *CalendarForm*); nothing typed,
/// nothing asked – and the window stays, whatever the answer.
#[test]
fn cancelling_the_form_asks_when_something_was_typed() {
    let books = Books::default();
    let mut app = open(Lang::De, WIDE, &books);
    let text = |app: &CalendarApp| {
        let title = app.node(&field(Field::Title)).unwrap();
        app.ui.text(title).unwrap().to_owned()
    };
    let escape = |app: &mut CalendarApp| {
        let (key, modifiers) = (Key::Escape, Modifiers::NONE);
        happens(app, &[Event::Key { key, modifiers }]);
    };
    press(&mut app, Target::New);
    press(&mut app, Target::Cancel);
    assert!(app.sheet().is_none(), "nothing was typed");
    press(&mut app, Target::New);
    escape(&mut app);
    assert!(app.sheet().is_none());

    press(&mut app, Target::New);
    type_in(&mut app, field(Field::Title), "Umzug");
    press(&mut app, Target::Cancel);
    assert!(says(&mut app, "„Umzug“ ist noch nicht gesichert."));
    press(&mut app, Target::Back);
    assert_eq!(text(&app), "Umzug");
    // Escape asks as well, and answers the question with "back"
    escape(&mut app);
    assert!(matches!(app.sheet(), Some(Sheet::Leave(..))));
    escape(&mut app);
    assert_eq!(text(&app), "Umzug");
    press(&mut app, Target::Cancel);
    press(&mut app, Target::Discard);
    assert!(app.sheet().is_none() && app.effects().is_empty());
    assert!(books.borrow().events.is_empty());

    press(&mut app, Target::New);
    type_in(&mut app, field(Field::Title), "Umzug");
    press(&mut app, Target::Cancel);
    press(&mut app, Target::KeepAndClose);
    assert!(app.sheet().is_none() && app.effects().is_empty(), "kept");
    assert_eq!(books.borrow().events.len(), 1);
    // the window closes while the question for the form stands there: it is the window's now
    press(&mut app, Target::New);
    type_in(&mut app, field(Field::Title), "x");
    press(&mut app, Target::Cancel);
    assert!(!app.may_close().unwrap());
    press(&mut app, Target::Discard);
    assert_eq!(app.effects(), [Effect::Close]);
}

/// A day is typed as people write it; the end moves along, and what is no day is said at its
/// field, with the keyboard there.
#[test]
fn a_day_is_typed_and_what_is_none_is_said_at_its_field() {
    let books = Books::default();
    let mut app = open(Lang::De, WIDE, &books);
    press(&mut app, Target::New);
    type_in(&mut app, field(Field::Title), "Reise");
    let text = |app: &CalendarApp, pick| {
        let day = app.node(&field(Field::Day(pick))).unwrap();
        app.ui.text(day).unwrap().to_owned()
    };
    assert_eq!(text(&app, Pick::From), "05.01.2027");
    type_in(&mut app, field(Field::Day(Pick::From)), "9.3.");
    assert_eq!(text(&app, Pick::From), "9.3.", "as typed, under the hand");
    assert_eq!(text(&app, Pick::To), "09.03.2027");
    type_in(&mut app, field(Field::Day(Pick::To)), "31.2.2027");
    assert_eq!(text(&app, Pick::From), "09.03.2027", "the person went on");
    press(&mut app, field(Field::Keep));
    assert!(books.borrow().events.is_empty());
    let like = "Das ist kein Tag. Schreibe ihn wie 05.01.2027.";
    assert!(says(&mut app, like));
    assert_eq!(app.ui.focused(), app.node(&field(Field::Day(Pick::To))));
    // its month shows the last day that was one; a day of it takes the place of the text
    press(&mut app, field(Field::Day(Pick::To)));
    assert!(says(&mut app, "März 2027"));
    act(&mut app, field(Field::Days), ActionKind::Selected(9));
    assert_eq!(text(&app, Pick::To), "10.03.2027");
    // whatever the person does next, a day stands as it is always written
    type_in(&mut app, field(Field::Day(Pick::From)), "9/3/27");
    act(&mut app, field(Field::Reminder), ActionKind::Selected(0));
    assert_eq!(text(&app, Pick::From), "09.03.2027");
    press(&mut app, field(Field::Keep));
    let kept = books.borrow().events[&1].clone();
    assert_eq!((kept.date, kept.duration_minutes), (on(2027, 3, 9), 25 * 60));
}

/// A fault stands at its field also for whole days.
#[test]
fn an_end_before_the_start_is_said_at_the_end() {
    let mut app = open(Lang::De, WIDE, &Books::default());
    press(&mut app, Target::New);
    type_in(&mut app, field(Field::Title), "Reise");
    act(&mut app, field(Field::AllDay), ActionKind::Toggled(true));
    type_in(&mut app, field(Field::Day(Pick::To)), "04.01.2027");
    press(&mut app, field(Field::Keep));
    assert!(says(&mut app, "Das Ende liegt vor dem Beginn"));
    assert_eq!(app.ui.focused(), app.node(&field(Field::Day(Pick::To))));
}

/// The sheet of an event has its four buttons in one row on a wide window, "Close" as the main
/// one (board *CalendarEvent*).
#[test]
fn the_buttons_of_an_event_stand_in_one_row() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let books = Books::default();
        books.borrow_mut().add(weekly("Chor"));
        let mut app = open(lang, WIDE, &books);
        choose(&mut app, "Chor");
        app.ui.layout();
        let four = [Target::Export, Target::Remove, Target::Edit, Target::Cancel];
        let tops = four.map(|t| app.ui.rect(app.node(&t).unwrap()).unwrap().y);
        assert!(tops.iter().all(|y| *y == tops[0]), "{lang:?} {tops:?}");
        // Enter and Escape both close it, and nothing else
        for key in [Key::Enter, Key::Escape] {
            if app.sheet().is_none() {
                choose(&mut app, "Chor");
            }
            app.ui.focus(app.node(&Target::Cancel).unwrap()).unwrap();
            let modifiers = Modifiers::NONE;
            happens(&mut app, &[Event::Key { key, modifiers }]);
            assert!(app.sheet().is_none(), "{lang:?} {key:?}");
            assert!(app.effects().is_empty(), "{lang:?} {key:?}");
        }
    }
}

/// It could not be kept: the window stays, with everything in it.
#[test]
fn a_window_that_cannot_keep_it_does_not_close() {
    let books = Books::default();
    let mut app = open(Lang::De, WIDE, &books);
    press(&mut app, Target::New);
    type_in(&mut app, field(Field::Title), "Umzug");
    books.borrow_mut().down = true;
    assert!(!app.may_close().unwrap());
    press(&mut app, Target::KeepAndClose);
    assert!(app.effects().is_empty() && matches!(app.sheet(), Some(Sheet::Form(_))));
    assert!(says(&mut app, "Der Kalenderdienst antwortet gerade nicht."));
    // the next time it is only kept, not closed
    books.borrow_mut().down = false;
    press(&mut app, field(Field::Keep));
    assert!(app.effects().is_empty() && app.sheet().is_none());
}

#[test]
fn without_the_service_the_window_says_so_and_finds_it_again() {
    let books = Books::default();
    books.borrow_mut().down = true;
    let mut app = open(Lang::De, WIDE, &books);
    assert!(says(&mut app, "Der Kalenderdienst antwortet gerade nicht."));
    assert!(!says(&mut app, "Keine Termine"), "nobody knows");
    books.borrow_mut().down = false;
    books
        .borrow_mut()
        .add(event("Friseur", on(2027, 1, 5), 900, 30));
    let changed = ultar_calendar::port::Answer::Changed;
    books.borrow_mut().answers.push_back(changed);
    app.poll().unwrap();
    assert!(says(&mut app, "Friseur") && !says(&mut app, "antwortet gerade nicht"));
}

/// The list changes (the shell's sheet kept an event, the day ends) while a row is pressed: the
/// row stays the one that was pressed, and then both are shown.
#[test]
fn what_the_service_tells_waits_for_the_release() {
    let books = Books::default();
    let add = |title, at| books.borrow_mut().add(event(title, NOW.today, at, 30));
    add("Friseur", 900);
    let mut app = open(Lang::De, WIDE, &books);
    app.ui.layout();
    let row = app.node(&Target::Event(0)).unwrap();
    let (pos, button) = (app.ui.rect(row).unwrap().center(), PointerButton::Primary);
    app.ui.handle(Event::PointerDown { pos, button });
    add("Arzt", 480);
    let changed = ultar_calendar::port::Answer::Changed;
    books.borrow_mut().answers.push_back(changed);
    app.poll().unwrap();
    let tomorrow = ultar_calendar::Now {
        today: on(2027, 1, 6),
        ..NOW
    };
    app.tick(tomorrow).unwrap();
    assert!(app.day() == NOW.today && !says(&mut app, "Arzt"));
    happens(&mut app, &[Event::PointerUp { pos, button }]);
    assert!(matches!(app.sheet(), Some(Sheet::Event(o, _)) if o.title == "Friseur"));
    press(&mut app, Target::Cancel);
    assert!(says(&mut app, "Arzt"));
    app.tick(tomorrow).unwrap();
    assert_eq!(app.day(), on(2027, 1, 6));
}

#[test]
fn midnight_makes_another_day_today() {
    let mut app = open(Lang::De, WIDE, &Books::default());
    let tomorrow = ultar_calendar::Now {
        today: on(2027, 1, 6),
        minute: 0,
        ..NOW
    };
    app.tick(tomorrow).unwrap();
    assert_eq!(app.day(), on(2027, 1, 6));
    app.show(on(2027, 1, 20)).unwrap();
    app.tick(NOW).unwrap();
    assert_eq!(app.day(), on(2027, 1, 20), "another day stays where it is");
}
