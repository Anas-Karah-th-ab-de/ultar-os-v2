//! The time zones a calendar file speaks of: by their name in the world, by the name another
//! system gives them ([`crate::windows`]), or by what the file's own `VTIMEZONE` says about the
//! clock there – then it is the zone of the world whose clock goes the same way.

use crate::date_of;
use crate::read::{param, Patience, Stamp};
use crate::rule::Rule;
use crate::windows;
use crate::zone::Zone;
use chrono::{Days, NaiveDate};
use icalendar::parser::{Component, Property};

/// What the rule of one change costs ([`Patience`]): two years are looked through six times.
const COST: u64 = 2_000;

/// The zones of one calendar file.
pub(crate) struct Zones {
    /// Where the person is: for what cannot be found out.
    pub(crate) here: Zone,
    known: Vec<(String, Zone)>,
}

/// One change of the clock: from when on, and what it is set to.
struct Change {
    first: NaiveDate,
    minute: u16,
    /// Seconds east of UTC before and after.
    from: i64,
    to: i64,
    rule: Option<Rule>,
    more: Vec<NaiveDate>,
}

/// Seconds of `+0130`, `-0500` or `+013000`.
fn seconds(text: &str) -> Option<i64> {
    let text = text.trim();
    let sign = match text.get(..1)? {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let part = |a: usize| text.get(a..a + 2)?.parse::<u8>().ok().map(i64::from);
    let (hours, minutes) = (part(1)?, part(3)?);
    let all = hours * 3600 + minutes * 60 + part(5).unwrap_or(0);
    (all < 86_400).then_some(sign * all)
}

impl Change {
    fn of(c: &Component<'_>, patience: &Patience) -> Option<Change> {
        let value = |name: &str| {
            let p = c.properties.iter().find(|p| p.name.as_str() == name);
            p.map(|p| p.val.as_str())
        };
        // Windows lets its rules begin in 1601; only their days matter
        let first = value("DTSTART")?.trim();
        let year = first.get(..4)?.max("1970");
        let first = Stamp::parse(&format!("{year}{}", &first[4..]), None)?;
        let kept = |rule: &str| {
            let ends = |p: &&str| p.starts_with("UNTIL=") || p.starts_with("COUNT=");
            let parts = rule.split(';').filter(|p| !ends(p));
            parts.collect::<Vec<_>>().join(";")
        };
        let rule = value("RRULE").and_then(|r| Rule::parse(&kept(r), date_of(first.day)?));
        let rule = rule.filter(|r| patience.comes(r) && patience.spend(COST));
        let dates = |p: &&Property<'_>| p.name.as_str() == "RDATE" && param(p, "VALUE").is_none();
        let more = c
            .properties
            .iter()
            .filter(dates)
            .flat_map(|p| p.val.as_str().split(','));
        Some(Change {
            first: first.day,
            minute: first.minute.unwrap_or(0),
            from: seconds(value("TZOFFSETFROM")?)?,
            to: seconds(value("TZOFFSETTO")?)?,
            rule,
            more: more
                .take(200)
                .filter_map(|d| Stamp::parse(d, None))
                .map(|s| s.day)
                .collect(),
        })
    }

    /// The last time at or before `unix` this change came, in seconds since 1970.
    fn last(&self, unix: i64) -> Option<i64> {
        let day = Zone::UTC.wall(unix).0.checked_add_days(Days::new(1))?;
        let mut days = vec![self.first];
        days.extend(self.more.iter().copied());
        if let Some(rule) = &self.rule {
            days.extend(rule.days(day.checked_sub_days(Days::new(800))?, day));
        }
        let at = days
            .iter()
            .map(|d| Zone::UTC.unix(*d, self.minute) - self.from);
        at.filter(|t| *t <= unix).max()
    }
}

/// Seconds east of UTC at `unix` by the changes of a file.
fn offset(changes: &[Change], unix: i64) -> Option<i64> {
    let last = changes
        .iter()
        .filter_map(|c| Some((c.last(unix)?, c.to)))
        .max();
    last.map(|(_, to)| to)
        .or_else(|| changes.first().map(|c| c.from))
}

/// The zone of the world whose clock went like `changes` say in 2026; `here` if it is one.
fn alike(changes: &[Change], here: Zone) -> Option<Zone> {
    // 6 January, 15 March, 6 April, 6 July, 4 and 24 October 2026
    const DAYS: [i64; 6] = [
        1_767_700_000,
        1_773_600_000,
        1_775_500_000,
        1_783_300_000,
        1_791_100_000,
        1_792_800_000,
    ];
    let wanted: Vec<_> = DAYS
        .iter()
        .map(|t| offset(changes, *t))
        .collect::<Option<_>>()?;
    let same = |z: &Zone| DAYS.iter().zip(&wanted).all(|(t, o)| z.offset(*t) == *o);
    let world = chrono_tz::TZ_VARIANTS.iter().map(|tz| Zone(*tz));
    std::iter::once(here)
        .chain(windows::all())
        .chain(world)
        .find(same)
}

impl Zones {
    /// The zones `calendar` defines, for somebody in `here`.
    pub(crate) fn of(calendar: &Component<'_>, here: Zone, patience: &Patience) -> Zones {
        let defined = calendar.components.iter().filter(|c| c.name == "VTIMEZONE");
        let known = defined.take(64).filter_map(|c| {
            let value = |name: &str| {
                let p = c.properties.iter().find(|p| p.name.as_str() == name);
                p.map(|p| p.val.as_str().trim_matches('"').to_owned())
            };
            let name = value("TZID")?;
            let by_name = windows::zone(&name);
            let by_name = by_name.or_else(|| windows::zone(&value("X-LIC-LOCATION")?));
            let zone = by_name.or_else(|| {
                let changes = c.components.iter();
                let changes = changes.filter_map(|c| Change::of(c, patience));
                alike(&changes.collect::<Vec<_>>(), here)
            })?;
            Some((name, zone))
        });
        Zones {
            here,
            known: known.collect(),
        }
    }

    /// The zone the file calls `name`.
    pub(crate) fn zone(&self, name: &str) -> Zone {
        let defined = self.known.iter().find(|(n, _)| n == name).map(|(_, z)| *z);
        defined.or_else(|| windows::zone(name)).unwrap_or(self.here)
    }
}
