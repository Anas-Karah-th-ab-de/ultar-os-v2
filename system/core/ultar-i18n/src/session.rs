//! How the person reads dates, times and numbers (`region.*`, `datetime.clock_format`). The app
//! launcher hands it to every app it starts in the environment; a program that follows the
//! settings itself (the shells, the lock screens, Settings) says each change with [`read_as`]. It
//! is kept per thread: a window belongs to one, and nothing has to be handed from function to
//! function just to write a month's name.
//!
//! What follows it by itself: the names of the months wherever a text asks for `cal.month.<n>`
//! ([`crate::Translator`]) and the separators of numbers ([`crate::numbers::separators`]). The
//! rest asks: [`clock`], [`date`] and [`moment`] write a time of day, a day and both, and
//! [`reading`] says the rest.

use std::cell::Cell;
use std::sync::OnceLock;

use crate::calendar::{Date, WeekStart};
use crate::datefmt::{format_date_ordered, format_time, ClockStyle, DateOrder, MonthNames};
use crate::lang::Lang;
use crate::numbers::Separators;
use crate::translator::Translator;
use crate::tz;

/// The signs in numbers (`region.format.numbers`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberSigns {
    /// Those of the language.
    #[default]
    Language,
    /// `1,234.5`.
    Point,
    /// `1.234,5`.
    Comma,
}

/// How the person reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// Which Arabic names the months have (`region.month_names`).
    pub months: MonthNames,
    /// The Hijri date stands beside the Gregorian one (`region.calendar`).
    pub hijri: bool,
    /// The signs in numbers (`region.format.numbers`).
    pub numbers: NumberSigns,
    /// The first day of the week (`region.first_weekday`; `None`: that of the language).
    pub week: Option<WeekStart>,
    /// 24 or 12 hours (`datetime.clock_format`).
    pub clock: ClockStyle,
    /// The order of day, month and year in a numeric date (`region.format.date`).
    pub date: DateOrder,
}

impl Default for Reading {
    /// The defaults of the settings' schema.
    fn default() -> Reading {
        Reading {
            months: MonthNames::Levantine,
            hijri: true,
            numbers: NumberSigns::Language,
            week: None,
            clock: ClockStyle::H24,
            date: DateOrder::Dmy,
        }
    }
}

/// Every setting with its environment variable; the words are the same in both.
const NAMES: [(&str, &str); 6] = [
    ("region.month_names", "ULTAR_MONTH_NAMES"),
    ("region.calendar", "ULTAR_CALENDAR"),
    ("region.format.numbers", "ULTAR_NUMBERS"),
    ("region.first_weekday", "ULTAR_FIRST_WEEKDAY"),
    ("datetime.clock_format", "ULTAR_CLOCK"),
    ("region.format.date", "ULTAR_DATE_ORDER"),
];

impl Reading {
    /// The settings it follows.
    pub const KEYS: [&'static str; 6] = [
        NAMES[0].0, NAMES[1].0, NAMES[2].0, NAMES[3].0, NAMES[4].0, NAMES[5].0,
    ];

    /// Takes the word of the setting `key`; one that is none of its words changes nothing.
    /// `false`: the setting is none of [`Reading::KEYS`].
    pub fn apply(&mut self, key: &str, word: &str) -> bool {
        match (key, word.trim()) {
            ("region.month_names", "levantine") => self.months = MonthNames::Levantine,
            ("region.month_names", "alternative") => self.months = MonthNames::Alternative,
            ("region.calendar", "gregorian") => self.hijri = false,
            ("region.calendar", "gregorian_hijri") => self.hijri = true,
            ("region.format.numbers", "language") => self.numbers = NumberSigns::Language,
            ("region.format.numbers", "point") => self.numbers = NumberSigns::Point,
            ("region.format.numbers", "comma") => self.numbers = NumberSigns::Comma,
            ("region.first_weekday", day) => self.week = WeekStart::parse(day).or(self.week),
            ("datetime.clock_format", "h24") => self.clock = ClockStyle::H24,
            ("datetime.clock_format", "h12") => self.clock = ClockStyle::H12,
            ("region.format.date", order) => {
                self.date = DateOrder::parse(order).unwrap_or(self.date);
            }
            (key, _) => return Reading::KEYS.contains(&key),
        }
        true
    }

