//! Days as a person types them into the form (`26.11.2026`), and what is being typed.

use crate::days;
use crate::sheet::Pick;
use ultar_bus::messages::calendar::Date;
use ultar_i18n::datefmt::{format_date_ordered, DateOrder};
use ultar_i18n::Translator;

/// `text` with the digits of Arabic script as western ones.
pub(crate) fn western(text: &str) -> String {
    let digit = |c: char| match c {
        '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
        '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
        c => c,
    };
    text.trim().chars().map(digit).collect()
}

/// `date` as the form writes it, in the person's order: `26.11.2026`.
pub fn day_text(date: Date, order: DateOrder, tr: &Translator) -> String {
    days::day(date).map_or(String::new(), |d| format_date_ordered(d, order, tr))
}

/// The day a typed date names, in the person's order: `26.11.2026`, `26/11/26`, `26.11.` (the
/// next one from `today` on); the year stands first where it has four digits (`2026-11-26`).
/// `None`: it is none, or it is not typed to its end.
pub fn day_of_text(text: &str, order: DateOrder, today: Date) -> Option<Date> {
    let text = western(text);
    let parts: Vec<&str> = text
        .split(['.', '/', '-', '٫', '،', ' '])
        .filter(|p| !p.is_empty())
        .collect();
    let digits = |p: &&str| p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit());
    if !parts.iter().all(digits) {
        return None;
    }
    let number = |p: &str| p.parse::<u16>().ok();
    let short = |p: &str| number(p).filter(|_| p.len() <= 2);
    let year = |p: &str| match p.len() {
        2 => number(p).map(|y| 2000 + y),
        4 => number(p),
        _ => None,
    };
    let date = |year: u16, month: u16, day: u16| {
        let date = Date {
            year,
            month: u8::try_from(month).ok()?,
            day: u8::try_from(day).ok()?,
        };
        days::day(date).map(|_| date)
    };
    match parts[..] {
        [y, m, d] if order == DateOrder::Ymd || y.len() == 4 => {
            date(year(y)?, short(m)?, short(d)?)
        }
        [m, d, y] if order == DateOrder::Mdy => date(year(y)?, short(m)?, short(d)?),
        [d, m, y] => date(year(y)?, short(m)?, short(d)?),
        [a, b] => {
            let (day, month) = match order {
                DateOrder::Dmy => (short(a)?, short(b)?),
                DateOrder::Mdy | DateOrder::Ymd => (short(b)?, short(a)?),
            };
            let next = |year| date(year, month, day).filter(|d| *d >= today);
            // (the 29th of February comes within eight years)
            (today.year..=today.year.saturating_add(8)).find_map(next)
        }
        _ => None,
    }
}

/// What stands in the fields for the days while the person types: kept as typed, until it is
/// the day itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Typed([Option<String>; 3]);

impl Typed {
    /// What was typed for `pick`; `None`: its field shows the day.
    pub fn get(&self, pick: Pick) -> Option<&str> {
        self.0[pick as usize].as_deref()
    }

    /// The person typed `text` for `pick`.
    pub fn set(&mut self, pick: Pick, text: &str) {
        self.0[pick as usize] = Some(text.to_owned());
    }

    /// The day for `pick` was chosen elsewhere.
    pub fn clear(&mut self, pick: Pick) {
        self.0[pick as usize] = None;
    }

    /// The first field whose text is no day.
    pub fn wrong(&self, order: DateOrder, today: Date) -> Option<Pick> {
        let none = |p: &Pick| {
            self.get(*p)
                .is_some_and(|t| day_of_text(t, order, today).is_none())
        };
        Pick::ALL.into_iter().find(none)
    }

    /// The person went on to something else than `pick`: a text that is a day becomes the day
    /// as it is always written. `true`: there was one.
    pub fn settle(&mut self, pick: Option<Pick>, order: DateOrder, today: Date) -> bool {
        let before = self.clone();
        for other in Pick::ALL.into_iter().filter(|p| Some(*p) != pick) {
            let day = self.get(other).and_then(|t| day_of_text(t, order, today));
            if day.is_some() {
                self.clear(other);
            }
        }
        *self != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Date = Date {
        year: 2026,
        month: 12,
        day: 26,
    };

    fn named(text: &str, order: DateOrder) -> Option<(u16, u8, u8)> {
        day_of_text(text, order, TODAY).map(|d| (d.year, d.month, d.day))
    }

    #[test]
    fn a_date_is_read_in_the_persons_order() {
        let day = Some((2026, 11, 26));
        for text in [
            "26.11.2026",
            "26/11/2026",
            " 26-11-26 ",
            "٢٦/١١/٢٠٢٦",
            "۲۶.۱۱.۲۰۲۶",
        ] {
            assert_eq!(named(text, DateOrder::Dmy), day, "{text}");
        }
        assert_eq!(named("11/26/2026", DateOrder::Mdy), day);
        for order in DateOrder::ALL {
            assert_eq!(named("2026-11-26", order), day, "{order:?}");
        }
        assert_eq!(named("26-11-26", DateOrder::Ymd), Some((2026, 11, 26)));
        // without a year: the next one
        assert_eq!(named("26.12.", DateOrder::Dmy), Some((2026, 12, 26)));
        assert_eq!(named("3.1.", DateOrder::Dmy), Some((2027, 1, 3)));
        assert_eq!(named("1/3", DateOrder::Mdy), Some((2027, 1, 3)));
        assert_eq!(named("29.2.", DateOrder::Dmy), Some((2028, 2, 29)));
    }

    #[test]
    fn what_is_no_day_or_not_typed_to_its_end_is_none() {
        for text in [
            "",
            "26",
            "26.",
            "26.11.2",
            "26.11.202",
            "31.2.2027",
            "29.2.2027",
            "0.1.2027",
            "1.13.2027",
            "1.1.1.1",
            "morgen",
            "+1.1.2027",
            "1.1.20270",
            "001.1.2027",
        ] {
            assert_eq!(named(text, DateOrder::Dmy), None, "{text:?}");
        }
    }

    #[test]
    fn a_typed_day_stays_as_typed_until_the_person_goes_on() {
        let (order, mut typed) = (DateOrder::Dmy, Typed::default());
        typed.set(Pick::To, "3.1.");
        typed.set(Pick::Until, "3.");
        assert_eq!(
            (typed.get(Pick::From), typed.get(Pick::To)),
            (None, Some("3.1."))
        );
        assert_eq!(typed.wrong(order, TODAY), Some(Pick::Until));
        assert!(!typed.settle(Some(Pick::To), order, TODAY));
        assert_eq!(typed.get(Pick::To), Some("3.1."), "still being typed");
        assert!(typed.settle(None, order, TODAY));
        assert_eq!(
            (typed.get(Pick::To), typed.get(Pick::Until)),
            (None, Some("3."))
        );
        typed.clear(Pick::Until);
        assert_eq!(typed, Typed::default());
    }
}
