//! The time shown by the bar and the lock screen: an injectable clock, the bar's two lines,
//! the lock screen's date with its Hijri date. Digits are always 0–9 (DESKTOP-SPEC §3).

use ultar_i18n::calendar::{Date, Weekday};
use ultar_i18n::datefmt::{self, ClockStyle, MonthNames};
use ultar_i18n::session::reading;
use ultar_i18n::{Arg, Translator};

/// Wall-clock time: milliseconds since the epoch and the zone's offset.
pub trait Clock: Send + Sync {
    /// Now, in milliseconds since the epoch.
    fn now_ms(&self) -> u64;
    /// Offset of the local time zone in seconds.
    fn offset_s(&self) -> i32 {
        0
    }
}

/// The system clock (UTC until the time zone setting is wired: `datetime.timezone.name`).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock {
    /// Offset of the local zone in seconds.
    pub offset_s: i32,
}

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    }

    fn offset_s(&self) -> i32 {
        self.offset_s
    }
}

/// A moment in local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    /// The date.
    pub date: Date,
    /// Hour 0–23.
    pub hour: u8,
    /// Minute 0–59.
    pub minute: u8,
    /// Second 0–59.
    pub second: u8,
}

impl LocalTime {
    /// The local time of `unix_ms` at `offset_s`; `None` outside the calendar's range.
    pub fn at(unix_ms: u64, offset_s: i32) -> Option<LocalTime> {
        let secs = i64::try_from(unix_ms / 1000).ok()?;
        let date = Date::from_unix_seconds(secs, offset_s).ok()?;
        let local = secs.checked_add(i64::from(offset_s))?.rem_euclid(86_400);
        Some(LocalTime {
            date,
            hour: (local / 3600) as u8,
            minute: ((local % 3600) / 60) as u8,
            second: (local % 60) as u8,
        })
    }

    /// Milliseconds until the minute changes (when the bar repaints its clock).
    pub fn ms_to_next_minute(unix_ms: u64) -> u64 {
        60_000 - unix_ms % 60_000
    }
}

/// The short name of a month in the bar: `Nov.`, `تشرين الثاني`. The other Arabic names
/// (`region.month_names`) are short themselves.
fn short_month(month: u8, tr: &Translator) -> String {
    let other = tr.lang().is_arabic_script() && reading().months == MonthNames::Alternative;
    let key = match other {
        true => format!("cal.month.alt.{month}"),
        false => format!("desk.month.bar.{month}"),
    };
    tr.t(&key).into_owned()
}

fn weekday_key(kind: &str, day: Weekday) -> String {
    format!("desk.weekday.{kind}.{}", day.id())
}

/// The bar's two lines: the time and the short date (boards: `16:52` / `الأحد 22 تشرين
/// الثاني`, `Sun 22 Nov`).
pub fn bar_lines(t: LocalTime, style: ClockStyle, tr: &Translator) -> (String, String) {
    let time = datefmt::format_time(t.hour, t.minute, style, tr);
    let weekday = tr.t(&weekday_key("bar", t.date.weekday())).into_owned();
    let month = short_month(t.date.month(), tr);
    let day = i64::from(t.date.day());
    let date = tr.t_args(
        "desk.bar.date",
        &[
            ("weekday", Arg::Str(&weekday)),
            ("day", Arg::Int(day)),
            ("month", Arg::Str(&month)),
        ],
    );
    (time, date)
}

/// The bar's two lines as the person set them (`datetime.clock_format`, `bar.clock.*`):
/// the time (with seconds when wanted), the date line with or without the weekday, the
/// Hijri date after it; an empty second line when neither date nor weekday is wanted.
pub fn bar_lines_with(
    t: LocalTime,
    clock: crate::model::prefs::ClockPrefs,
    tr: &Translator,
) -> (String, String) {
    let (time, full) = bar_lines(t, clock.style, tr);
    let time = if clock.seconds {
        time_with_seconds(t, clock.style, tr)
    } else {
        time
    };
    let weekday = tr.t(&weekday_key("bar", t.date.weekday())).into_owned();
    let mut date = match (clock.date, clock.weekday) {
        (true, true) => full,
        (true, false) => {
            let month = short_month(t.date.month(), tr);
            let line = tr.t_args(
                "desk.bar.date",
                &[
                    ("weekday", Arg::Str("")),
                    ("day", Arg::Int(i64::from(t.date.day()))),
                    ("month", Arg::Str(&month)),
                ],
            );
            line.split_whitespace().collect::<Vec<_>>().join(" ")
        }
        (false, true) => weekday,
        (false, false) => String::new(),
    };
    if clock.hijri {
        let hijri = hijri_line(t.date, tr);
        if !hijri.is_empty() {
            date = if date.is_empty() {
                hijri
            } else {
                format!("{date} · {hijri}")
            };
        }
    }
    (time, date)
}

