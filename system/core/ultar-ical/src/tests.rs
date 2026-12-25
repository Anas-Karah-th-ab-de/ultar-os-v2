use super::*;

const BERLIN: &str = "Europe/Berlin";

fn date(year: u16, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn zone(name: &str) -> Zone {
    Zone::named(name).unwrap()
}

fn entry(d: Date, minute: u16, rule: &str) -> Entry {
    Entry {
        title: "Termin".into(),
        date: d,
        start_minute: minute,
        duration_minutes: 60,
        zone: BERLIN.into(),
        rule: rule.into(),
        ..Entry::default()
    }
}

/// `day.month minute` of every occurrence from `from` on.
fn seen(e: &Entry, from: Date, days: u32, here: &str) -> Vec<(u8, u8, u16)> {
    let all = occurrences(e, from, days, zone(here));
    all.iter()
        .map(|w| (w.date.day, w.date.month, w.start_minute))
        .collect()
}

#[test]
fn days_are_real_days() {
    assert!(day_of(date(2024, 2, 29)).is_some() && day_of(date(2026, 2, 29)).is_none());
    assert!(day_of(date(1969, 12, 31)).is_none() && day_of(date(2201, 1, 1)).is_none());
    assert_eq!(later(date(2026, 12, 31), 1), Some(date(2027, 1, 1)));
    assert_eq!(later(date(2200, 12, 31), 1), None);
}

#[test]
fn wall_time_and_instants_agree_over_summer_time() {
    let berlin = zone(BERLIN);
    let day = |d| day_of(d).unwrap();
    // 12:00 in winter is 11:00 UTC, in summer 10:00 UTC
    assert_eq!(
        berlin.unix(day(date(2026, 1, 15)), 720).rem_euclid(86_400),
        11 * 3600
    );
    assert_eq!(
        berlin.unix(day(date(2026, 7, 15)), 720).rem_euclid(86_400),
        10 * 3600
    );
    // 2:30 on 29 March 2026 does not exist: it is 3:30 summer time
    let gap = berlin.unix(day(date(2026, 3, 29)), 150);
    assert_eq!(berlin.wall(gap), (day(date(2026, 3, 29)), 210));
    // 2:30 on 25 October 2026 comes twice: the first one, still summer time
    let twice = berlin.unix(day(date(2026, 10, 25)), 150);
    assert_eq!(berlin.offset(twice), 7200);
    assert_eq!(berlin.wall(twice), (day(date(2026, 10, 25)), 150));
    // Samoa left out 30 December 2011
    let apia = zone("Pacific/Apia");
    assert_eq!(
        apia.wall(apia.unix(day(date(2011, 12, 30)), 600)),
        (day(date(2011, 12, 31)), 600)
    );
    assert!(Zone::named("Atlantis/Mitte").is_none() && Zone::named("").is_none());
}

#[test]
fn a_rule_repeats_days_and_nothing_else() {
    let first = date(2026, 1, 5);
    for good in [
        "FREQ=DAILY",
        "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE,FR",
        "FREQ=MONTHLY;BYDAY=2TU",
        "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
        "FREQ=YEARLY;COUNT=10",
        "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=29",
    ] {
        assert!(
            Rule::parse(good, first).is_some_and(|r| r.comes()),
            "{good}"
        );
    }
    for bad in [
        "",
        "DAILY",
        "FREQ=HOURLY",
        "FREQ=SECONDLY",
        "FREQ=DAILY;BYHOUR=3",
        "FREQ=DAILY;UNTIL=20270101T000000Z",
        "FREQ=DAILY;INTERVAL=0",
        "FREQ=DAILY;COUNT=99999",
        "FREQ=DAILY\nBEGIN:X",
        "FREQ=WEEKLY;BYDAY=XX",
    ] {
        assert!(Rule::parse(bad, first).is_none(), "{bad}");
    }
    let long = format!("FREQ=YEARLY;BYMONTHDAY={}", "1,".repeat(200));
    assert!(Rule::parse(&long, first).is_none());
}

#[test]
fn a_rule_that_never_comes_is_seen_and_costs_little() {
    let begun = std::time::Instant::now();
    // a Monday, every seventh day, but only on Tuesdays; the 30th of February
    for never in [
        "FREQ=DAILY;INTERVAL=7;BYDAY=TU",
        "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30",
        "FREQ=DAILY;BYMONTH=2;BYMONTHDAY=30",
        "FREQ=MONTHLY;BYMONTHDAY=31;BYMONTH=4",
    ] {
        assert!(!check(&entry(date(2026, 1, 5), 0, never)), "{never}");
    }
    assert!(begun.elapsed().as_secs() < 20, "{:?}", begun.elapsed());
}

#[test]
fn an_old_series_has_the_same_days_from_wherever_it_is_looked_at() {
    let day = |d: Date| day_of(d).unwrap();
    for (first, rule) in [
        (date(1999, 1, 31), "FREQ=MONTHLY"),
        (date(1999, 8, 31), "FREQ=MONTHLY;INTERVAL=5"),
        (date(1988, 2, 29), "FREQ=MONTHLY;INTERVAL=12"),
        (date(1988, 2, 29), "FREQ=YEARLY;INTERVAL=3"),
        (date(1988, 2, 29), "FREQ=YEARLY;BYDAY=1MO,-1SU"),
        (date(2001, 12, 30), "FREQ=YEARLY;BYWEEKNO=1,53"),
        (date(2001, 6, 5), "FREQ=MONTHLY;BYDAY=MO,TU,WE;BYSETPOS=-1"),
        (date(2001, 6, 5), "FREQ=MONTHLY;INTERVAL=7;BYMONTHDAY=-1,1"),
        (date(2001, 6, 5), "FREQ=YEARLY;INTERVAL=4;BYYEARDAY=-1,60"),
    ] {
        let known = Rule::parse(rule, first).unwrap();
        let (begin, end) = (day(first), day(date(2031, 1, 1)));
        let all = known.days(begin, end);
        // (every third year has a 29th of February only every twelfth)
        assert!(all.len() > 3, "{rule}");
        for from in [date(2001, 6, 6), date(2015, 3, 1), date(2024, 2, 29)] {
            let from = day(from);
            let later: Vec<_> = all.iter().filter(|d| **d >= from).copied().collect();
            assert_eq!(known.days(from, end), later, "{rule} from {from}");
        }
    }
}

#[test]
fn a_weekly_event_stays_at_its_hour_in_its_own_zone() {
    // Mondays 10:00 in New York, seen from Berlin: 16:00, and 15:00 while only New York has
    // summer time (8–28 March 2026)
    let mut e = entry(date(2026, 3, 2), 600, "FREQ=WEEKLY");
    e.zone = "America/New_York".into();
    assert_eq!(
        seen(&e, date(2026, 3, 1), 35, BERLIN),
        [
            (2, 3, 960),
            (9, 3, 900),
            (16, 3, 900),
            (23, 3, 900),
            (30, 3, 960)
        ]
    );
    // without a zone of its own it is ten o'clock wherever the person is
    e.zone.clear();
    assert!(seen(&e, date(2026, 3, 1), 35, BERLIN)
        .iter()
        .all(|w| w.2 == 600));
    // Tokyo is a day ahead: the evening in New York is the next morning there
    e.zone = "America/New_York".into();
    e.start_minute = 20 * 60;
    let tokyo = occurrences(&e, date(2026, 3, 1), 7, zone("Asia/Tokyo"));
    assert_eq!(
        (tokyo[0].own, tokyo[0].date),
        (date(2026, 3, 2), date(2026, 3, 3))
    );
}

#[test]
fn an_old_series_is_as_quick_as_a_new_one_and_gives_the_same_days() {
    let old = entry(date(1970, 1, 1), 480, "FREQ=DAILY;INTERVAL=3");
    let begun = std::time::Instant::now();
    for _ in 0..200 {
        assert_eq!(seen(&old, date(2026, 5, 1), 30, BERLIN).len(), 10);
    }
    assert!(begun.elapsed().as_secs() < 10, "{:?}", begun.elapsed());
    // the short way gives what the long one gives
    for (rule, first) in [
        ("FREQ=DAILY;INTERVAL=3", date(2026, 1, 1)),
        ("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH,SU", date(2026, 1, 6)),
        (
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;WKST=SU",
            date(2026, 1, 6),
        ),
        ("FREQ=DAILY;BYMONTH=5", date(2025, 5, 3)),
    ] {
        let e = entry(first, 0, rule);
        let whole = seen(&e, first, 360, BERLIN);
        let mut parts = Vec::new();
        for step in 0..36 {
            parts.extend(seen(&e, later(first, step * 10).unwrap(), 10, BERLIN));
        }
        // an occurrence at midnight that lasts an hour belongs to one day only
        assert_eq!(parts, whole, "{rule}");
        assert!(whole.len() > 25, "{rule}: {}", whole.len());
    }
}

/// Monthly and yearly series as well: also begun on a day that not every month or year has, with
/// weeks, with positions, with an interval.
#[test]
fn an_old_monthly_or_yearly_series_begins_shortly_before_and_gives_the_same_days() {
    for (rule, first) in [
        ("FREQ=MONTHLY", date(2004, 1, 31)),
        ("FREQ=MONTHLY;INTERVAL=5", date(2004, 8, 30)),
        ("FREQ=MONTHLY;BYMONTHDAY=-1", date(2004, 1, 31)),
        ("FREQ=MONTHLY;BYDAY=2TU,-1FR", date(2004, 3, 31)),
        (
            "FREQ=MONTHLY;INTERVAL=3;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
            date(2004, 5, 31),
        ),
        ("FREQ=YEARLY", date(2004, 2, 29)),
        ("FREQ=YEARLY;INTERVAL=3", date(2004, 2, 29)),
        (
            "FREQ=YEARLY;INTERVAL=2;BYMONTH=3,11;BYDAY=1SU",
            date(2004, 12, 31),
        ),
        ("FREQ=YEARLY;BYWEEKNO=1,53", date(2004, 12, 30)),
        ("FREQ=YEARLY;BYYEARDAY=1,-1", date(2004, 6, 30)),
        ("FREQ=YEARLY;BYDAY=20MO,-1SU", date(2005, 6, 30)),
        ("FREQ=YEARLY;BYMONTHDAY=13;BYDAY=FR", date(2004, 2, 13)),
    ] {
        let r = Rule::parse(rule, first).unwrap();
        let day = |n: u32| day_of(later(first, n).unwrap()).unwrap();
        let whole = r.days(day(0), day(300 * 40 - 1));
        let part = |n: u32| r.days(day(n * 40), day(n * 40 + 39));
        let parts: Vec<_> = (0..300).flat_map(part).collect();
        assert_eq!(parts, whole, "{rule}");
        assert!(whole.len() >= 3, "{rule}: {}", whole.len());
        // (in a series of every third year only every twelfth has a 29th of February)
        let years = if rule.contains("INTERVAL") { 25 } else { 9 };
        let from = day(300 * 40);
        assert!((from - r.near(from)).num_days() < years * 366, "{rule}");
    }
    assert!(rule::counts_far("FREQ=DAILY;COUNT=1001;BYMONTH=5"));
    assert!(!rule::counts_far("FREQ=DAILY;COUNT=1000") && !rule::counts_far("FREQ=DAILY"));
}

#[test]
fn a_series_ends_skips_days_and_always_has_its_first() {
    let mut e = entry(date(2026, 1, 5), 540, "FREQ=WEEKLY;BYDAY=MO");
    e.until = Some(date(2026, 1, 26));
    e.skipped = vec![date(2026, 1, 12)];
    let all = |e: &Entry| seen(e, date(2026, 1, 1), 60, BERLIN);
    assert_eq!(all(&e), [(5, 1, 540), (19, 1, 540), (26, 1, 540)]);
    // three times, counted from the first
    e = entry(date(2026, 1, 5), 540, "FREQ=MONTHLY;COUNT=3");
    assert_eq!(seen(&e, date(2026, 1, 1), 366, BERLIN).len(), 3);
    assert_eq!(seen(&e, date(2026, 3, 1), 366, BERLIN), [(5, 3, 540)]);
    // begun on a Monday with a rule for Fridays: the first day stays
    e = entry(date(2026, 1, 5), 540, "FREQ=WEEKLY;BYDAY=FR;COUNT=2");
    assert_eq!(all(&e), [(5, 1, 540), (9, 1, 540), (16, 1, 540)]);
}

#[test]
fn what_lasts_longer_is_there_on_every_day_and_whole_days_have_no_zone() {
    let mut e = entry(date(2026, 1, 5), 23 * 60, "");
    e.duration_minutes = 3 * 60;
    for (day, there) in [(4, false), (5, true), (6, true), (7, false)] {
        let some = !occurrences(&e, date(2026, 1, day), 1, zone(BERLIN)).is_empty();
        assert_eq!(some, there, "{day}");
    }
    // ends at midnight: not on the next day; no length: only on its day
    e.duration_minutes = 60;
    assert!(occurrences(&e, date(2026, 1, 6), 1, zone(BERLIN)).is_empty());
    e.duration_minutes = 0;
    assert_eq!(occurrences(&e, date(2026, 1, 5), 1, zone(BERLIN)).len(), 1);
    // two whole days over the change to summer time, the same everywhere
    let mut e = entry(date(2026, 3, 28), 0, "");
    (e.all_day, e.duration_minutes) = (true, 2 * DAY);
    e.zone.clear();
    for here in [BERLIN, "Asia/Tokyo", "America/New_York"] {
        for (day, there) in [(27, false), (28, true), (29, true), (30, false)] {
            let got = occurrences(&e, date(2026, 3, day), 1, zone(here));
            assert_eq!(!got.is_empty(), there, "{here} {day}");
            assert!(got
                .iter()
                .all(|w| w.date == date(2026, 3, 28) && w.start_minute == 0));
        }
    }
}

#[test]
fn reminders_come_before_the_start_and_for_whole_days_in_the_morning() {
    let mut e = entry(date(2026, 1, 5), 600, "");
    let when = |e: &Entry| occurrences(e, date(2026, 1, 5), 1, zone(BERLIN))[0];
    assert_eq!(reminder_due(&e, &when(&e)), None);
    e.reminder = Some(10);
    let due = reminder_due(&e, &when(&e)).unwrap();
    assert_eq!(zone(BERLIN).wall(due).1, 590);
    // the day before at nine
    (e.all_day, e.start_minute, e.duration_minutes, e.reminder) = (true, 0, DAY, Some(DAY));
    let (day, minute) = zone(BERLIN).wall(reminder_due(&e, &when(&e)).unwrap());
    assert_eq!((date_of(day), minute), (Some(date(2026, 1, 4)), 540));
}

#[test]
fn an_event_out_of_range_is_refused() {
    let good = entry(date(2026, 1, 5), 600, "FREQ=DAILY");
    assert!(check(&good));
    let wrong: [fn(&mut Entry); 14] = [
        |e| e.title = "  ".into(),
        |e| e.title = "a\nb".into(),
        |e| e.title = "x".repeat(MAX_TITLE + 1),
        |e| e.place = "x".repeat(MAX_PLACE + 1),
        |e| e.note = "\u{7}".into(),
        |e| e.date = date(2026, 2, 30),
        |e| e.start_minute = 1440,
        |e| e.duration_minutes = MAX_MINUTES + 1,
        |e| e.zone = "Atlantis/Mitte".into(),
        |e| e.rule = "FREQ=HOURLY".into(),
        |e| e.until = Some(date(2026, 0, 1)),
        |e| e.skipped = vec![date(2026, 1, 1); MAX_SKIPPED + 1],
        |e| e.reminder = Some(MAX_REMINDER + 1),
        // whole days have whole lengths, no hour and no zone
        |e| e.all_day = true,
    ];
    for (i, change) in wrong.iter().enumerate() {
        let mut e = good.clone();
        change(&mut e);
        assert!(!check(&e), "{i}");
    }
    let mut note = good;
    note.note = "Zeile 1\nZeile 2\tEnde".into();
    assert!(check(&note));
}
