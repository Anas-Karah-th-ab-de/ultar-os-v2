//! The form of the calendar window: what is typed into it, what it says at a field, and what
//! "Cancel" and Escape do with it.
#![allow(clippy::unwrap_used)]

mod kit;

use kit::*;
use ultar_calendar::fields::Field;
use ultar_calendar::sheet::Pick;
use ultar_calendar::view::Target;
use ultar_calendar::{CalendarApp, Effect, Sheet};
use ultar_i18n::Lang;
use ultar_ui::event::{ActionKind, Event, Key, Modifiers};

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
    assert_eq!(
        (kept.date, kept.duration_minutes),
        (on(2027, 3, 9), 25 * 60)
    );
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
