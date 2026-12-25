//! A stretch of every day by the clock on the wall – "from 02:00 until 05:00" – and when that is
//! in a time zone (feature `std`). The time window for updates is one: the updater and the Store
//! both take it from here.
//!
//! Where the clock is set forward an hour is missing, where it is set back an hour comes twice.
//! A stretch begins when the clock shows its start, or a later time, for the first time, and is
//! over when it then shows its end for the first time. So one in the doubled hour comes once,
//! and of one that touches the missing hour the rest stays. One that lies in the missing hour
//! altogether begins when the clock is set, and is as long as on any other day.

use crate::tz;

/// Minutes of a day.
pub const DAY_MINUTES: u16 = 24 * 60;
/// Seconds of a day.
const DAY: i64 = 86_400;
/// No clock is taken to be later than this (the year 9999).
const LATEST: u64 = 253_402_300_799;

/// From `start` until `end`, both minutes of the day; over midnight when the end is the smaller
/// one. Both the same: always.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Daily {
    /// The first minute of it.
    pub start: u16,
    /// The first minute after it.
    pub end: u16,
}

impl Daily {
    /// The stretch that holds `now` by the clock of `zone`, or the next one: when it begins and
    /// when it is over (seconds since 1970, as `now`). `None`: it is always.
    pub fn stretch(self, zone: &str, now: u64) -> Option<(u64, u64)> {
        let ahead = |at| i64::from(tz::offset(zone, at));
        let now = i64::try_from(now.min(LATEST)).unwrap_or(0);
        let (begin, over) = self.after(&ahead, now)?;
        let unix = |at| u64::try_from(at).unwrap_or(0);
        Some((unix(begin), unix(over)))
    }

    /// Whether `now` lies in it by the clock of `zone`.
    pub fn holds(self, zone: &str, now: u64) -> bool {
        self.stretch(zone, now)
            .is_none_or(|(begin, _)| begin <= now.min(LATEST))
    }

    /// The first stretch that is not over at `now`, by a clock that is so many seconds `ahead`
    /// of UTC.
    fn after(self, ahead: &dyn Fn(i64) -> i64, now: i64) -> Option<(i64, i64)> {
        if self.start == self.end {
            return None;
        }
        let today = (now + ahead(now)).div_euclid(DAY);
        let mut stretches = (today - 1..=today + 1).map(|day| self.on(ahead, day));
        stretches.find(|(_, over)| *over > now)
    }

    /// The stretch that begins on `day` (days since 1970 by that clock).
    fn on(self, ahead: &dyn Fn(i64) -> i64, day: i64) -> (i64, i64) {
        let start = day * DAY + i64::from(self.start) * 60;
        let lasts = (i64::from(self.end) - i64::from(self.start)) * 60;
        let lasts = lasts.rem_euclid(DAY);
        let (begin, over) = (first(ahead, start), first(ahead, start + lasts));
        (begin, if over > begin { over } else { begin + lasts })
    }
}

