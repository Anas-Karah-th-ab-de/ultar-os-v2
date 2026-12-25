use super::*;
use crate::read::{read, Found, MAX_FILE};
use crate::write::{file_name, write};

const HERE: &str = "Europe/Berlin";
/// 1 December 2026, 12:00 UTC.
const NOW: i64 = 1_796_126_400;

fn date(year: u16, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn here() -> Zone {
    Zone::named(HERE).unwrap()
}

fn found(body: &str) -> Found {
    let file = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}END:VCALENDAR\r\n");
    read(file.as_bytes(), here(), "Ohne Titel").unwrap()
}

fn one(body: &str) -> Entry {
    let mut found = found(&format!(
        "BEGIN:VEVENT\r\nUID:a@b\r\n{body}\r\nEND:VEVENT\r\n"
    ));
    assert_eq!((found.events.len(), found.refused), (1, 0), "{body}");
    found.events.remove(0)
}

/// `date minute` of what takes place in the 60 days from `from` on.
fn seen(e: &Entry, from: Date) -> Vec<(u8, u8, u16)> {
    let all = occurrences(e, from, 60, here());
    all.iter()
        .map(|w| (w.date.day, w.date.month, w.start_minute))
        .collect()
}

const OUTLOOK: &str = "BEGIN:VTIMEZONE\r\n\
TZID:W. Europe Standard Time\r\n\
BEGIN:STANDARD\r\nDTSTART:16010101T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\n\
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10\r\nEND:STANDARD\r\n\
BEGIN:DAYLIGHT\r\nDTSTART:16010101T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\n\
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3\r\nEND:DAYLIGHT\r\n\
END:VTIMEZONE\r\n\
BEGIN:VEVENT\r\n\
ORGANIZER;CN=\"Haddad, Leila\":mailto:leila@firma.example\r\n\
DESCRIPTION;LANGUAGE=de-DE:Agenda:\\n1. Zahlen\\; Ausblick\\, dann \
Fragen\\nZu\r\n gang über den Link\r\n\
UID:040000008200E00074C5B7101A82E008\r\n\
SUMMARY;LANGUAGE=de-DE:Quartal · مراجعة\r\n\
DTSTART;TZID=W. Europe Standard Time:20260112T093000\r\n\
DTEND;TZID=W. Europe Standard Time:20260112T110000\r\n\
LOCATION:Raum 4\\, 2. Stock\r\n\
X-ALT-DESC;FMTTYPE=text/html:<html><body>1: 2</body></html>\r\n\
BEGIN:VALARM\r\nDESCRIPTION:REMINDER\r\nTRIGGER;RELATED=START:-PT15M\r\nACTION:DISPLAY\r\n\
END:VALARM\r\n\
END:VEVENT\r\n";

#[test]
fn an_invitation_from_outlook_is_read_whole() {
    let f = found(&format!("METHOD:REQUEST\r\n{OUTLOOK}"));
    assert_eq!(
        (f.from.as_str(), f.refused, f.events.len()),
        ("Haddad, Leila", 0, 1)
    );
    let e = &f.events[0];
    assert_eq!(e.title, "Quartal · مراجعة");
    assert_eq!(
        (e.date, e.start_minute, e.duration_minutes),
        (date(2026, 1, 12), 570, 90)
    );
    assert_eq!(
        (e.zone.as_str(), e.place.as_str()),
        (HERE, "Raum 4, 2. Stock")
    );
    assert_eq!(
        e.note,
        "Agenda:\n1. Zahlen; Ausblick, dann Fragen\nZugang über den Link"
    );
    assert_eq!((e.reminder, e.all_day), (Some(15), false));
}

