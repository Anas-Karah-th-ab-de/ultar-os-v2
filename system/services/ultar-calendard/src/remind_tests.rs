use super::*;
use ultar_bus::messages::calendar::{CalendarOutcome, Entry, Put};
use ultar_ical::{day_of, DAY};

fn date(year: u16, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn here() -> Zone {
    Zone::named("Europe/Berlin").unwrap()
}

/// `minute` after midnight on 5 January 2026 (a Monday), in Berlin.
fn monday(minute: i64) -> i64 {
    here().unix(day_of(date(2026, 1, 5)).unwrap(), 0) + minute * 60
}

fn book(events: &[(u16, &str, u32)]) -> Book {
    let mut b = Book::default();
    for (start, title, before) in events {
        let event = Entry {
            title: (*title).into(),
            date: date(2026, 1, 5),
            start_minute: *start,
            duration_minutes: 30,
            zone: "Europe/Berlin".into(),
            reminder: Some(*before),
            ..Entry::default()
        };
        let put = Put {
            id: None,
            instead_of: None,
            event,
        };
        assert!(matches!(b.put(put, "u".into()), CalendarOutcome::Done(_)));
    }
    b
}

fn titles(due: &[Due]) -> Vec<&str> {
    due.iter().map(|d| d.title.as_str()).collect()
}

#[test]
fn each_reminder_comes_once_and_keeps_the_service_until_then() {
    let b = book(&[(600, "zehn", 10), (720, "zwölf", 60)]);
    let mut r = Reminders::since(monday(0));
    assert!(r.take(&b, monday(0), here()).is_empty() && r.waiting());
    assert!(r.take(&b, monday(589), here()).is_empty());
    assert_eq!(titles(&r.take(&b, monday(590), here())), ["zehn"]);
    assert!(r.take(&b, monday(590), here()).is_empty());
    assert!(r.take(&b, monday(591), here()).is_empty() && r.waiting());
    assert_eq!(titles(&r.take(&b, monday(660), here())), ["zwölf"]);
    // nothing more within the next hours: nobody needs the service
    assert!(!r.waiting());
}

#[test]
fn one_missed_while_the_device_was_off_is_made_good_if_it_still_matters() {
    let b = book(&[(600, "vorbei", 10), (660, "läuft", 10), (720, "kommt", 10)]);
    let mut r = Reminders::since(monday(0));
    assert_eq!(titles(&r.take(&b, monday(715), here())), ["kommt"]);
    let mut r = Reminders::since(monday(0));
    assert_eq!(titles(&r.take(&b, monday(680), here())), ["läuft"]);
    // the clock went back by weeks: later reminders come again
    let mut r = Reminders::since(monday(50_000));
    assert!(r.take(&b, monday(0), here()).is_empty());
    assert_eq!(titles(&r.take(&b, monday(590), here())), ["vorbei"]);
}

#[test]
fn many_at_once_are_the_last_ones_only() {
    let events: Vec<(u16, &str, u32)> = (0..20).map(|_| (600, "viele", 10)).collect();
    let mut r = Reminders::since(monday(0));
    assert_eq!(r.take(&book(&events), monday(595), here()).len(), AT_ONCE);
}

#[test]
fn after_a_year_off_only_what_still_matters_is_looked_at() {
    // every day three weeks long: what a file of somebody else can say
    let daily = |n: u16| Entry {
        title: format!("{n} {}", "x".repeat(200)),
        place: "y".repeat(256),
        date: date(2025, 1, 5),
        start_minute: n,
        duration_minutes: 21 * DAY,
        rule: "FREQ=DAILY".into(),
        reminder: Some(10),
        ..Entry::default()
    };
    let mut b = Book::default();
    for n in 0..1000 {
        let put = Put {
            id: None,
            instead_of: None,
            event: daily(n),
        };
        assert!(matches!(b.put(put, "u".into()), CalendarOutcome::Done(_)));
    }
    let before = crate::book::tests::peak();
    let mut r = Reminders::since(monday(-360 * i64::from(DAY)));
    let due = r.take(&b, monday(0), here());
    let more = crate::book::tests::peak() - before;
    assert!(more < 16, "{more} MiB more");
    // the last ones: ten minutes before what begins on Monday
    let starts: Vec<u16> = due.iter().map(|d| d.when.start_minute).collect();
    assert_eq!(starts, [3, 4, 5, 6, 7, 8, 9, 10]);
}

fn said(start: u16, now: i64, change: impl FnOnce(&mut Due)) -> (String, Vec<TextArg>) {
    let b = book(&[(start, "Arzt", 4 * DAY)]);
    let mut due = b
        .reminders(monday(-10_000), monday(10_000), here())
        .remove(0);
    change(&mut due);
    let post = post(&due, now, here());
    assert_eq!(
        (post.app_id.as_str(), post.actions[0].id.as_str()),
        (APP, OPEN_APP)
    );
    match post.body {
        Body::Localized(text) => (text.key, text.args),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_notification_says_when_it_is() {
    let time = || TextArg::Key("cal.clock.600".into());
    let key = |k: &str| format!("calendar.reminder.{k}");
    let timed = |now: i64| said(600, now, |_| ());
    assert_eq!(timed(monday(590)), (key("today"), vec![time()]));
    assert_eq!(timed(monday(600)), (key("now"), Vec::new()));
    assert_eq!(timed(monday(610)), (key("running"), vec![time()]));
    assert_eq!(timed(monday(-60)), (key("tomorrow"), vec![time()]));
    let (day, args) = timed(monday(-3 * 1440));
    assert_eq!(day, key("day"));
    let words = |k: &str| TextArg::Key(k.into());
    let five = TextArg::Verbatim("5".into());
    assert_eq!(
        args,
        [words("cal.day.mon"), five, words("cal.month.1"), time()]
    );
    let whole = |now: i64| said(0, now, |d| d.all_day = true).0;
    assert_eq!(whole(monday(540)), key("whole_today"));
    assert_eq!(whole(monday(-60)), key("whole_tomorrow"));
    assert_eq!(whole(monday(-3 * 1440)), key("whole_day"));
}

#[test]
fn every_text_exists_in_every_language_and_the_place_stands_beside_the_title() {
    for lang in ultar_i18n::Lang::ALL {
        let mut tr = ultar_i18n::Translator::new(lang);
        tr.add_part(&ultar_bus::messages::calendar::PART).unwrap();
        for key in [
            "title", "running", "now", "today", "tomorrow", "day", "open",
        ] {
            let key = format!("calendar.reminder.{key}");
            assert!(tr.catalog(lang).get(&key).is_some(), "{key} in {lang:?}");
        }
        for key in ["whole_today", "whole_tomorrow", "whole_day"] {
            let key = format!("calendar.reminder.{key}");
            assert!(tr.catalog(lang).get(&key).is_some(), "{key} in {lang:?}");
        }
    }
    let b = book(&[(600, "Arzt", 10)]);
    let mut due = b.reminders(monday(0), monday(700), here()).remove(0);
    due.place = "Praxis".into();
    let title = |d: &Due| post(d, monday(590), here()).title.args[0].clone();
    assert_eq!(title(&due), TextArg::Verbatim("Arzt · Praxis".into()));
    // too long for one line of a notification: the title alone
    due.place = "x".repeat(256);
    due.title = "y".repeat(256);
    assert_eq!(title(&due), TextArg::Verbatim("y".repeat(256)));
}
