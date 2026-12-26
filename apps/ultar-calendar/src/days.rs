//! Days, months and weeks as the window shows them, and their words.

use ultar_bus::messages::calendar::{Date, Occurrence};
use ultar_i18n::calendar::{Date as Day, WeekStart};
use ultar_i18n::datefmt::{
    format_date_with_weekday, hijri_month_name, month_name, weekday_name, MonthNames,
};
use ultar_i18n::{Arg, Translator};
use ultar_ical::{day_of, DAY};

/// Days of the month grid (six weeks).
pub const GRID: usize = 42;

/// `date` as a day of the catalog's kind.
pub(crate) fn day(date: Date) -> Option<Day> {
    Day::new(date.year.into(), date.month, date.day).ok()
}

/// The day `by` days after `date` (before it if negative).
pub fn shift(date: Date, by: i64) -> Option<Date> {
    ultar_ical::moved(date, by)
}

/// The place of `date` in a week that begins on `start`.
pub fn week_of(date: Date, start: WeekStart) -> Option<usize> {
    let weekday = day(date)?.weekday();
    start.days().iter().position(|d| *d == weekday)
}

/// A month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Month {
    /// Year.
    pub year: u16,
    /// Month (1–12).
    pub month: u8,
}

impl Month {
    /// The month of `date`.
    pub fn of(date: Date) -> Month {
        Month {
            year: date.year,
            month: date.month,
        }
    }

    /// Its first day.
    pub fn first(self) -> Date {
        Date {
            year: self.year,
            month: self.month,
            day: 1,
        }
    }

    /// The month `by` months later; `None` outside the calendar.
    pub fn step(self, by: i32) -> Option<Month> {
        let all = i32::from(self.year) * 12 + i32::from(self.month) - 1 + by;
        let next = Month {
            year: u16::try_from(all.div_euclid(12)).ok()?,
            month: (all.rem_euclid(12) + 1) as u8,
        };
        day_of(next.first()).map(|_| next)
    }

    /// The six weeks of its grid, for weeks that begin on `start`.
    pub fn grid(self, start: WeekStart) -> Vec<Date> {
        let back = week_of(self.first(), start).unwrap_or(0) as i64;
        (0..GRID as i64)
            .filter_map(|i| shift(self.first(), i - back))
            .collect()
    }

    /// `Januar 2026`.
    pub fn title(self, tr: &Translator) -> String {
        let name = month_name(self.month, MonthNames::default(), tr);
        let year = self.year.to_string();
        tr.t_args(
            "calendar.month",
            &[("month", Arg::Str(&name)), ("year", Arg::Str(&year))],
        )
    }

    /// The Hijri month around its middle.
    pub fn hijri(self, tr: &Translator) -> String {
        let middle = Date {
            day: 15,
            ..self.first()
        };
        let Some(Ok(h)) = day(middle).map(Day::to_hijri) else {
            return String::new();
        };
        let (name, year) = (hijri_month_name(h.month(), tr), h.year().to_string());
        tr.t_args(
            "calendar.hijri",
            &[("month", Arg::Str(&name)), ("year", Arg::Str(&year))],
        )
    }
}

/// `Dienstag, 5. Januar 2026`.
pub fn long(date: Date, tr: &Translator) -> String {
    day(date).map_or(String::new(), |d| {
        format_date_with_weekday(d, MonthNames::default(), tr)
    })
}

/// `Dienstag, 5. Januar`: with the year only where it is not the one of `today` (board
/// *Calendar*).
pub fn near(date: Date, today: Date, tr: &Translator) -> String {
    let Some(d) = day(date).filter(|_| date.year == today.year) else {
        return long(date, tr);
    };
    let weekday = weekday_name(d.weekday(), tr);
    let month = month_name(d.month(), MonthNames::default(), tr);
    let args = [
        ("weekday", Arg::Str(&weekday)),
        ("day", Arg::Int(d.day().into())),
        ("month", Arg::Str(&month)),
    ];
    tr.t_args("calendar.near", &args)
}

/// The heading above the events of `date`: today and tomorrow by name.
pub fn heading(date: Date, today: Date, tr: &Translator) -> String {
    let near = near(date, today, tr);
    let key = match date {
        d if d == today => "calendar.today_is",
        d if Some(d) == shift(today, 1) => "calendar.tomorrow_is",
        _ => return near,
    };
    tr.t_args(key, &[("date", Arg::Str(&near))])
}

/// `10:30`.
pub use ultar_i18n::session::clock as time;

/// When `o` takes place, for the list of `date`: `10:00–11:30`, `ganztägig`, `bis 09:00` for
/// the last day of one that began before.
pub fn when(o: &Occurrence, date: Date, tr: &Translator) -> String {
    if o.all_day {
        return tr.t("calendar.all_day").into_owned();
    }
    let end = u32::from(o.start_minute) + o.duration_minutes;
    let last = ultar_ical::later(o.date, end / DAY).unwrap_or(o.date);
    let until = time((end % DAY) as u16, tr);
    let from = time(o.start_minute, tr);
    let args = [("from", Arg::Str(&from)), ("to", Arg::Str(&until))];
    match (o.date == date, last == date || end == DAY) {
        (true, _) if o.duration_minutes == 0 => from,
        (true, true) => tr.t_args("calendar.from_to", &args),
        (true, false) => tr.t_args("calendar.from", &args),
        (false, true) => tr.t_args("calendar.until", &args),
        (false, false) => tr.t("calendar.all_day").into_owned(),
    }
}

/// Whether `o` takes place on `date`.
pub fn is_on(o: &Occurrence, date: Date) -> bool {
    let minutes = u32::from(o.start_minute) + o.duration_minutes;
    let more = minutes.saturating_sub(1) / DAY;
    o.date <= date && ultar_ical::later(o.date, more).is_some_and(|last| date <= last)
}