/// When the clock shows `wall` (seconds since 1970 as it counts them) or a later time for the
/// first time.
fn first(ahead: &dyn Fn(i64) -> i64, wall: i64) -> i64 {
    let before = ahead(wall - DAY);
    let at = wall - before;
    let after = ahead(at);
    if after == before {
        return at;
    }
    // it was set in the day before
    let set = wall - after;
    if ahead(set) == after {
        return set;
    }
    // it never shows `wall`: when it was set
    let (mut old, mut new) = (set, at);
    while new - old > 1 {
        let middle = old + (new - old) / 2;
        if ahead(middle) == after {
            new = middle;
        } else {
            old = middle;
        }
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3600;
    const BERLIN: &str = "Europe/Berlin";
    const BEIRUT: &str = "Asia/Beirut";
    /// Midnight (UTC) of days in 2026: the two on which Berlin sets its clock, and one in winter.
    const MARCH_29: u64 = 1_774_742_400;
    const OCTOBER_25: u64 = 1_792_886_400;
    const DECEMBER_25: u64 = 1_798_156_800;

    /// `"02:30-05:00"`.
    fn daily(text: &str) -> Daily {
        let minutes = |time: &str| {
            let (hour, minute) = time.split_once(':').unwrap();
            hour.parse::<u16>().unwrap() * 60 + minute.parse::<u16>().unwrap()
        };
        let (start, end) = text.split_once('-').unwrap();
        Daily {
            start: minutes(start),
            end: minutes(end),
        }
    }

    /// Minutes in the two days from `from` on at which it holds: from the first until the last
    /// of each stretch (minutes since `from`).
    fn held(window: &str, zone: &str, from: u64) -> Vec<(u64, u64)> {
        let mut found: Vec<(u64, u64)> = Vec::new();
        for minute in 0..2 * 24 * 60 {
            if !daily(window).holds(zone, from + minute * 60) {
                continue;
            }
            match found.last_mut() {
                Some((_, last)) if *last + 1 == minute => *last = minute,
                _ => found.push((minute, minute)),
            }
        }
        found
    }

    /// Hours and minutes since midnight.
    type Time = (u64, u64);

    /// `[(from, until)]` as [`held`] says them.
    fn spans(times: &[(Time, Time)]) -> Vec<(u64, u64)> {
        let minutes = |(hour, minute)| hour * 60 + minute;
        let span = |(from, until)| (minutes(from), minutes(until) - 1);
        times.iter().copied().map(span).collect()
    }

    #[test]
    fn it_goes_by_the_clock_of_the_zone() {
        // two o'clock is one o'clock UTC in Berlin's winter and midnight in its summer
        let night = "02:00-05:00";
        let winter = spans(&[((1, 0), (4, 0)), ((25, 0), (28, 0))]);
        assert_eq!(held(night, BERLIN, DECEMBER_25), winter);
        let july = DECEMBER_25 - 160 * 24 * HOUR;
        let summer = spans(&[((0, 0), (3, 0)), ((24, 0), (27, 0))]);
        assert_eq!(held(night, BERLIN, july), summer);
        // Damascus is three hours ahead: its night begins the evening before
        let damascus = spans(&[((0, 0), (2, 0)), ((23, 0), (26, 0)), ((47, 0), (48, 0))]);
        assert_eq!(held(night, "Asia/Damascus", DECEMBER_25), damascus);
        let utc = spans(&[((2, 0), (5, 0)), ((26, 0), (29, 0))]);
        assert_eq!(held(night, "UTC", DECEMBER_25), utc);
        // over midnight, and always
        let late = spans(&[((0, 0), (4, 0)), ((22, 0), (28, 0)), ((46, 0), (48, 0))]);
        assert_eq!(held("23:00-05:00", BERLIN, DECEMBER_25), late);
        let always = spans(&[((0, 0), (48, 0))]);
        assert_eq!(held("07:00-07:00", BERLIN, DECEMBER_25), always);
    }

    #[test]
    fn the_missing_hour_leaves_none_out() {
        // on 29 March the clock goes from 02:00 to 03:00 at one o'clock UTC
        let on_that_day = |window, expected| {
            let all = held(window, BERLIN, MARCH_29);
            assert_eq!(all[0], spans(&[expected])[0], "{window}");
            assert!(all[1].0 >= 23 * 60, "{window}: once a day");
        };
        // what is left of it, by the clock
        on_that_day("02:00-05:00", ((1, 0), (3, 0)));
        on_that_day("01:30-02:30", ((0, 30), (1, 0)));
        on_that_day("02:30-03:30", ((1, 0), (1, 30)));
        // all of it is missing: as long as always, right after the clock was set
        on_that_day("02:00-03:00", ((1, 0), (2, 0)));
        on_that_day("02:10-02:50", ((1, 0), (1, 40)));
        // in Beirut the hour after midnight is missing
        let beirut = held("00:10-00:40", BEIRUT, MARCH_29 - 3 * HOUR);
        assert_eq!(beirut, spans(&[((1, 0), (1, 30)), ((24, 10), (24, 40))]));
    }

    #[test]
    fn the_doubled_hour_brings_none_twice() {
        // on 25 October the clock goes from 03:00 back to 02:00 at one o'clock UTC
        let on_that_day = |window, expected| {
            let all = held(window, BERLIN, OCTOBER_25);
            assert_eq!(all[0], spans(&[expected])[0], "{window}");
            assert!(all[1].0 >= 23 * 60, "{window}: once a day");
        };
        on_that_day("02:10-02:50", ((0, 10), (0, 50)));
        on_that_day("02:00-03:00", ((0, 0), (2, 0)));
        on_that_day("02:00-05:00", ((0, 0), (4, 0)));
        on_that_day("02:30-03:30", ((0, 30), (2, 30)));
        on_that_day("03:00-04:00", ((2, 0), (3, 0)));
        // in Beirut the last hour of the day before comes twice
        let beirut = held("23:10-23:40", BEIRUT, OCTOBER_25 - 4 * HOUR);
        assert_eq!(beirut, spans(&[((0, 10), (0, 40)), ((25, 10), (25, 40))]));
    }

    #[test]
    fn the_next_one_is_known_before_it_begins() {
        let noon = MARCH_29 - 12 * HOUR;
        let night = daily("02:00-05:00").stretch(BERLIN, noon);
        assert_eq!(night, Some((MARCH_29 + HOUR, MARCH_29 + 3 * HOUR)));
        assert_eq!(daily("07:00-07:00").stretch(BERLIN, noon), None);
        // no clock is too wrong, and an unknown zone counts as UTC (as on the clock of the bar)
        assert!(!daily("02:00-05:00").holds("Mars/Olympus", 0));
        assert!(daily("02:00-05:00").holds("Asia/Damascus", 0));
        assert!(!daily("02:00-05:00").holds(BERLIN, u64::MAX));
    }
}