    /// What an app is started with: variables and words, never a text somebody typed.
    pub fn env(&self) -> Vec<(&'static str, &'static str)> {
        let words = [
            Some(match self.months {
                MonthNames::Levantine => "levantine",
                MonthNames::Alternative => "alternative",
            }),
            Some(if self.hijri {
                "gregorian_hijri"
            } else {
                "gregorian"
            }),
            Some(match self.numbers {
                NumberSigns::Language => "language",
                NumberSigns::Point => "point",
                NumberSigns::Comma => "comma",
            }),
            self.week.map(|week| match week {
                WeekStart::Saturday => "saturday",
                WeekStart::Sunday => "sunday",
                WeekStart::Monday => "monday",
            }),
            Some(match self.clock {
                ClockStyle::H24 => "h24",
                ClockStyle::H12 => "h12",
            }),
            Some(self.date.id()),
        ];
        let named = NAMES.iter().zip(words);
        named
            .filter_map(|((_, name), word)| Some((*name, word?)))
            .collect()
    }

    /// What this program was started with.
    fn from_env() -> Reading {
        let mut reading = Reading::default();
        for (key, name) in NAMES {
            if let Ok(word) = std::env::var(name) {
                reading.apply(key, &word);
            }
        }
        reading
    }

    /// The first day of the week for somebody who reads `lang`.
    pub fn week_start(&self, lang: Lang) -> WeekStart {
        self.week.unwrap_or(WeekStart::default_for(lang))
    }
}

thread_local! {
    static SAID: Cell<Option<Reading>> = const { Cell::new(None) };
}

/// How the person reads: what this thread was told last, else what the program was started with.
pub fn reading() -> Reading {
    static STARTED: OnceLock<Reading> = OnceLock::new();
    let said = SAID.with(Cell::get);
    said.unwrap_or_else(|| *STARTED.get_or_init(Reading::from_env))
}

/// From now on this thread writes as `reading` says.
pub fn read_as(reading: Reading) {
    SAID.with(|said| said.set(Some(reading)));
}

/// The time of day `minute` (minutes after midnight) as the person reads it.
pub fn clock(minute: u16, translator: &Translator) -> String {
    let (hour, minute) = ((minute / 60) as u8, (minute % 60) as u8);
    format_time(hour, minute, reading().clock, translator)
}

/// The numeric date in the order the person reads it: `22/11/2026`.
pub fn date(date: Date, translator: &Translator) -> String {
    format_date_ordered(date, reading().date, translator)
}

/// Date and time of a moment (seconds since 1970) in the person's zone: `22/11/2026 16:52`;
/// empty outside the calendar's range.
pub fn moment(unix: i64, translator: &Translator) -> String {
    let offset = tz::session_offset(unix);
    let Ok(day) = Date::from_unix_seconds(unix, offset) else {
        return String::new();
    };
    let minute = (unix + i64::from(offset)).rem_euclid(86_400) / 60;
    format!(
        "{} {}",
        date(day, translator),
        clock(minute as u16, translator)
    )
}

/// The key of a time of day, for a text another program shows (a notification): its translator
/// gives the time as the person reads it.
pub fn clock_key(minute: u16) -> String {
    format!("cal.clock.{minute}")
}

/// The time of day the key names ([`clock_key`]).
pub(crate) fn clock_of(key: &str) -> Option<u16> {
    let minute = key.strip_prefix("cal.clock.")?;
    let digits = minute.bytes().all(|b| b.is_ascii_digit());
    minute.parse().ok().filter(|m| digits && *m < 1440)
}

/// The separators the person chose (`None`: those of the language).
pub(crate) fn separators() -> Option<Separators> {
    let (group, decimal) = match reading().numbers {
        NumberSigns::Language => return None,
        NumberSigns::Point => (',', '.'),
        NumberSigns::Comma => ('.', ','),
    };
    Some(Separators { group, decimal })
}

