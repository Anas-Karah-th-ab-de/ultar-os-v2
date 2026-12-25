//! The calendar in Arabic, German and English, on a wide window and on a phone: every text fits,
//! nothing lies over something else and no key stands on the screen. `ULTAR_TAFELN=<dir>` keeps
//! the pictures (drafts of the boards *Calendar*, *CalendarEvent*, *CalendarForm*,
//! *CalendarSeries*, *CalendarFile*).
#![allow(clippy::unwrap_used)]

mod kit;

use kit::*;
use ultar_bus::messages::calendar::Entry;
use ultar_calendar::fields::Field;
use ultar_calendar::form::Fault;
use ultar_calendar::sheet::Pick;
use ultar_calendar::view::Target;
use ultar_calendar::{CalendarApp, Sheet};
use ultar_i18n::Lang;
use ultar_ui::event::ActionKind;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

/// Titles and places as people write them in `lang`.
fn words(lang: Lang) -> [&'static str; 8] {
    match lang {
        Lang::Ar => [
            "موعد طبيب الأسنان",
            "عيادة د. حداد، شارع الثورة ١٢",
            "تمرين الجوقة",
            "دار الثقافة",
            "عيد ميلاد سارة",
            "اجتماع التخطيط للربع القادم مع جميع الأقسام",
            "رحلة إلى حلب",
            "أحضر بطاقة التأمين",
        ],
        Lang::En => [
            "Dentist",
            "Dr. Haddad, 12 Market Street",
            "Choir practice",
            "Community centre",
            "Sara's birthday",
            "Planning for the next quarter with every department",
            "Trip to Aleppo",
            "Bring the insurance card",
        ],
        _ => [
            "Zahnarzt",
            "Praxis Dr. Haddad, Marktstraße 12",
            "Chorprobe",
            "Gemeindezentrum",
            "Geburtstag von Sara",
            "Planungsbesprechung für das nächste Vierteljahr mit allen Abteilungen",
            "Reise nach Aleppo",
            "Versicherungskarte mitbringen",
        ],
    }
}

fn filled(lang: Lang) -> Books {
    let w = words(lang);
    let books = Books::default();
    let mut book = books.borrow_mut();
    let placed = |place: &str, e: Entry| Entry {
        place: place.into(),
        ..e
    };
    book.add(Entry {
        note: w[7].into(),
        reminder: Some(60),
        ..placed(w[1], event(w[0], on(2027, 1, 5), 16 * 60 + 30, 45))
    });
    book.add(Entry {
        rule: "FREQ=WEEKLY;BYDAY=TU,FR".into(),
        until: Some(on(2027, 6, 30)),
        reminder: Some(30),
        ..placed(w[3], event(w[2], on(2026, 11, 3), 19 * 60, 90))
    });
    book.add(Entry {
        all_day: true,
        zone: String::new(),
        rule: "FREQ=YEARLY".into(),
        ..event(w[4], on(2020, 1, 6), 0, 1440)
    });
    book.add(event(w[5], on(2027, 1, 7), 9 * 60, 120));
    book.add(Entry {
        all_day: true,
        zone: String::new(),
        ..event(w[6], on(2027, 1, 21), 0, 4 * 1440)
    });
    drop(book);
    books
}

const LANGS: [Lang; 3] = [Lang::Ar, Lang::De, Lang::En];
const SIZES: [(Size, &str); 2] = [(WIDE, ""), (PHONE, "-handy")];

