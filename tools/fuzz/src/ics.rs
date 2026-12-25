//! Target `ics`: calendar files (`system/core/ultar-ical`, `read`) – invitations from mail and
//! downloads. The calendar app reads them in its cell and hands the events to the calendar service.
//!
//! The input is the file. What is read out of it is something the service takes, its days are
//! worked out now and at the end of the calendar, and what is written of it can be read again.

use ultar_bus::messages::calendar::Date;
use ultar_ical::zone::Zone;
use ultar_ical::{check, occurrences, read::read, write::write};

/// 1.12.2026, the moment the file is written.
const NOW: i64 = 1_796_126_400;
/// Days looked at: a month with the weeks around it.
const DAYS: u32 = 62;

/// One file.
pub fn run(data: &[u8]) {
    let Some(here) = Zone::named("Europe/Berlin") else {
        return;
    };
    let Some(found) = read(data, here, "x") else {
        return;
    };
    let late = Date {
        year: 2199,
        month: 11,
        day: 1,
    };
    for event in &found.events {
        assert!(check(event), "the service refuses it: {event:?}");
        for from in [event.date, late] {
            let _ = occurrences(event, from, DAYS, here);
        }
    }
    let written = write(&found.events, here, NOW);
    let again = read(written.as_bytes(), here, "x");
    assert!(found.events.is_empty() || again.is_some(), "{written}");
}

/// An invitation as Outlook writes it (a zone of its own, moved and left out days), the last day of
/// every month, and one that is called off.
pub fn seeds() -> Vec<Vec<u8>> {
    let zone = "BEGIN:VTIMEZONE\r\nTZID:Customized Time Zone 1\r\nBEGIN:STANDARD\r\n\
        DTSTART:16010101T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\n\
        RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\n\
        DTSTART:16010101T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\n\
        RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3\r\nRDATE:20270301T020000\r\n\
        END:DAYLIGHT\r\nEND:VTIMEZONE\r\n";
    let weekly = "BEGIN:VEVENT\r\nORGANIZER;CN=\"Haddad, Leila\":mailto:leila@firma.example\r\n\
        DESCRIPTION;LANGUAGE=de-DE:Agenda:\\n1. Zahlen\\; Ausblick\\, dann\r\n Fragen\r\nUID:a@b\r\n\
        SUMMARY:Quartal\r\nDTSTART;TZID=Customized Time Zone 1:20260112T093000\r\n\
        DTEND;TZID=Customized Time Zone 1:20260112T110000\r\n\
        RRULE:FREQ=WEEKLY;WKST=MO;UNTIL=20260413T155959Z;BYDAY=MO,WE\r\n\
        EXDATE;TZID=Europe/Berlin:20260309T180000,20260316T180000\r\nRDATE:20260601T100000\r\n\
        BEGIN:VALARM\r\nTRIGGER;RELATED=START:-PT15M\r\nACTION:DISPLAY\r\nEND:VALARM\r\n\
        END:VEVENT\r\nBEGIN:VEVENT\r\nUID:a@b\r\nSUMMARY:Verschoben\r\n\
        RECURRENCE-ID;TZID=Europe/Berlin:20260119T093000\r\nDTSTART:20260120T200000Z\r\n\
        DURATION:P1DT2H\r\nEND:VEVENT\r\n";
    let monthly = "BEGIN:VEVENT\r\nUID:m\r\nDTSTART;VALUE=DATE:20260131\r\n\
        DTEND;VALUE=DATE:20260203\r\nRRULE:FREQ=MONTHLY;COUNT=500;BYMONTHDAY=-1\r\nEND:VEVENT\r\n";
    let off = "BEGIN:VEVENT\r\nUID:x\r\nSTATUS:CANCELLED\r\nDTSTART:20260120T200000Z\r\n\
        END:VEVENT\r\n";
    let file = |method: &str, parts: &[&str]| {
        let parts = parts.concat();
        let head = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nMETHOD:{method}\r\n");
        format!("{head}{parts}END:VCALENDAR\r\n").into_bytes()
    };
    vec![
        file("REQUEST", &[zone, weekly]),
        file("PUBLISH", &[monthly]),
        file("CANCEL", &[off]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_are_whole_calendars() {
        let here = Zone::named("Europe/Berlin").unwrap();
        let read = |seed: &Vec<u8>| read(seed, here, "x").unwrap();
        let seeds = seeds();
        let events: Vec<usize> = seeds.iter().map(|s| read(s).events.len()).collect();
        assert!(events[0] >= 1 && events[1] == 1, "{events:?}");
        assert_eq!(read(&seeds[2]).cancelled, ["x"]);
        seeds.iter().for_each(|seed| run(seed));
    }
}
