//! Repetition rules (the value of an RFC 5545 `RRULE`), worked out by the library `rrule`.
//!
//! A rule here repeats days: `YEARLY`, `MONTHLY`, `WEEKLY` or `DAILY`, without hours and without
//! `UNTIL` (the last day is a field of its own, so that a rule stays the same in every time
//! zone). The library walks a rule from its first day on; for a daily or weekly rule without a
//! count this module starts it shortly before the days asked for, so an old series costs no
//! more than a new one.

use crate::day_of;
use chrono::{DateTime, Days, NaiveDate, NaiveTime, TimeZone};
use rrule::{Frequency, RRule, Tz, Unvalidated};
use ultar_bus::messages::calendar::{Date, MAX_RULE};

/// Most occurrences of one series one question gives (a daily one over eleven years).
const MOST: u16 = 4096;
/// Most repetitions a rule may count.
const MAX_COUNT: u32 = 10_000;
/// Within so many days a rule has to give a day, else it is none.
const SOON: u64 = 12 * 366;

/// A repetition rule of an event that begins on a certain day.
#[derive(Debug, Clone)]
pub struct Rule {
    first: NaiveDate,
    rule: RRule<Unvalidated>,
}

/// Midnight of `day`. The library is given days without a zone.
fn at(day: NaiveDate) -> DateTime<Tz> {
    Tz::UTC.from_utc_datetime(&day.and_time(NaiveTime::MIN))
}

impl Rule {
    /// The rule `text` of an event that begins on `first`; `None` when it is not one: not
    /// readable, repeating within a day, with an end of its own, or naming days that never come.
    pub fn parse(text: &str, first: Date) -> Option<Rule> {
        let plain = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b"=;,+-".contains(&b);
        if text.is_empty() || text.len() > MAX_RULE || !text.bytes().all(plain) {
            return None;
        }
        let rule: RRule<Unvalidated> = text.parse().ok()?;
        let first = day_of(first)?;
        let of_days = !matches!(
            rule.get_freq(),
            Frequency::Hourly | Frequency::Minutely | Frequency::Secondly
        );
        let whole = rule.get_by_hour().is_empty()
            && rule.get_by_minute().is_empty()
            && rule.get_by_second().is_empty();
        let counted = rule
            .get_count()
            .is_none_or(|n| (1..=MAX_COUNT).contains(&n));
        let ends_here = rule.get_until().is_none() && rule.get_interval() > 0;
        if !(of_days && whole && counted && ends_here) {
            return None;
        }
        rule.clone().validate(at(first)).ok()?;
        Some(Rule { first, rule })
    }

    /// Whether the rule names any day in the coming years.
    pub fn comes(&self) -> bool {
        let soon = self.first.checked_add_days(Days::new(SOON));
        let some = soon.is_some_and(|to| !self.walk(self.first, to, 1).is_empty());
        some || self.rule.get_count() == Some(1)
    }

    /// The days of the series from `from` to `to`, in order. The first day always belongs to
    /// it, also when the rule names others.
    pub fn days(&self, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        let mut days = self.walk(from, to, MOST);
        if (from..=to).contains(&self.first) && days.first() != Some(&self.first) {
            days.insert(0, self.first);
        }
        days
    }

    fn walk(&self, from: NaiveDate, to: NaiveDate, most: u16) -> Vec<NaiveDate> {
        let start = self.near(from);
        if to < start {
            return Vec::new();
        }
        let Ok(set) = self.rule.clone().until(at(to)).build(at(start)) else {
            return Vec::new();
        };
        let result = set.after(at(from)).before(at(to)).all(most);
        result.dates.iter().map(DateTime::date_naive).collect()
    }

    /// A day the walk may start on without changing what comes from `from` on: the first one,
    /// or for a daily or weekly rule without a count one whole periods later.
    fn near(&self, from: NaiveDate) -> NaiveDate {
        let days = match self.rule.get_freq() {
            Frequency::Daily => 1,
            Frequency::Weekly => 7,
            _ => return self.first,
        };
        if self.rule.get_count().is_some() {
            return self.first;
        }
        let period = days * i64::from(self.rule.get_interval().max(1));
        let whole = (from - self.first).num_days() / period - 1;
        let skip = u64::try_from(whole * period).unwrap_or(0);
        self.first
            .checked_add_days(Days::new(skip))
            .unwrap_or(self.first)
    }
}
