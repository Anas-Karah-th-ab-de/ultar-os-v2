use super::*;
use ultar_bus::messages::calendar::MAX_TITLE;

fn date(year: u16, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn berlin() -> Zone {
    Zone::named("Europe/Berlin").unwrap()
}

fn uid() -> String {
    "u@ultar".into()
}

fn add(d: Date, start: u16, title: &str) -> Add {
    Add {
        date: d,
        start_minute: start,
        duration_minutes: 30,
        title: title.into(),
    }
}

fn weekly(d: Date, start: u16) -> Entry {
    Entry {
        rule: "FREQ=WEEKLY".into(),
        zone: "Europe/Berlin".into(),
        ..as_entry(add(d, start, "Kurs"))
    }
}

fn put(event: Entry) -> Put {
    Put {
        id: None,
        instead_of: None,
        event,
    }
}

fn titles(b: &Book, d: Date) -> Vec<String> {
    b.day(d, berlin())
        .events
        .into_iter()
        .map(|e| e.title)
        .collect()
}

#[test]
fn add_list_remove() {
    let mut b = Book::default();
    let d = date(2026, 11, 24);
    assert_eq!(b.add(add(d, 600, "b"), uid()), CalendarOutcome::Done(1));
    assert_eq!(b.add(add(d, 540, "a"), uid()), CalendarOutcome::Done(2));
    assert_eq!(titles(&b, d), ["a", "b"]);
    for bad in [
        add(d, 1440, "x"),
        add(d, 0, " "),
        add(d, 0, "a\nb"),
        add(date(2026, 2, 30), 0, "x"),
        add(d, 0, &"x".repeat(MAX_TITLE + 1)),
    ] {
        assert_eq!(b.add(bad, uid()), CalendarOutcome::Invalid);
    }
    let mut long = add(d, 0, "x");
    long.duration_minutes = DAY as u16 + 1;
    assert_eq!(b.add(long, uid()), CalendarOutcome::Invalid);
    assert_eq!(b.remove(1), CalendarOutcome::Done(1));
    assert_eq!(b.remove(1), CalendarOutcome::Unknown);
    assert!(b.is_valid());
}

#[test]
fn a_change_keeps_the_id_and_a_wrong_one_changes_nothing() {
    let mut b = Book::default();
    let (d, next) = (date(2026, 11, 24), date(2026, 11, 25));
    b.add(add(d, 600, "a"), uid());
    b.add(add(d, 660, "b"), uid());
    let before = b.clone();
    assert_eq!(
        b.edit(9, add(d, 0, "x"), berlin()),
        CalendarOutcome::Unknown
    );
    assert_eq!(
        b.edit(1, add(d, 1440, "x"), berlin()),
        CalendarOutcome::Invalid
    );
    assert_eq!(
        b.edit(1, add(d, 0, " "), berlin()),
        CalendarOutcome::Invalid
    );
    assert_eq!(b, before);
    // moved to the next day under the same id
    assert_eq!(
        b.edit(1, add(next, 540, "c"), berlin()),
        CalendarOutcome::Done(1)
    );
    assert_eq!(
        (titles(&b, d).len(), titles(&b, next)),
        (1, vec!["c".to_owned()])
    );
    // what the short form does not say stays: repetition, place, reminder
    let mut course = weekly(d, 600);
    (course.place, course.reminder) = ("Raum 4".into(), Some(10));
    let CalendarOutcome::Done(id) = b.put(put(course.clone()), uid()) else {
        panic!("kept");
    };
    b.edit(id, add(next, 660, "Kurs 2"), berlin());
    let now = b.get(id).unwrap();
    assert_eq!(
        (now.title.as_str(), now.date, now.start_minute),
        ("Kurs 2", next, 660)
    );
    assert_eq!(
        (now.rule, now.place, now.reminder),
        (course.rule, course.place, course.reminder)
    );
}

#[test]
fn the_sheet_lists_a_series_and_what_began_before() {
    let mut b = Book::default();
    let d = date(2026, 11, 24);
    b.put(put(weekly(d, 23 * 60)), uid());
    let mut night = as_entry(add(d, 23 * 60, "Nachtschicht"));
    night.duration_minutes = 8 * 60;
    b.put(put(night), uid());
    assert_eq!(titles(&b, date(2026, 12, 8)), ["Kurs"]);
    let after = b.day(date(2026, 11, 25), berlin());
    assert_eq!((after.events.len(), after.events[0].start_minute), (1, 0));
    // seen from Damascus the course is on the next day
    let far = b.range(date(2026, 12, 9), 1, Zone::named("Asia/Damascus").unwrap());
    assert_eq!(
        (far.events[0].start_minute, far.events[0].own),
        (60, date(2026, 12, 8))
    );
}

#[test]
fn one_occurrence_is_left_out_or_becomes_another_event() {
    let mut b = Book::default();
    let (d, second) = (date(2026, 11, 24), date(2026, 12, 1));
    b.put(put(weekly(d, 600)), uid());
    let moved = Put {
        id: None,
        instead_of: Some((1, second)),
        event: as_entry(add(date(2026, 12, 2), 700, "verschoben")),
    };
    // a wrong event takes nothing out of the series
    let mut wrong = moved.clone();
    wrong.event.title.clear();
    assert_eq!(b.put(wrong, uid()), CalendarOutcome::Invalid);
    assert_eq!(titles(&b, second), ["Kurs"]);
    assert_eq!(b.put(moved, uid()), CalendarOutcome::Done(2));
    assert!(titles(&b, second).is_empty());
    assert_eq!(titles(&b, date(2026, 12, 2)), ["verschoben"]);
    assert_eq!(b.skip(1, date(2026, 12, 8)), CalendarOutcome::Done(1));
    assert!(titles(&b, date(2026, 12, 8)).is_empty());
    assert_eq!(titles(&b, date(2026, 12, 15)), ["Kurs"]);
    // only a series has occurrences
    assert_eq!(b.skip(2, date(2026, 12, 2)), CalendarOutcome::Invalid);
    assert_eq!(b.skip(9, d), CalendarOutcome::Unknown);
}

#[test]
fn an_import_updates_what_is_known_and_moves_one_occurrence() {
    let mut b = Book::default();
    let d = date(2026, 11, 24);
    let mut course = weekly(d, 600);
    course.uid = "s@g".into();
    let first = b.import(
        vec![course.clone(), as_entry(add(d, 1, "ohne Kennung"))],
        uid,
    );
    assert_eq!((first.added, first.changed, first.refused), (2, 0, 0));
    assert_eq!(b.get(2).unwrap().uid, uid());
    // the person set a reminder; the sender moves the course and one of its days
    b.put(
        Put {
            id: Some(1),
            ..put(Entry {
                reminder: Some(10),
                ..course.clone()
            })
        },
        uid(),
    );
    course.start_minute = 660;
    let mut moved = as_entry(add(date(2026, 12, 2), 700, "Kurs, verschoben"));
    moved.uid = ultar_ical::part_of("s@g", date(2026, 12, 1));
    let mut bad = course.clone();
    bad.rule = "FREQ=HOURLY".into();
    let second = b.import(vec![course, moved, bad], uid);
    assert_eq!((second.added, second.changed, second.refused), (1, 1, 1));
    let now = b.get(1).unwrap();
    assert_eq!((now.start_minute, now.reminder), (660, Some(10)));
    assert_eq!(now.skipped, [date(2026, 12, 1)]);
    assert_eq!(titles(&b, date(2026, 12, 2)), ["Kurs, verschoben"]);
}

#[test]
fn everything_is_read_out_page_by_page() {
    let mut b = Book::default();
    for i in 0..MAX_BATCH as u16 + 5 {
        b.add(add(date(2026, 1, 1), i, "e"), uid());
    }
    let first = b.all(0);
    assert!(first.more && first.events.len() == MAX_BATCH);
    let rest = b.all(first.events.last().unwrap().0);
    assert!(!rest.more && rest.events.len() == 5);
}

#[test]
fn limits() {
    let mut b = Book::default();
    let d = date(2026, 1, 1);
    for i in 0..MAX_EVENTS {
        let done = b.add(add(d, (i % 1440) as u16, "e"), uid());
        assert!(matches!(done, CalendarOutcome::Done(_)));
    }
    assert_eq!(b.add(add(d, 0, "e"), uid()), CalendarOutcome::Unavailable);
    assert_eq!(
        b.import(vec![as_entry(add(d, 0, "e"))], || "neu".into())
            .refused,
        1
    );
    let day = b.day(d, berlin());
    assert!(day.more && day.events.len() == MAX_DAY_EVENTS);
    let range = b.range(d, 1, berlin());
    assert!(range.more && range.events.len() == MAX_RANGE_EVENTS);
    b.next_id = 5;
    assert!(!b.is_valid());
}

/// A series that counts far is walked from its first day for every question.
#[test]
fn only_so_many_series_count_far() {
    let far = |rule: &str| Entry {
        rule: rule.into(),
        ..as_entry(add(date(1970, 1, 1), 0, "e"))
    };
    let mut b = Book::default();
    for n in 0..MOST_FAR {
        let done = b.put(put(far("FREQ=DAILY;COUNT=10000")), format!("{n}@x"));
        assert!(matches!(done, CalendarOutcome::Done(_)));
    }
    let more = [far("FREQ=DAILY;COUNT=10000"), far("FREQ=DAILY;COUNT=1000")];
    let taken = b.import(more.to_vec(), || "neu".into());
    assert_eq!((taken.added, taken.refused), (1, 1));
    let one_more = b.put(put(more[0].clone()), uid());
    assert_eq!(one_more, CalendarOutcome::Invalid);
}

#[test]
fn the_book_of_the_version_before_is_taken_over() {
    let event = |id| old::Event {
        id,
        date: date(2026, 11, 24),
        start_minute: 600,
        duration_minutes: 45,
        title: "طبيب".into(),
    };
    let book = old::Book {
        next_id: 7,
        events: vec![event(3), event(7)],
    };
    let new = Book::from_old(book.clone(), uid).unwrap();
    assert_eq!((new.next_id, new.events.len()), (7, 2));
    let e = new.get(3).unwrap();
    assert_eq!(
        (e.title.as_str(), e.duration_minutes, e.zone.as_str()),
        ("طبيب", 45, "")
    );
    // at ten o'clock wherever the person is
    for here in ["Europe/Berlin", "Asia/Tokyo"] {
        let day = new.day(date(2026, 11, 24), Zone::named(here).unwrap());
        assert_eq!(day.events[0].start_minute, 600);
    }
    // ids larger than the last one given: the file is not in order
    assert!(Book::from_old(old::Book { next_id: 5, ..book }, uid).is_none());
}

/// The most memory this process ever held, in MiB.
pub(crate) fn peak() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let most = status.lines().find_map(|l| l.strip_prefix("VmHWM:"));
    let most = most.unwrap().trim().trim_end_matches("kB").trim();
    most.parse::<usize>().unwrap() / 1024
}

#[test]
fn thousands_of_daily_events_do_not_fill_the_memory() {
    // the file of somebody else: a quarter of a million occurrences in two months, for a
    // service that may hold 32 MiB (`calendard.toml`)
    let mut b = Book::default();
    for _ in 0..MAX_EVENTS {
        b.insert(Entry {
            rule: "FREQ=DAILY".into(),
            place: "y".repeat(256),
            ..as_entry(add(date(2025, 1, 1), 600, &"x".repeat(MAX_TITLE)))
        });
    }
    let before = peak();
    let range = b.range(date(2026, 1, 1), MAX_RANGE_DAYS, berlin());
    let more = peak() - before;
    assert!(more < 16, "{more} MiB more");
    assert!(range.more && range.events.len() == MAX_RANGE_EVENTS);
    // the first ones, by their time and their id
    let first = range.events.iter().zip(1..);
    let right = |(o, id): (&Occurrence, u64)| o.date == date(2026, 1, 1) && o.id == id;
    assert!(first.into_iter().all(right));
}