#[test]
fn a_zone_without_a_name_of_the_world_is_found_by_its_clock() {
    let own = OUTLOOK.replace("W. Europe Standard Time", "Customized Time Zone 1");
    let e = &found(&own).events[0];
    assert_eq!(
        (e.zone.as_str(), seen(e, date(2026, 1, 1))),
        (HERE, vec![(12, 1, 570)])
    );
    // the clock of New York: the same file, other changes
    let west = own.replace("BYDAY=-1SU;BYMONTH=10", "BYDAY=1SU;BYMONTH=11");
    let west = west.replace("BYDAY=-1SU;BYMONTH=3", "BYDAY=2SU;BYMONTH=3");
    let west = west.replace("+0200", "-0400").replace("+0100", "-0500");
    let e = &found(&west).events[0];
    assert_eq!(e.zone, "America/New_York");
    assert_eq!(seen(e, date(2026, 1, 1)), [(12, 1, 930)]);
}

#[test]
fn times_are_read_in_every_form() {
    let utc = one("SUMMARY:x\r\nDTSTART:20260701T100000Z\r\nDURATION:PT45M");
    assert_eq!((utc.zone.as_str(), utc.duration_minutes), ("UTC", 45));
    assert_eq!(seen(&utc, date(2026, 7, 1)), [(1, 7, 720)]);
    let floating = one("DTSTART:20260701T100000");
    assert_eq!(
        (floating.zone.as_str(), floating.title.as_str()),
        ("", "Ohne Titel")
    );
    assert_eq!(seen(&floating, date(2026, 7, 1)), [(1, 7, 600)]);
    let tokyo = one("DTSTART;TZID=Asia/Tokyo:20260701T060000\r\nDTEND:20260630T230000Z");
    assert_eq!(tokyo.duration_minutes, 120);
    assert_eq!(seen(&tokyo, date(2026, 6, 1)), [(30, 6, 1380)]);
    let whole = one("DTSTART;VALUE=DATE:20260701\r\nDTEND;VALUE=DATE:20260704");
    assert!(whole.all_day && whole.zone.is_empty());
    assert_eq!(whole.duration_minutes, 3 * DAY);
    assert_eq!(one("DTSTART;VALUE=DATE:20260701").duration_minutes, DAY);
    // the alarm of a whole day counts from midnight in the file, from nine o'clock here
    let alarm = |t: &str| format!("BEGIN:VALARM\r\nTRIGGER:{t}\r\nEND:VALARM");
    let day = |t: &str| one(&format!("DTSTART;VALUE=DATE:20260701\r\n{}", alarm(t))).reminder;
    assert_eq!(
        (day("-PT15H"), day("PT9H"), day("PT12H")),
        (Some(DAY), Some(0), None)
    );
    let at = format!("DTSTART:20260701T100000Z\r\n{}", alarm("20260630T100000Z"));
    assert_eq!(one(&at).reminder, Some(DAY));
}

#[test]
fn a_series_keeps_its_end_its_gaps_and_its_changed_day() {
    let series = "BEGIN:VEVENT\r\nUID:s@g\r\nSUMMARY:Kurs\r\n\
DTSTART;TZID=Europe/Berlin:20260302T180000\r\nDTEND;TZID=Europe/Berlin:20260302T190000\r\n\
RRULE:FREQ=WEEKLY;WKST=MO;UNTIL=20260413T155959Z;BYDAY=MO\r\n\
EXDATE;TZID=Europe/Berlin:20260309T180000,20260316T180000\r\nEND:VEVENT\r\n";
    let moved = "BEGIN:VEVENT\r\nUID:s@g\r\nSUMMARY:Kurs (Raum 2)\r\n\
RECURRENCE-ID;TZID=Europe/Berlin:20260323T180000\r\n\
DTSTART;TZID=Europe/Berlin:20260324T200000\r\nDURATION:PT1H\r\nEND:VEVENT\r\n";
    let f = found(&format!("{series}{moved}"));
    assert_eq!((f.events.len(), f.refused), (2, 0));
    let s = &f.events[0];
    // until 15:59:59 UTC on 13 April, a second before 18:00 summer time: the 6th is the last
    assert_eq!(s.until, Some(date(2026, 4, 12)));
    assert_eq!(
        seen(s, date(2026, 3, 1)),
        [(2, 3, 1080), (30, 3, 1080), (6, 4, 1080)]
    );
    assert_eq!(
        (f.events[1].uid.as_str(), f.events[1].rule.as_str()),
        ("s@g#20260323", "")
    );
    assert_eq!(seen(&f.events[1], date(2026, 3, 1)), [(24, 3, 1200)]);
    // days added by name
    let added = "DTSTART:20260302T100000Z\r\nRDATE:20260305T100000Z,20260309T100000Z";
    let f = found(&format!(
        "BEGIN:VEVENT\r\nUID:r\r\n{added}\r\nEND:VEVENT\r\n"
    ));
    let uids: Vec<_> = f.events.iter().map(|e| e.uid.as_str()).collect();
    assert_eq!(uids, ["r", "r#20260305", "r#20260309"]);
    assert_eq!(
        part_of(&"ü".repeat(200), date(2026, 3, 5)).len(),
        MAX_UID - 1
    );
    assert_eq!(part("s@g#20260323"), Some(("s@g", date(2026, 3, 23))));
    assert!(part("s@g").is_none() && part("s#20261301").is_none() && part("s#2026-3-1").is_none());
}

