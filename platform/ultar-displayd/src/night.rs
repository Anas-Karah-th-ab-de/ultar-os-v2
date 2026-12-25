//! The night light (`display.night_light.*`): warmer colours by the person's plan – from sunset to
//! sunrise, between two times, or always. It comes and goes over half an hour, one small step a
//! minute; outside of that half hour nothing wakes up for it.

use crate::sun::{self, Day};
use ultar_bus::messages::settings::SettingValue;

/// Setting: the time zone (when it is evening).
pub const ZONE: &str = "datetime.timezone.name";
/// The settings start with this.
pub const PREFIX: &str = "display.night_light.";
/// Seconds it takes to come and to go.
const SLOWLY: i64 = 30 * 60;
/// Colour temperature of a display without it.
const DAY_KELVIN: u16 = 6500;
const DAY_S: i64 = 86_400;

/// When it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    /// From sunset to sunrise.
    Sun,
    /// Between the two times.
    Custom,
    /// All day.
    Always,
}

/// The person's settings (defaults: those of the schema).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Night {
    enabled: bool,
    schedule: Schedule,
    /// Minutes after midnight.
    times: (i64, i64),
    kelvin: u16,
    zone: String,
}

impl Default for Night {
    fn default() -> Self {
        Night {
            enabled: false,
            schedule: Schedule::Sun,
            times: (20 * 60, 6 * 60),
            kelvin: 4000,
            zone: ultar_i18n::tz::DEFAULT.to_owned(),
        }
    }
}