/// Shows `what` in every language and size; `go` brings the window there.
fn every(what: &str, go: impl Fn(&mut CalendarApp, Lang)) {
    let mut wrong = Vec::new();
    for lang in LANGS {
        for (size, kind) in SIZES {
            let mut app = open(lang, size, &filled(lang));
            go(&mut app, lang);
            let name = format!("ober-kalender-{what}{kind}-{}", lang.code());
            wrong.extend(look(&mut app, &name));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Opens the event with this title.
fn choose(app: &mut CalendarApp, title: &str) {
    for i in 0..60 {
        if app.node(&Target::Event(i)).is_none() {
            continue;
        }
        press(app, Target::Event(i));
        if matches!(app.sheet(), Some(Sheet::Event(o, _)) if o.title == title) {
            return;
        }
        press(app, Target::Cancel);
    }
    panic!("{title} is not there");
}

const fn field(field: Field) -> Target {
    Target::Form(field)
}

#[test]
fn the_month_and_what_comes() {
    every("monat", |_, _| {});
}

#[test]
fn a_day_without_events_and_a_light_window() {
    let mut wrong = Vec::new();
    for lang in LANGS {
        let books = Books::default();
        let mut app = open_on(lang, WIDE, ThemeKind::Light, &books);
        wrong.extend(look(
            &mut app,
            &format!("ober-kalender-leer-{}", lang.code()),
        ));
        books.borrow_mut().down = true;
        app.show(on(2027, 5, 1)).unwrap();
        app.poll().unwrap();
        wrong.extend(look(
            &mut app,
            &format!("ober-kalender-ohne-dienst-{}", lang.code()),
        ));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn one_event_and_one_of_a_series() {
    every("termin", |app, lang| choose(app, words(lang)[0]));
    every("serie", |app, lang| choose(app, words(lang)[2]));
}

#[test]
fn the_question_which_one_is_meant() {
    every("serie-frage", |app, lang| {
        choose(app, words(lang)[2]);
        press(app, Target::Remove);
    });
}

#[test]
fn the_form_with_a_series_a_small_month_and_a_fault() {
    every("formular", |app, _| press(app, Target::New));
    every("formular-serie", |app, lang| {
        choose(app, words(lang)[2]);
        press(app, Target::Edit);
        press(app, Target::Whole);
    });
    every("formular-tag", |app, lang| {
        press(app, Target::New);
        type_in(app, field(Field::Title), words(lang)[0]);
        press(app, field(Field::Day(Pick::From)));
    });
    every("formular-fehler", |app, lang| {
        press(app, Target::New);
        press(app, field(Field::Keep));
        type_in(app, field(Field::Title), words(lang)[0]);
        type_in(app, field(Field::Time(false)), "3:99");
        press(app, field(Field::Keep));
        let fault = match app.sheet() {
            Some(Sheet::Form(editing)) => editing.fault,
            _ => None,
        };
        assert_eq!(fault, Some(Fault::End));
    });
}

#[test]
fn every_choice_of_the_form_fits() {
    let mut wrong = Vec::new();
    for (lang, repeat) in LANGS.into_iter().flat_map(|l| (0..6).map(move |r| (l, r))) {
        let mut app = open(lang, PHONE, &filled(lang));
        press(&mut app, Target::New);
        act(&mut app, field(Field::Repeat), ActionKind::Selected(repeat));
        if repeat > 0 {
            act(&mut app, field(Field::Ends), ActionKind::Selected(1));
        }
        act(
            &mut app,
            field(Field::Reminder),
            ActionKind::Selected(repeat),
        );
        act(
            &mut app,
            field(Field::AllDay),
            ActionKind::Toggled(repeat.is_multiple_of(2)),
        );
        wrong.extend(look(&mut app, "ober-kalender-formular-wahl-handy"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn what_a_file_holds() {
    every("datei", |app, lang| {
        let w = words(lang);
        let mut events: Vec<Entry> = (1..=7)
            .map(|day| Entry {
                uid: format!("{day}@example.org"),
                ..event(w[day as usize % 7], on(2027, 2, day), 600, 60)
            })
            .collect();
        events[2].rule = "FREQ=WEEKLY".into();
        let text = ultar_ical::write::write(&events, berlin(), NOW.unix);
        let broken = "BEGIN:VEVENT\r\nUID:x\r\nSUMMARY:x\r\nEND:VEVENT\r\nEND:VCALENDAR";
        let text = text.replace("END:VCALENDAR", broken);
        app.file("kalender-familie.ics", Some(text.as_bytes()))
            .unwrap();
        assert!(matches!(app.sheet(), Some(Sheet::File(_))));
    });
    every("datei-falsch", |app, _| {
        app.file("urlaub.ics", None).unwrap()
    });
}

#[test]
fn the_question_before_the_window_closes() {
    every("schliessen", |app, lang| {
        press(app, Target::New);
        type_in(app, field(Field::Title), words(lang)[5]);
        assert!(!app.may_close().unwrap());
    });
}

/// The buttons of a dialog stay in the window on a phone, also with a small one turned aside.
#[test]
fn the_buttons_of_the_form_stay_on_the_screen() {
    for size in [PHONE, Size::new(360.0, 560.0), Size::new(780.0, 390.0)] {
        for lang in LANGS {
            let mut app = open(lang, size, &filled(lang));
            choose(&mut app, words(lang)[2]);
            press(&mut app, Target::Edit);
            press(&mut app, Target::Whole);
            app.ui.layout();
            for target in [Target::Cancel, field(Field::Keep)] {
                let r = app.ui.rect(app.node(&target).unwrap()).unwrap();
                let inside = r.x >= 0.0 && r.y >= 0.0;
                let inside = inside && r.right() <= size.w + 0.5 && r.bottom() <= size.h + 0.5;
                assert!(inside, "{lang:?} {size:?} {target:?} {r:?}");
            }
        }
    }
}
