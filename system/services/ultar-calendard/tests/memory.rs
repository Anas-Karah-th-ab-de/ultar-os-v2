//! An `.ics` file may bring many events that repeat every day and last a year: what one question
//! needs stays far below the memory the service has (32 MiB, `calendard.toml`). A process of its
//! own, because it looks at the most memory this process ever held.

use ultar_bus::messages::calendar::{
    CalendarOutcome, Date, Entry, Put, MAX_MINUTES, MAX_PLACE, MAX_RANGE_EVENTS, MAX_TITLE,
};
use ultar_calendard::Book;
use ultar_ical::zone::Zone;

/// The most memory this process held so far, in KiB.
fn most() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find_map(|l| l.strip_prefix("VmHWM:"));
    let number = line.unwrap().trim().trim_end_matches(" kB");
    number.parse().unwrap()
}

#[test]
fn a_file_full_of_long_series_does_not_fill_the_memory() {
    let day = |year| Date {
        year,
        month: 12,
        day: 1,
    };
    let mut book = Book::default();
    for n in 0..1_000 {
        let event = Entry {
            title: "x".repeat(MAX_TITLE),
            place: "y".repeat(MAX_PLACE),
            date: day(2020),
            duration_minutes: MAX_MINUTES,
            rule: "FREQ=DAILY".into(),
            ..Entry::default()
        };
        let put = Put {
            id: None,
            instead_of: None,
            event,
        };
        let done = book.put(put, format!("{n}@x"));
        assert!(matches!(done, CalendarOutcome::Done(_)));
    }
    let before = most();
    let shown = book.range(day(2026), 1, Zone::named("Europe/Berlin").unwrap());
    assert!(shown.more && shown.events.len() == MAX_RANGE_EVENTS);
    let grown = most() - before;
    assert!(grown < 16 * 1024, "{grown} KiB more for one day");
}