/// `HH:MM` as minutes after midnight.
fn minutes(text: &str) -> Option<i64> {
    let (h, m) = text.split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

impl Night {
    /// Takes a setting; values that make no sense change nothing.
    pub fn take(&mut self, key: &str, value: &SettingValue) {
        let name = key.strip_prefix(PREFIX);
        match (name.unwrap_or(key), value) {
            ("enabled", SettingValue::Flag(on)) => self.enabled = *on,
            ("schedule", SettingValue::Text(t)) => {
                self.schedule = match t.as_str() {
                    "custom" => Schedule::Custom,
                    "always" => Schedule::Always,
                    _ => Schedule::Sun,
                }
            }
            ("start", SettingValue::Text(t)) => self.times.0 = minutes(t).unwrap_or(self.times.0),
            ("end", SettingValue::Text(t)) => self.times.1 = minutes(t).unwrap_or(self.times.1),
            ("temperature", SettingValue::Integer(k)) => {
                self.kelvin = u16::try_from(*k).unwrap_or(DAY_KELVIN)
            }
            (ZONE, SettingValue::Text(t)) => self.zone = t.clone(),
            _ => {}
        }
    }

    /// The colour temperature at `now` (seconds since 1970), and in how many seconds to look
    /// again (`None`: nothing changes by itself).
    pub fn at(&self, now: i64) -> (u16, Option<u64>) {
        if !self.enabled || self.kelvin >= DAY_KELVIN {
            return (DAY_KELVIN, None);
        }
        if self.schedule == Schedule::Always {
            return (self.kelvin, None);
        }
        let mut next = DAY_S;
        let today = (now + self.offset(now)).div_euclid(DAY_S);
        // (a night belongs to the day it begins on)
        for of in today - 1..=today + 1 {
            let (from, to) = self.night(of);
            if (from..to).contains(&now) {
                let part = (now - from).min(to - now).min(SLOWLY);
                let wait = if part < SLOWLY { 60 } else { to - SLOWLY - now };
                return (self.kelvin_at(part), Some(wait.max(60) as u64));
            }
            if from > now {
                next = next.min(from - now);
            }
        }
        (DAY_KELVIN, Some(next.max(1) as u64))
    }

    /// `part` of [`SLOWLY`] on the way from daylight, in steps the eye takes for equal (they are
    /// equal in 1/K).
    fn kelvin_at(&self, part: i64) -> u16 {
        let (day, night) = (1.0 / f64::from(DAY_KELVIN), 1.0 / f64::from(self.kelvin));
        let now = day + (night - day) * part as f64 / SLOWLY as f64;
        (1.0 / now).round() as u16
    }

    fn offset(&self, unix: i64) -> i64 {
        i64::from(ultar_i18n::tz::offset(&self.zone, unix))
    }

    /// The night that begins on day `of` of the zone's calendar: from, to (seconds since 1970).
    fn night(&self, of: i64) -> (i64, i64) {
        let place = sun::place(&self.zone).filter(|_| self.schedule == Schedule::Sun);
        if let Some(place) = place {
            let noon = |day: i64| day * DAY_S + DAY_S / 2 - (place.1 * 240.0) as i64;
            return match (sun::day(of, place), sun::day(of + 1, place)) {
                (Day::Light, _) => (noon(of), noon(of)),
                (Day::Rises { set, .. }, Day::Rises { rise, .. }) => (set, rise),
                (Day::Rises { set, .. }, _) => (set, noon(of + 1)),
                (Day::Dark, Day::Rises { rise, .. }) => (noon(of), rise),
                (Day::Dark, _) => (noon(of), noon(of + 1)),
            };
        }
        // two times on the clock of the zone (summer time moves them with the clock)
        let clock = |day: i64, minutes: i64| {
            let local = day * DAY_S + minutes * 60;
            local - self.offset(local - self.offset(local))
        };
        let (start, end) = self.times;
        let next = i64::from(end <= start);
        (clock(of, start), clock(of + next, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> SettingValue {
        SettingValue::Text(t.to_owned())
    }

    fn night(schedule: &str, zone: &str) -> Night {
        let mut n = Night::default();
        n.take("display.night_light.enabled", &SettingValue::Flag(true));
        n.take("display.night_light.schedule", &text(schedule));
        n.take(ZONE, &text(zone));
        n
    }

    /// A moment of 21.6.2026 (UTC).
    fn june(hour: i64, minute: i64) -> i64 {
        20_625 * DAY_S + hour * 3600 + minute * 60
    }

    #[test]
    fn off_until_switched_on_and_always_when_so_planned() {
        let mut n = Night::default();
        assert_eq!(n.at(june(23, 0)), (6500, None));
        n.take("display.night_light.enabled", &SettingValue::Flag(true));
        n.take("display.night_light.schedule", &text("always"));
        assert_eq!(n.at(june(12, 0)), (4000, None));
        let warm = SettingValue::Integer(2700);
        n.take("display.night_light.temperature", &warm);
        assert_eq!(n.at(june(12, 0)), (2700, None));
        n.take(
            "display.night_light.temperature",
            &SettingValue::Integer(6500),
        );
        assert_eq!(n.at(june(12, 0)), (6500, None));
    }

    #[test]
    fn it_follows_the_sun_of_the_time_zone() {
        // Berlin: sunset 19:33, sunrise 2:43 UTC
        let n = night("sunset_to_sunrise", "Europe/Berlin");
        let (kelvin, wait) = n.at(june(12, 0));
        assert_eq!(kelvin, 6500);
        let wait = wait.unwrap() as i64;
        assert!((june(12, 0) + wait - june(19, 33)).abs() < 180, "{wait}");
        // it comes slowly: a step a minute
        let (first, wait) = n.at(june(19, 38));
        let (later, _) = n.at(june(19, 53));
        assert!(
            6500 > first && first > later && later > 4000,
            "{first} {later}"
        );
        assert_eq!(wait, Some(60));
        let (full, wait) = n.at(june(22, 0));
        assert_eq!(full, 4000);
        // half an hour before sunrise it begins to go
        let going = june(22, 0) + wait.unwrap() as i64;
        assert!((going - (june(26, 43) - SLOWLY)).abs() < 180, "{going}");
        assert!((4000..6500).contains(&n.at(going + 600).0));
        assert_eq!(n.at(june(27, 0)).0, 6500);
        // the night that began yesterday
        assert_eq!(n.at(june(1, 0)).0, 4000);
    }

    #[test]
    fn two_times_hold_on_the_clock_of_the_zone_also_over_midnight() {
        let mut n = night("custom", "Asia/Damascus");
        n.take("display.night_light.start", &text("22:00"));
        n.take("display.night_light.end", &text("07:30"));
        // 22:00 in Damascus is 19:00 UTC
        assert_eq!(n.at(june(18, 59)), (6500, Some(60)));
        assert!(n.at(june(19, 10)).0 < 6500);
        assert_eq!(n.at(june(20, 0)).0, 4000);
        assert_eq!(n.at(june(3, 0)).0, 4000, "7:30 is 4:30 UTC");
        assert_eq!(n.at(june(4, 31)).0, 6500);
        // the same day, and a time that is none
        n.take("display.night_light.start", &text("13:00"));
        n.take("display.night_light.end", &text("15:00"));
        n.take("display.night_light.end", &text("25:00"));
        assert_eq!(n.at(june(11, 0)).0, 4000);
        assert_eq!(n.at(june(20, 0)).0, 6500);
    }

    #[test]
    fn a_zone_without_a_known_place_takes_the_two_times() {
        let n = night("sunset_to_sunrise", "Etc/UTC");
        assert_eq!(n.at(june(19, 0)).0, 6500);
        assert_eq!(n.at(june(21, 0)).0, 4000);
    }

    /// Whatever the plan: the light changes in small steps, and the look-again times lead
    /// through a whole day without missing a change.
    #[test]
    fn a_day_goes_by_without_a_jump() {
        for zone in [
            "Asia/Damascus",
            "Europe/Berlin",
            "Australia/Sydney",
            "Etc/UTC",
        ] {
            let n = night("sunset_to_sunrise", zone);
            let (mut now, end) = (june(0, 0), june(48, 0));
            let (mut before, mut looks) = (n.at(now).0, 0);
            while now < end {
                let (kelvin, wait) = n.at(now);
                assert!(kelvin.abs_diff(before) <= 260, "{zone}: {before} {kelvin}");
                before = kelvin;
                looks += 1;
                now += wait.unwrap() as i64;
            }
            assert!(looks < 160, "{zone}: {looks} looks in two days");
        }
    }
}