/// The key the month's name `key` (`cal.month.<n>`) has for this person, when it is another one.
pub(crate) fn month_key(key: &str) -> Option<String> {
    let month = key.strip_prefix("cal.month.")?;
    let number = !month.is_empty() && month.bytes().all(|b| b.is_ascii_digit());
    let other = number && reading().months == MonthNames::Alternative;
    other.then(|| format!("cal.month.alt.{month}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numbers::{format_fixed, format_int};

    #[test]
    fn every_word_goes_into_the_environment_and_comes_back() {
        let words = [
            ["alternative", "gregorian", "comma", "monday", "h12", "ymd"],
            [
                "levantine",
                "gregorian_hijri",
                "point",
                "sunday",
                "h24",
                "mdy",
            ],
        ];
        for words in words {
            let mut reading = Reading::default();
            for (key, word) in Reading::KEYS.into_iter().zip(words) {
                assert!(reading.apply(key, word));
            }
            let env = reading.env();
            assert_eq!(env.iter().map(|(_, w)| *w).collect::<Vec<_>>(), words);
            let mut again = Reading::default();
            for ((key, name), (named, word)) in NAMES.into_iter().zip(env) {
                assert_eq!(name, named);
                again.apply(key, word);
            }
            assert_eq!(again, reading);
        }
        // without a choice the week is that of the language, and nothing is said of it
        assert_eq!(Reading::default().env().len(), 5);
        assert_eq!(Reading::default().week_start(Lang::De), WeekStart::Monday);
    }

    #[test]
    fn anything_else_changes_nothing() {
        let mut reading = Reading::default();
        for key in Reading::KEYS {
            assert!(reading.apply(key, "x\nLD_PRELOAD=/x") && reading.apply(key, ""));
        }
        assert!(!reading.apply("region.language", "de"));
        assert_eq!(reading, Reading::default());
    }

    #[test]
    fn a_time_of_day_is_a_key_that_everybody_reads_their_way() {
        let (en, key) = (Translator::new(Lang::En), clock_key(16 * 60 + 30));
        assert_eq!(
            (en.t(&key), clock(5, &en)),
            ("16:30".into(), "00:05".to_owned())
        );
        read_as(Reading {
            clock: ClockStyle::H12,
            ..Reading::default()
        });
        assert!(en.t(&key).starts_with("4:30") && en.has(&key));
        for odd in [
            "cal.clock.",
            "cal.clock.1440",
            "cal.clock.-5",
            "cal.clock.+5",
            "cal.clock.x",
        ] {
            assert!(en.t(odd) == odd && !en.has(odd), "{odd}");
        }
    }

    #[test]
    fn a_moment_is_written_in_the_order_and_with_the_hours_of_the_person() {
        let de = Translator::new(Lang::De);
        let (unix, day) = (1_795_636_560, Date::new(2026, 11, 25).unwrap());
        assert_eq!(date(day, &de), "25.11.2026");
        assert!(moment(unix, &de).starts_with("2") && moment(i64::MAX, &de).is_empty());
        read_as(Reading {
            date: DateOrder::Ymd,
            clock: ClockStyle::H12,
            ..Reading::default()
        });
        assert_eq!(date(day, &de), "2026-11-25");
        assert!(moment(unix, &de).starts_with("2026-11-2"));
        assert!(moment(unix, &de).contains(":56 "), "{}", moment(unix, &de));
    }

    #[test]
    fn months_and_numbers_follow_what_the_thread_was_told() {
        let ar = Translator::new(Lang::Ar);
        let en = Translator::new(Lang::En);
        assert_eq!(
            (ar.t("cal.month.2"), en.t("cal.month.2")),
            ("شباط".into(), "February".into())
        );
        assert_eq!(format_fixed(12345, 1, Lang::Ar), "1,234.5");
        read_as(Reading {
            months: MonthNames::Alternative,
            numbers: NumberSigns::Comma,
            ..Reading::default()
        });
        assert_eq!(ar.t("cal.month.2"), "فبراير");
        assert_eq!(en.t("cal.month.2"), "February");
        assert_eq!(ar.t_args("cal.month.12", &[]), "ديسمبر");
        assert_eq!(ar.t("cal.month.alt.2"), "فبراير");
        assert_eq!(format_fixed(12345, 1, Lang::Ar), "1.234,5");
        assert_eq!(format_int(1_234_567, Lang::En), "1.234.567");
        // another thread is not asked
        let there = std::thread::spawn(reading).join().unwrap();
        assert_eq!(there, Reading::default());
    }
}
