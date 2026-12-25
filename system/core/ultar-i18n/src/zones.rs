//! The time zones a clock can go by without a zone file (`zones.txt`, made by `zones.py`): each
//! with the rule in force now, as the zone files end with it (POSIX `TZ`): `CET-1CEST,M3.5.0,M10.5.0/3`
//! is an hour ahead of UTC, two from the last Sunday of March until the last of October. Only a
//! zone file knows what was before – another rule, another offset – and a single year that is
//! different (Cuba keeps its summer time in the winter of 2026).

use crate::tz::{days_from_civil, year_of};

const TABLE: &str = include_str!("zones.txt");
/// Seconds of a day.
const DAY: i64 = 86_400;
/// When a clock is set if the rule does not say: at two o'clock.
const TWO: i64 = 2 * 3600;

/// Seconds east of UTC of the zone `name` at `unix` seconds; `None`: there is no such zone.
pub(crate) fn offset(name: &str, unix: i64) -> Option<i32> {
    Some(rule(name)?.offset(unix))
}

/// Whether there is a zone `name`.
pub(crate) fn has(name: &str) -> bool {
    rule(name).is_some()
}

fn rule(name: &str) -> Option<Rule> {
    let lines = TABLE.lines().filter(|line| !line.starts_with('#'));
    let mut rules = lines.filter_map(|line| line.split_once(' '));
    let (rule, _) = rules.find(|(_, names)| names.split(' ').any(|n| n == name))?;
    Rule::parse(rule)
}

/// The rule of a zone: its offset (seconds east of UTC), and the one of its summer with the days
/// on which the clock is set there and back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rule {
    standard: i64,
    summer: Option<(i64, Change, Change)>,
}

/// `M3.5.0/2`: the month, the week in it (5: the last), the weekday (0: Sunday), and the seconds
/// since midnight, before it or on a later day, too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Change {
    month: i64,
    week: i64,
    weekday: i64,
    time: i64,
}

impl Rule {
    fn parse(text: &str) -> Option<Self> {
        let (offsets, days) = match text.split_once(',') {
            Some((offsets, days)) => (offsets, Some(days)),
            None => (text, None),
        };
        // (written the other way round there: so many hours until UTC)
        let (west, rest) = time(word(offsets)?)?;
        let standard = -west;
        let Some(days) = days else {
            let summer = None;
            return rest.is_empty().then_some(Self { standard, summer });
        };
        let (summer, rest) = match word(rest)? {
            "" => (standard + 3600, ""),
            west => time(west).map(|(west, rest)| (-west, rest))?,
        };
        let (begin, end) = days.split_once(',')?;
        let summer = Some((summer, Change::parse(begin)?, Change::parse(end)?));
        rest.is_empty().then_some(Self { standard, summer })
    }

    fn offset(self, unix: i64) -> i32 {
        let ahead = self.summer.map_or(self.standard, |(summer, begin, end)| {
            let year = year_of((unix + self.standard).div_euclid(DAY));
            let begin = begin.day(year) - self.standard;
            let end = end.day(year) - summer;
            // (south of the equator the summer goes over the end of the year)
            let on = if begin < end {
                (begin..end).contains(&unix)
            } else {
                !(end..begin).contains(&unix)
            };
            if on {
                summer
            } else {
                self.standard
            }
        });
        i32::try_from(ahead).unwrap_or(0)
    }
}

impl Change {
    fn parse(text: &str) -> Option<Self> {
        let (day, at) = match text.split_once('/') {
            Some((day, at)) => (day, time(at).filter(|(_, rest)| rest.is_empty())?.0),
            None => (text, TWO),
        };
        let mut parts = day.strip_prefix('M')?.split('.').map(str::parse::<i64>);
        let mut next = |most| parts.next()?.ok().filter(|n| (0..=most).contains(n));
        let (month, week, weekday) = (next(12)?, next(5)?, next(6)?);
        (month > 0 && week > 0).then_some(Self {
            month,
            week,
            weekday,
            time: at,
        })
    }

    /// When it is in `year`, by the clock that is set then (seconds since 1970).
    fn day(self, year: i64) -> i64 {
        let first = days_from_civil(year, self.month, 1);
        let next = days_from_civil(year + self.month / 12, self.month % 12 + 1, 1);
        // 1970-01-01 was a Thursday
        let weekday = (first + 4).rem_euclid(7);
        let mut day = first + (self.weekday - weekday).rem_euclid(7) + 7 * (self.week - 1);
        if day >= next {
            day -= 7;
        }
        day * DAY + self.time
    }
}

/// What follows the name of an offset (`CET`, `<+0330>`).
fn word(text: &str) -> Option<&str> {
    if let Some(name) = text.strip_prefix('<') {
        return name.split_once('>').map(|(_, rest)| rest);
    }
    let rest = text.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    (rest.len() < text.len()).then_some(rest)
}