/// `16:52:07` or `4:52:07 م`.
fn time_with_seconds(t: LocalTime, style: ClockStyle, tr: &Translator) -> String {
    match style {
        ClockStyle::H24 => format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second),
        ClockStyle::H12 => {
            let shown = match t.hour % 12 {
                0 => 12,
                other => other,
            };
            let time = format!("{shown}:{:02}:{:02}", t.minute, t.second);
            let period = tr.t(if t.hour < 12 {
                "cal.time.am"
            } else {
                "cal.time.pm"
            });
            tr.t_args(
                "cal.format.time12",
                &[("time", Arg::Str(&time)), ("period", Arg::Str(&period))],
            )
        }
    }
}

/// The lock screen's date line and Hijri line (board Lock: `الأحد 22 تشرين الثاني 2026`,
/// `21 جمادى الآخرة 1448`).
pub fn lock_lines(t: LocalTime, tr: &Translator) -> (String, String) {
    let weekday = datefmt::weekday_name(t.date.weekday(), tr);
    let month = datefmt::month_name(t.date.month(), MonthNames::default(), tr);
    let date = tr.t_args(
        "lock.date",
        &[
            ("weekday", Arg::Str(&weekday)),
            ("day", Arg::Int(i64::from(t.date.day()))),
            ("month", Arg::Str(&month)),
            ("year", Arg::Int(i64::from(t.date.year()))),
        ],
    );
    (date, hijri_line(t.date, tr))
}

/// `21 جمادى الآخرة 1448` (empty outside the Hijri calendar's range, and for a person who
/// reads the Gregorian one only, `region.calendar`).
pub fn hijri_line(date: Date, tr: &Translator) -> String {
    let Some(Ok(h)) = reading().hijri.then(|| date.to_hijri()) else {
        return String::new();
    };
    let month = datefmt::hijri_month_name(h.month(), tr);
    tr.t_args(
        "desk.hijri",
        &[
            ("day", Arg::Int(i64::from(h.day()))),
            ("month", Arg::Str(&month)),
            ("year", Arg::Int(i64::from(h.year()))),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    /// 22 November 2026, 16:52 UTC (a Sunday).
    pub const BOARD_TIME_MS: u64 = 1_795_366_320_000;

    #[test]
    fn the_bar_clock_follows_the_settings() {
        use crate::model::prefs::ClockPrefs;
        let tr = crate::i18n::translator(Lang::En).expect("catalogs");
        let t = LocalTime::at(BOARD_TIME_MS + 7_000, 0).unwrap();
        let standard = bar_lines_with(t, ClockPrefs::default(), &tr);
        assert_eq!(standard, bar_lines(t, ClockStyle::H24, &tr));
        let mut c = ClockPrefs {
            seconds: true,
            style: ClockStyle::H12,
            ..ClockPrefs::default()
        };
        let (time, _) = bar_lines_with(t, c, &tr);
        assert!(time.starts_with("4:52:07"), "{time}");
        c.weekday = false;
        let (_, date) = bar_lines_with(t, c, &tr);
        assert!(date.starts_with("22"), "{date}");
        c.date = false;
        c.hijri = true;
        let (_, date) = bar_lines_with(t, c, &tr);
        assert!(date.contains("1448"), "{date}");
        c.hijri = false;
        assert_eq!(bar_lines_with(t, c, &tr).1, "");
    }

    #[test]
    fn the_board_moment_formats_like_the_boards() {
        let t = LocalTime::at(BOARD_TIME_MS, 0).unwrap();
        assert_eq!(
            (t.date.year(), t.date.month(), t.date.day()),
            (2026, 11, 22)
        );
        assert_eq!((t.hour, t.minute), (16, 52));
        let ar = crate::i18n::translator(Lang::Ar).unwrap();
        let (time, date) = bar_lines(t, ClockStyle::H24, &ar);
        assert_eq!(time, "16:52");
        assert_eq!(date, "الأحد 22 تشرين الثاني");
        let en = crate::i18n::translator(Lang::En).unwrap();
        assert_eq!(bar_lines(t, ClockStyle::H24, &en).1, "Sun 22 Nov");
        let (long, hijri) = lock_lines(t, &ar);
        assert_eq!(long, "الأحد 22 تشرين الثاني 2026");
        assert!(
            hijri.contains("جمادى الآخرة") && hijri.contains("1448"),
            "{hijri}"
        );
        assert_eq!(LocalTime::ms_to_next_minute(BOARD_TIME_MS), 60_000);
        assert_eq!(LocalTime::at(BOARD_TIME_MS, 3 * 3600).unwrap().hour, 19);
        assert!(SystemClock::default().now_ms() > 0);
    }
}