#[test]
fn what_cannot_be_kept_is_counted_and_a_broken_line_costs_only_itself() {
    let event = |body: &str| format!("BEGIN:VEVENT\r\nUID:x\r\n{body}\r\nEND:VEVENT\r\n");
    let bad = [
        event("SUMMARY:ohne Anfang"),
        event("DTSTART:20260132T100000Z"),
        event("DTSTART:20260101T100000Z\r\nRRULE:FREQ=HOURLY"),
        event("DTSTART:20260101T100000Z\r\nRRULE:FREQ=DAILY\r\nEXRULE:FREQ=WEEKLY"),
        event("DTSTART:20260101T100000Z\r\nDTEND:20260101T090000Z"),
    ];
    let good = event("DTSTART:20260101T100000Z\r\nkaputt\r\n;=:\r\nDESCRIPTION\r\nSUMMARY:geht");
    let f = found(&format!("{}{good}", bad.concat()));
    assert_eq!(
        (f.refused, f.events.len(), f.events[0].title.as_str()),
        (5, 1, "geht")
    );
    // called off: by the event, by the whole file
    let off = found(&event("DTSTART:20260101T100000Z\r\nSTATUS:CANCELLED"));
    assert_eq!((off.events.len(), off.cancelled), (0, vec!["x".to_owned()]));
    let off = found(&format!(
        "METHOD:CANCEL\r\n{}",
        event("DTSTART:20260101T100000Z")
    ));
    assert_eq!(off.cancelled.len(), 1);
    // cut in the middle, not a calendar, nested without end, too large
    let zone = here();
    let whole = format!("BEGIN:VCALENDAR\r\n{good}{good}END:VCALENDAR\r\n");
    assert!(read(&whole.as_bytes()[..whole.len() - 30], zone, "x").is_none());
    assert!(read(b"<html>BEGIN:VCALENDAR</html>", zone, "x").is_none());
    assert!(read("BEGIN:VCALENDAR\n".repeat(9).as_bytes(), zone, "x").is_none());
    assert!(read(&vec![b' '; MAX_FILE + 1], zone, "x").is_none());
}

fn series() -> Entry {
    Entry {
        uid: "s@ultar".into(),
        title: "Besprechung, Teil 1; مراجعة".into(),
        date: date(2026, 1, 5),
        start_minute: 600,
        duration_minutes: 90,
        zone: HERE.into(),
        place: "Raum \\ 4".into(),
        note: "Zeile 1\nZeile 2, mit: Zeichen; und einem langen Rest, der umbrochen wird".into(),
        rule: "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH".into(),
        until: Some(date(2026, 12, 31)),
        skipped: vec![date(2026, 1, 8), date(2026, 3, 30)],
        reminder: Some(30),
        ..Entry::default()
    }
}