/// `-3:30` in seconds, and what follows.
fn time(text: &str) -> Option<(i64, &str)> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let end = digits.find(|c: char| !c.is_ascii_digit() && c != ':');
    let (number, rest) = digits.split_at(end.unwrap_or(digits.len()));
    let mut seconds = 0;
    for (n, part) in number.split(':').enumerate() {
        seconds += part.parse::<i64>().ok()? * [3600, 60, 1].get(n)?;
    }
    Some((sign * seconds, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;

    fn utc(year: i64, month: i64, day: i64, hour: i64) -> i64 {
        days_from_civil(year, month, day) * DAY + hour * HOUR
    }

    #[test]
    fn every_line_of_the_table_is_a_rule() {
        let mut zones = 0;
        for line in TABLE.lines().filter(|line| !line.starts_with('#')) {
            let (rule, names) = line.split_once(' ').unwrap();
            let parsed = Rule::parse(rule).unwrap_or_else(|| panic!("{rule}"));
            assert!(parsed.standard.abs() <= 14 * HOUR, "{rule}");
            assert!(parsed.standard % 900 == 0, "{rule}");
            for name in names.split(' ') {
                assert!(crate::tz::valid(name), "{name}");
                zones += 1;
            }
        }
        assert!(zones > 550, "{zones}");
        for damaged in "|CET|-1|CET-1x|CET-1CEST|CET-1CEST,M3.5.0|<+03-3".split('|') {
            assert_eq!(Rule::parse(damaged), None, "{damaged:?}");
        }
        for damaged in "|M3.5|M13.1.0|M3.6.0|M3.0.0|M3.5.7|J60|M3.5.0/x".split('|') {
            assert_eq!(Change::parse(damaged), None, "{damaged:?}");
        }
    }

    #[test]
    fn zones_all_over_the_world_have_their_time() {
        let at = |zone: &str, unix: i64| offset(zone, unix).map(|o| f64::from(o) / 3600.0);
        let (january, july) = (utc(2027, 1, 15, 12), utc(2027, 7, 15, 12));
        for (zone, winter, summer) in [
            ("America/New_York", -5.0, -4.0),
            ("America/Los_Angeles", -8.0, -7.0),
            ("America/St_Johns", -3.5, -2.5),
            ("America/Sao_Paulo", -3.0, -3.0),
            ("Africa/Cairo", 2.0, 3.0),
            ("Asia/Tokyo", 9.0, 9.0),
            ("Asia/Kolkata", 5.5, 5.5),
            ("Asia/Kathmandu", 5.75, 5.75),
            ("Australia/Sydney", 11.0, 10.0),
            ("Australia/Lord_Howe", 11.0, 10.5),
            ("Pacific/Auckland", 13.0, 12.0),
            ("Asia/Damascus", 3.0, 3.0),
            ("Europe/Dublin", 0.0, 1.0),
            ("Etc/UTC", 0.0, 0.0),
            ("Etc/GMT-3", 3.0, 3.0),
        ] {
            assert_eq!(at(zone, january), Some(winter), "{zone} in January");
            assert_eq!(at(zone, july), Some(summer), "{zone} in July");
        }
        assert_eq!(at("Europe/Berln", january), None);
        assert!(has("Asia/Tokyo") && !has("Tokyo") && !has("") && !has("CET-1"));
    }

    /// The days of 2027 on which the clock is set there and back (UTC), and the hours it is ahead
    /// between them and before: the last Sunday, the second, a Saturday at 24:00, the evening
    /// before (Greenland, Lebanon), 26 hours after midnight (Jerusalem), a Thursday's end
    /// (Egypt), half an hour of summer, and the southern summer.
    #[test]
    fn the_clock_is_set_on_its_day_at_its_hour() {
        type Moment = (i64, i64, i64);
        let at = |(month, day, time): Moment| {
            utc(2027, month, day, time / 100) + time % 100 * 60 // 1530: at half past three
        };
        for (zone, there, back, between, before) in [
            ("Europe/Berlin", (3, 28, 100), (10, 31, 100), 2.0, 1.0),
            ("America/New_York", (3, 14, 700), (11, 7, 600), -4.0, -5.0),
            ("America/Nuuk", (3, 28, 100), (10, 31, 100), -1.0, -2.0),
            ("Asia/Beirut", (3, 27, 2200), (10, 30, 2100), 3.0, 2.0),
            ("Asia/Jerusalem", (3, 26, 0), (10, 30, 2300), 3.0, 2.0),
            ("Africa/Cairo", (4, 29, 2200), (10, 28, 2100), 3.0, 2.0),
            ("America/Santiago", (4, 4, 300), (9, 5, 400), -4.0, -3.0),
            ("Australia/LHI", (4, 3, 1500), (10, 2, 1530), 10.5, 11.0),
            ("Pacific/Chatham", (4, 3, 1400), (9, 25, 1400), 12.75, 13.75),
        ] {
            let ahead = |unix| offset(zone, unix).map(|o| f64::from(o) / 3600.0);
            let around = |set: i64| (ahead(set - 1), ahead(set));
            assert_eq!(around(at(there)), (Some(before), Some(between)), "{zone}");
            assert_eq!(around(at(back)), (Some(between), Some(before)), "{zone}");
        }
    }
}
