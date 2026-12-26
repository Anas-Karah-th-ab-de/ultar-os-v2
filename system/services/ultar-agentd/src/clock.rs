//! What day and time it is where the person is. A model knows neither by itself ("I have no access
//! to the current time", test device, 26.12.2026): every ask names both, behind the request, so
//! that the rules before it stay the beginning a model has read already. Who asks for nothing but
//! the time is answered without a model ([`crate::minimal::asks_the_time`]).

use std::time::{SystemTime, UNIX_EPOCH};
use ultar_bus::{Text, TextArg};
use ultar_i18n::session::clock_key;
use ultar_i18n::{tz, Date};

/// A clock that was never set stands before this moment (2024-01-01 UTC).
const SET: i64 = 1_704_067_200;
const DAY: i64 = 86_400;
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A moment as the clock of the person shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Now {
    date: Date,
    /// Minutes since midnight.
    minute: i64,
    /// The time zone, and how many minutes it lies east of UTC.
    zone: String,
    east: i64,
}

/// This moment in the time zone `zone`; `None`: the clock of the device was never set.
pub fn now(zone: &str) -> Option<Now> {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    at(i64::try_from(since.as_secs()).ok()?, zone)
}

/// The moment `unix` (seconds since 1970) in the time zone `zone`. In one nobody knows it is UTC,
/// and is called so.
pub fn at(unix: i64, zone: &str) -> Option<Now> {
    if unix < SET {
        return None;
    }
    let zone = if tz::known(zone) { zone } else { "UTC" };
    let offset = tz::offset(zone, unix);
    Some(Now {
        date: Date::from_unix_seconds(unix, offset).ok()?,
        minute: (unix + i64::from(offset)).rem_euclid(DAY) / 60,
        zone: zone.to_owned(),
        east: i64::from(offset) / 60,
    })
}

/// "03:26"
fn hours(minutes: i64) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

impl Now {
    /// For the model: `Saturday, 26 December 2026, 03:26, time zone Europe/Berlin (UTC+01:00)`.
    pub fn told(&self) -> String {
        let (day, month) = (self.date.weekday().number_from_sunday(), self.date.month());
        let day = DAYS.get(usize::from(day)).copied().unwrap_or_default();
        let month = MONTHS.get(usize::from(month) - 1).copied();
        let sign = if self.east < 0 { '-' } else { '+' };
        format!(
            "{day}, {} {} {}, {}, time zone {} (UTC{sign}{})",
            self.date.day(),
            month.unwrap_or_default(),
            self.date.year(),
            hours(self.minute),
            self.zone,
            hours(self.east.abs()),
        )
    }

    /// For the person who asked for it, in the language of the interface and as they read a time
    /// and the names of the months.
    pub fn said(&self) -> Text {
        let minute = u16::try_from(self.minute).unwrap_or_default();
        let day = format!("cal.day.{}", self.date.weekday().id());
        let month = format!("cal.month.{}", self.date.month());
        Text::key("agent.tells.now")
            .with(TextArg::Key(clock_key(minute)))
            .with(TextArg::Key(day))
            .with(TextArg::Number(i64::from(self.date.day())))
            .with(TextArg::Key(month))
            .with(TextArg::Verbatim(self.date.year().to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-26 02:26:59 UTC, a Saturday.
    const NIGHT: i64 = 1_798_252_019;

    #[test]
    fn a_model_is_told_the_day_and_the_time_of_the_person() {
        let told = |unix, zone| at(unix, zone).map(|now| now.told()).unwrap_or_default();
        assert_eq!(
            told(NIGHT, "Europe/Berlin"),
            "Saturday, 26 December 2026, 03:26, time zone Europe/Berlin (UTC+01:00)"
        );
        // another day already or still, half hours, west of Greenwich
        assert_eq!(
            told(NIGHT, "Asia/Kolkata"),
            "Saturday, 26 December 2026, 07:56, time zone Asia/Kolkata (UTC+05:30)"
        );
        assert_eq!(
            told(NIGHT, "America/New_York"),
            "Friday, 25 December 2026, 21:26, time zone America/New_York (UTC-05:00)"
        );
        // in summer the same zone lies elsewhere
        let summer = told(NIGHT - 180 * DAY, "Europe/Berlin");
        assert!(summer.ends_with("(UTC+02:00)"), "{summer}");
        // a zone that is not known yet, a clock that was never set
        let nowhere = told(NIGHT, "");
        assert!(nowhere.ends_with("02:26, time zone UTC (UTC+00:00)"));
        assert_eq!(at(3_600, "Europe/Berlin"), None);
    }

    #[test]
    fn the_person_reads_it_in_their_language() {
        let said = at(NIGHT, "Europe/Berlin").unwrap().said();
        for (lang, wanted) in [
            ("en", "It is 03:26. Today is Saturday, 26 December 2026."),
            ("ar", "الساعة الآن 03:26. اليوم السبت، 26 كانون الأول 2026."),
        ] {
            assert_eq!(crate::plain::tests::shown(&said, lang), wanted);
        }
    }
}