#[test]
fn what_is_written_is_read_back_the_same() {
    let mut whole = series();
    (whole.uid, whole.all_day, whole.start_minute) = ("d@ultar".into(), true, 0);
    (whole.zone, whole.duration_minutes, whole.reminder) = (String::new(), 2 * DAY, Some(DAY));
    let file = write(&[series(), whole.clone()], here(), NOW);
    let f = read(file.as_bytes(), here(), "x").unwrap();
    assert_eq!((f.refused, f.events), (0, vec![series(), whole]));
    assert!(file.lines().all(|l| l.len() <= 76), "{file}");
    // a single event is written in universal time and takes place at the same moment
    let mut single = series();
    (single.rule, single.until, single.skipped) = (String::new(), None, Vec::new());
    let file = write(&[single.clone()], here(), NOW);
    assert!(file.contains("DTSTART:20260105T090000Z\r\n") && !file.contains("VTIMEZONE"));
    let back = read(file.as_bytes(), here(), "x").unwrap().events.remove(0);
    assert_eq!(
        seen(&back, date(2026, 1, 1)),
        seen(&single, date(2026, 1, 1))
    );
    // one without a zone is written as it is here
    single.zone.clear();
    assert!(write(&[single], here(), NOW).contains("DTSTART:20260105T090000Z\r\n"));
}

#[test]
fn the_rules_of_the_clock_stand_beside_a_series() {
    let mut e = series();
    let file = write(&[e.clone()], here(), NOW);
    for line in [
        "TZID:Europe/Berlin",
        "DTSTART:20250330T020000",
        "RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU",
        "TZOFFSETFROM:+0100",
        "DTSTART:20251026T030000",
        "RRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU",
        "DTSTAMP:20261201T120000Z",
    ] {
        assert!(file.contains(&format!("{line}\r\n")), "{line}\n{file}");
    }
    e.zone = "America/New_York".into();
    let file = write(&[e.clone()], here(), NOW);
    assert!(
        file.contains("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\r\n"),
        "{file}"
    );
    // no change of the clock: one line of standard time
    e.zone = "Asia/Damascus".into();
    let file = write(&[e.clone()], here(), NOW);
    assert!(
        file.contains("TZOFFSETTO:+0300\r\n") && !file.contains("DAYLIGHT"),
        "{file}"
    );
    // read under a foreign name, every zone is found again by these rules
    let far = [
        "America/New_York",
        "Asia/Damascus",
        "Asia/Kolkata",
        "Australia/Sydney",
    ];
    for zone in far.into_iter().chain([HERE]) {
        e.zone = zone.into();
        let file = write(&[e.clone()], here(), NOW).replace(zone, "Unbekannt");
        let back = &read(file.as_bytes(), here(), "x").unwrap().events[0];
        assert_eq!(
            seen(back, date(2026, 2, 20)),
            seen(&e, date(2026, 2, 20)),
            "{zone}"
        );
    }
}

#[test]
fn a_damaged_file_never_stops_the_program() {
    let good = write(&[series()], here(), NOW) + &found_file();
    let (mut seed, bytes) = (0x9e37_79b9_u32, good.as_bytes());
    for _ in 0..1200 {
        let mut damaged = bytes.to_vec();
        for _ in 0..6 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = seed as usize % damaged.len().max(1);
            match seed >> 29 {
                _ if damaged.is_empty() => break,
                0 | 1 => damaged[at] = (seed >> 8) as u8,
                2 | 3 => damaged[at] = b"0123456789:;=,\n-+TZP"[(seed >> 9) as usize % 20],
                4 => drop(damaged.drain(at..(at + 7).min(damaged.len()))),
                5 => damaged.truncate(at.max(1)),
                _ => damaged.insert(at, b"\r\n \"\\"[(seed >> 11) as usize % 5]),
            }
        }
        if let Some(f) = read(&damaged, here(), "x") {
            assert!(f.events.iter().all(check));
        }
    }
}

fn found_file() -> String {
    format!("BEGIN:VCALENDAR\r\n{OUTLOOK}END:VCALENDAR\r\n")
}

#[test]
fn a_file_name_has_nothing_a_path_would_take_apart() {
    assert_eq!(
        file_name("a/b: ../c", date(2026, 1, 5)),
        "a b c 2026-01-05.ics"
    );
    assert_eq!(
        file_name("مراجعة", date(2026, 1, 5)),
        "مراجعة 2026-01-05.ics"
    );
    assert_eq!(file_name("/", date(2026, 1, 5)), "2026-01-05.ics");
    assert!(file_name(&"ü".repeat(300), date(2026, 1, 5)).len() < 100);
}

