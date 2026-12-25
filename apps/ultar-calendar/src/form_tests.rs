use super::*;
use ultar_i18n::calendar::Date as Day;

fn berlin() -> Zone {
    Zone::named("Europe/Berlin").unwrap()
}

fn on(year: u16, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

/// A Tuesday.
const TUESDAY: Date = Date {
    year: 2027,
    month: 1,
    day: 5,
};

fn form() -> Form {
    let mut form = Form::new(TUESDAY, None, berlin());
    form.title = "Zahnarzt".into();
    form
}

#[test]
fn typed_times_are_read_and_anything_else_is_refused() {
    let read = [
        ("9", 540),
        ("9:30", 570),
        ("09.05", 545),
        ("930", 570),
        ("2359", 1439),
        ("0:00", 0),
        (" 7 15 ", 435),
        ("١٤:٣٠", 870),
        ("۱۴٫۳۰", 870),
    ];
    for (text, minute) in read {
        assert_eq!(minute_of(text), Some(minute), "{text}");
    }
    for text in [
        "", ":", "24:00", "12:60", "abc", "9:3o", "123456", "-1:00", "9:", "::",
    ] {
        assert_eq!(minute_of(text), None, "{text}");
    }
    for minute in [0, 9, 60, 1439] {
        assert_eq!(minute_of(&time_text(minute)), Some(minute));
    }
}

/// Typed letter by letter the end stays an hour behind the start, whatever stands there on the
/// way (`1`, `14:3`).
#[test]
fn the_end_keeps_its_distance_while_the_start_is_typed() {
    let mut f = form();
    assert_eq!(
        (f.from.time.as_str(), f.to.time.as_str()),
        ("09:00", "10:00")
    );
    for text in ["", "1", "14", "14:", "14:3", "14:30"] {
        f.starts_at(text);
    }
    assert_eq!((f.to.time.as_str(), f.to.date), ("15:30", TUESDAY));
    // over midnight the end is on the next day, and back again
    f.starts_at("23:30");
    assert_eq!((f.to.time.as_str(), f.to.date), ("00:30", on(2027, 1, 6)));
    f.starts_at("8:00");
    assert_eq!((f.to.time.as_str(), f.to.date), ("09:00", TUESDAY));
    // an end that is no time is left alone, and the distance starts anew after it
    f.to.time = "x".into();
    f.starts_at("10:00");
    assert_eq!(f.to.time, "x");
}

#[test]
fn a_new_event_starts_at_the_next_hour_today_and_at_nine_on_another_day() {
    let at = |now| Form::new(TUESDAY, now, berlin()).from.time;
    assert_eq!(at(Some(14 * 60 + 5)), "15:00");
    assert_eq!(at(Some(23 * 60 + 59)), "23:00");
    assert_eq!(at(None), "09:00");
    let entry = form().entry().unwrap();
    assert_eq!((entry.start_minute, entry.duration_minutes), (540, 60));
    assert_eq!(
        (entry.zone.as_str(), entry.reminder),
        ("Europe/Berlin", Some(10))
    );
    assert!(entry.uid.is_empty() && entry.rule.is_empty());
}

#[test]
fn what_is_wrong_is_named() {
    let mut f = form();
    f.title = "  ".into();
    assert_eq!(f.entry(), Err(Fault::Title));
    let mut f = form();
    f.from.time = "25:00".into();
    assert_eq!(f.entry(), Err(Fault::Start));
    let mut f = form();
    f.to.time = "08:59".into();
    assert_eq!(f.entry(), Err(Fault::End));
    f.to.time = "09:00".into();
    assert_eq!(f.entry().unwrap().duration_minutes, 0, "a moment");
    let mut f = form();
    f.repeat = Repeat::Daily;
    f.until = Some(on(2027, 1, 4));
    assert_eq!(f.entry(), Err(Fault::Until));
    let mut f = form();
    f.whole(true);
    f.to.date = on(2027, 1, 4);
    assert_eq!(f.entry(), Err(Fault::End));
    let mut f = form();
    f.title = "x".repeat(4000);
    assert_eq!(f.entry(), Err(Fault::Other));
}

#[test]
fn whole_days_count_the_last_one_and_have_reminders_of_their_own() {
    let mut f = form();
    f.whole(true);
    assert_eq!(
        f.reminder,
        Some(DAY),
        "ten minutes before midnight is no use"
    );
    f.to.date = on(2027, 1, 7);
    let entry = f.entry().unwrap();
    assert_eq!((entry.start_minute, entry.duration_minutes), (0, 3 * DAY));
    assert!(entry.all_day && entry.zone.is_empty());
    // read again it is the same form
    let again = Form::of(Some(4), entry.clone(), berlin());
    assert_eq!((again.from.date, again.to.date), (TUESDAY, on(2027, 1, 7)));
    assert_eq!(again.entry().unwrap(), entry);
    f.whole(false);
    assert_eq!(f.reminder, Some(10));
    f.reminder = None;
    f.whole(true);
    assert_eq!(f.reminder, None, "none stays none");
}

/// The length is what passes, not what the clock shows: in the night the clocks go forward an
/// event from 1 to 4 takes two hours.
#[test]
fn the_length_is_right_when_the_clock_is_changed() {
    let mut f = Form::new(on(2027, 3, 28), None, berlin());
    f.title = "Nachtdienst".into();
    f.starts_at("01:00");
    f.to.time = "04:00".into();
    let entry = f.entry().unwrap();
    assert_eq!(entry.duration_minutes, 120);
    let again = Form::of(None, entry, berlin());
    assert_eq!(again.to.time, "04:00");
}

#[test]
fn every_choice_of_repetition_is_a_rule_and_comes_back() {
    let mut days = [false; 7];
    days[2] = true;
    days[5] = true;
    let weekly = |second| Repeat::Weekly { second, days };
    let rules = [
        (Repeat::Never, ""),
        (Repeat::Daily, "FREQ=DAILY"),
        (weekly(false), "FREQ=WEEKLY;BYDAY=TU,FR"),
        (weekly(true), "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,FR"),
        (Repeat::Monthly, "FREQ=MONTHLY"),
        (Repeat::Yearly, "FREQ=YEARLY"),
    ];
    for (repeat, rule) in rules {
        assert_eq!(repeat.rule(TUESDAY), rule);
        assert_eq!(Repeat::of(rule, TUESDAY), repeat);
        let mut f = form();
        f.repeat = repeat;
        assert_eq!(f.entry().unwrap().rule, rule);
    }
    // only on its first day: nothing has to name it
    assert_eq!(Repeat::at(2, TUESDAY, "").rule(TUESDAY), "FREQ=WEEKLY");
    assert_eq!(
        Repeat::of("FREQ=WEEKLY;WKST=MO", TUESDAY),
        Repeat::at(2, TUESDAY, "")
    );
    // what the form has no words for stays as it is
    for rule in [
        "FREQ=MONTHLY;BYDAY=2TU",
        "FREQ=DAILY;INTERVAL=3",
        "FREQ=WEEKLY;BYSETPOS=1",
    ] {
        let other = Repeat::of(rule, TUESDAY);
        assert_eq!((other.index(), other.rule(TUESDAY).as_str()), (6, rule));
    }
    for i in 0..7 {
        assert_eq!(Repeat::at(i, TUESDAY, "FREQ=X").index(), i);
    }
}

#[test]
fn another_first_day_moves_the_end_and_the_day_of_the_week() {
    let mut f = form();
    f.repeat = Repeat::at(2, TUESDAY, "");
    f.to.date = on(2027, 1, 6);
    f.starts_on(on(2027, 1, 8));
    assert_eq!(f.to.date, on(2027, 1, 9));
    assert_eq!(
        f.repeat.rule(f.from.date),
        "FREQ=WEEKLY",
        "Friday now, not Tuesday too"
    );
    assert_eq!(weekday(f.from.date), 5);
}

fn imported() -> Entry {
    Entry {
        title: "Standup".into(),
        note: "Zeile 1\nZeile 2".into(),
        date: on(2027, 1, 4),
        start_minute: 9 * 60,
        duration_minutes: 15,
        zone: "America/New_York".into(),
        rule: "FREQ=WEEKLY;BYDAY=MO,WE".into(),
        skipped: vec![on(2027, 1, 6)],
        uid: "abc@example.org".into(),
        ..Entry::default()
    }
}

#[test]
fn a_series_from_elsewhere_keeps_its_zone_its_id_and_its_note() {
    let f = Form::of(Some(9), imported(), berlin());
    assert_eq!(f.foreign_zone(berlin()), Some("America/New_York"));
    assert_eq!(
        (f.from.time.as_str(), f.note.as_str()),
        ("09:00", "Zeile 1 Zeile 2")
    );
    assert!(!f.has_other_rule());
    let mut changed = f.clone();
    changed.title = "Standup kurz".into();
    let put = changed.put().unwrap();
    assert_eq!((put.id, put.instead_of), (Some(9), None));
    let expected = Entry {
        title: "Standup kurz".into(),
        ..imported()
    };
    assert_eq!(put.event, expected, "nothing else changed");
    // no series any more: what was left out of it goes, too
    let mut once = f;
    once.repeat = Repeat::Never;
    once.until = Some(on(2028, 1, 1));
    let once = once.entry().unwrap();
    assert!(once.skipped.is_empty() && once.rule.is_empty() && once.until.is_none());
}

#[test]
fn a_single_event_from_elsewhere_is_shown_in_the_persons_time() {
    let single = Entry {
        rule: String::new(),
        skipped: Vec::new(),
        start_minute: 20 * 60,
        ..imported()
    };
    let f = Form::of(Some(9), single, berlin());
    // 20:00 in New York is 02:00 the next day in Berlin
    assert_eq!((f.from.date, f.from.time.as_str()), (TUESDAY, "02:00"));
    assert_eq!((f.to.date, f.to.time.as_str()), (TUESDAY, "02:15"));
    assert_eq!(f.foreign_zone(berlin()), None);
}

#[test]
fn one_occurrence_becomes_an_event_of_its_own() {
    let one = Occurrence {
        id: 9,
        own: on(2027, 1, 11),
        date: on(2027, 1, 11),
        start_minute: 15 * 60,
        duration_minutes: 15,
        all_day: false,
        series: true,
        title: "Standup".into(),
        place: String::new(),
    };
    let mut f = Form::instead(9, imported(), &one, berlin());
    assert_eq!((f.from.date, f.from.time.as_str()), (one.date, "15:00"));
    f.starts_at("16:00");
    let put = f.put().unwrap();
    assert_eq!((put.id, put.instead_of), (None, Some((9, one.own))));
    let e = put.event;
    assert!(e.rule.is_empty() && e.uid.is_empty() && e.skipped.is_empty());
    assert_eq!(
        (e.zone.as_str(), e.start_minute),
        ("Europe/Berlin", 16 * 60)
    );
}

#[test]
fn every_day_of_the_week_has_its_letters() {
    for (i, letters) in LETTERS.iter().enumerate() {
        let day = Day::new(2027, 1, 3 + i as u8).unwrap();
        let date = on(2027, 1, 3 + i as u8);
        assert_eq!(weekday(date), i);
        let of = Repeat::of(&format!("FREQ=WEEKLY;BYDAY={letters}"), date);
        assert_eq!(of.rule(date), "FREQ=WEEKLY", "{day:?}");
    }
}