fn timed(what: &str, work: impl FnOnce() -> String) {
    let begun = std::time::Instant::now();
    let said = work();
    eprintln!("ZEIT {what}: {:?} {said}", begun.elapsed());
}

#[test]
fn messen_boese_dateien() {
    let event = |body: &str| format!("BEGIN:VEVENT\r\nUID:x\r\nDTSTART:19700101T100000Z\r\n{body}\r\nEND:VEVENT\r\n");
    for rule in [
        "FREQ=DAILY;INTERVAL=7;BYDAY=TU",
        "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30",
        "FREQ=DAILY;BYMONTH=2;BYMONTHDAY=30",
        "FREQ=MONTHLY;BYMONTHDAY=31;BYMONTH=4",
        "FREQ=DAILY;BYMONTH=2;BYMONTHDAY=30;BYYEARDAY=1,2,3,4,5,6;BYWEEKNO=1,2,3",
        "FREQ=WEEKLY;BYMONTH=2;BYMONTHDAY=30",
    ] {
        timed(&format!("nie {rule} x100"), || {
            let f = found(&event(&format!("RRULE:{rule}")).repeat(100));
            format!("{} {}", f.events.len(), f.refused)
        });
    }
    for rule in [
        "FREQ=DAILY;COUNT=10000",
        "FREQ=DAILY",
        "FREQ=WEEKLY;COUNT=10000",
        "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR,SA,SU",
        "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;BYSETPOS=1,2,3,4,5,6,7,8,9,10,11,12,13",
        "FREQ=YEARLY;BYDAY=MO,TU,WE,TH,FR,SA,SU",
        "FREQ=YEARLY;BYWEEKNO=1,2,3,4,5,6,7,8,9,10,11,12;BYDAY=MO,TU,WE,TH,FR,SA,SU",
        "FREQ=YEARLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;BYSETPOS=1,2,3,4,5,6,7,8,9,10,11,12,13,-1,-2,-3",
    ] {
        let e = one(&format!("DTSTART:19700101T100000Z\r\nRRULE:{rule}"));
        timed(&format!("fenster {rule} x20"), || {
            let mut n = 0;
            for _ in 0..20 {
                n += occurrences(&e, date(2026, 12, 1), 62, here()).len();
            }
            n.to_string()
        });
        let e = one(&format!("DTSTART:19700101T100000Z\r\nRRULE:{rule}"));
        timed(&format!("fenster2199 {rule} x20"), || {
            let mut n = 0;
            for _ in 0..20 {
                n += occurrences(&e, date(2199, 12, 1), 62, here()).len();
            }
            n.to_string()
        });
    }
    let change = "BEGIN:STANDARD\r\nDTSTART:19700101T000000\r\nTZOFFSETFROM:+0011\r\nTZOFFSETTO:+0012\r\nRRULE:FREQ=MONTHLY;BYMONTHDAY=31;BYMONTH=2\r\nEND:STANDARD\r\n";
    timed("zone x200 Wechsel", || {
        let f = found(&format!("BEGIN:VTIMEZONE\r\nTZID:X\r\n{}END:VTIMEZONE\r\n{}", change.repeat(200), event("SUMMARY:a")));
        f.events.len().to_string()
    });
    timed("lange Zeile 4 MiB Parameter", || {
        let f = found(&event(&format!("SUMMARY{}:a", ";A=B".repeat(900_000))));
        f.events.len().to_string()
    });
    timed("lange Zeile 4 MiB Text", || {
        let f = found(&event(&format!("SUMMARY:{}", "a\\,".repeat(1_200_000))));
        f.events.len().to_string()
    });
    timed("viele leere Zeilen im Ereignis", || {
        let f = found(&event(&"A:\r\n".repeat(900_000)));
        f.events.len().to_string()
    });
    timed("gefaltet", || {
        let f = found(&event(&format!("SUMMARY:a{}", "\r\n b".repeat(900_000))));
        f.events.len().to_string()
    });
}
