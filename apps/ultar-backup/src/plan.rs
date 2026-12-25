//! When the files are backed up by themselves: the person's settings (`backup.*`, Settings ›
//! Backup) and what follows from them. And the name the person gave this device.

use ultar_bus::messages::settings::SettingValue;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// How often.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Every {
    /// Every hour.
    Hour,
    /// Every day at a time.
    #[default]
    Day,
    /// Every seventh day at a time.
    Week,
    /// Only when the person says so.
    Never,
}

/// The settings the app follows; read by [`Plan::take`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// `backup.enabled`: by itself at all.
    pub on: bool,
    /// `backup.schedule`.
    pub every: Every,
    /// `backup.time` in minutes after midnight, for every day and every week.
    pub at: i64,
    /// `backup.keep_versions`: how many versions stay.
    pub keep: usize,
    /// `sharing.device_name`: what the person calls this device. It stands in its versions.
    pub called: String,
}

/// The settings of [`Plan`].
pub const KEYS: [&str; 5] = [
    "backup.enabled",
    "backup.schedule",
    "backup.time",
    "backup.keep_versions",
    "sharing.device_name",
];

impl Default for Plan {
    /// As the settings are delivered.
    fn default() -> Plan {
        Plan {
            on: false,
            every: Every::Day,
            at: 21 * 60,
            keep: 10,
            called: String::new(),
        }
    }
}

/// `21:05` in minutes after midnight.
fn minutes(text: &str) -> Option<i64> {
    let (h, m) = text.split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

impl Plan {
    /// Takes a setting; `true` when it is one of [`KEYS`] and changed something.
    pub fn take(&mut self, key: &str, value: &SettingValue) -> bool {
        let before = self.clone();
        match (key, value) {
            ("backup.enabled", SettingValue::Flag(on)) => self.on = *on,
            ("backup.schedule", SettingValue::Text(every)) => {
                self.every = match every.as_str() {
                    "hourly" => Every::Hour,
                    "weekly" => Every::Week,
                    "manual" => Every::Never,
                    _ => Every::Day,
                }
            }
            ("backup.time", SettingValue::Text(at)) => {
                self.at = minutes(at).unwrap_or(self.at);
            }
            ("backup.keep_versions", SettingValue::Integer(keep)) => {
                self.keep = usize::try_from(*keep).unwrap_or(1).max(1);
            }
            ("sharing.device_name", SettingValue::Text(name)) => self.called.clone_from(name),
            _ => {}
        }
        *self != before
    }

    /// The newest moment of the plan's time of day that is not after `t`; `zone` is what local
    /// time is ahead of UTC (seconds).
    fn slot(&self, t: i64, zone: i64) -> i64 {
        let at = self.at * MINUTE - zone;
        (t - at).div_euclid(DAY) * DAY + at
    }

    /// When the next version is due after the last one (`last`, Unix seconds): a moment that has
    /// passed means now. `None`: only when the person says so.
    pub fn due(&self, last: Option<i64>, now: i64, zone: i64) -> Option<i64> {
        if !self.on || self.every == Every::Never {
            return None;
        }
        // (a clock that was set back must not hold the backup up for years)
        let Some(last) = last.filter(|l| *l <= now + HOUR) else {
            return Some(now);
        };
        Some(match self.every {
            Every::Hour => last + HOUR,
            Every::Day => self.slot(last, zone) + DAY,
            Every::Week | Every::Never => self.slot(last, zone) + 7 * DAY,
        })
    }

    /// Whether the person should be told that the last version is too old.
    pub fn overdue(&self, last: Option<i64>, now: i64) -> bool {
        let patience = match self.every {
            _ if !self.on => return false,
            Every::Hour => DAY,
            Every::Day => 3 * DAY,
            Every::Week => 14 * DAY,
            Every::Never => return false,
        };
        last.is_some_and(|last| now - last > patience)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 25.12.2026 00:00 UTC.
    const MIDNIGHT: i64 = 1_798_156_800;

    fn plan(every: Every, at: &str) -> Plan {
        Plan {
            on: true,
            every,
            at: minutes(at).unwrap(),
            ..Plan::default()
        }
    }

    #[test]
    fn a_day_is_due_at_its_time_and_caught_up_when_it_was_missed() {
        let p = plan(Every::Day, "21:00");
        let nine = MIDNIGHT + 21 * HOUR;
        assert_eq!(p.due(Some(MIDNIGHT), MIDNIGHT, 0), Some(nine));
        assert_eq!(p.due(Some(nine), nine, 0), Some(nine + DAY), "done today");
        // made by hand in the afternoon: tonight's comes all the same
        assert_eq!(p.due(Some(nine - HOUR), nine, 0), Some(nine));
        // the device was off for a week: due since the first evening, so now
        let back = nine + 7 * DAY;
        assert!(p.due(Some(nine), back, 0).unwrap() < back);
        assert_eq!(p.due(None, back, 0), Some(back), "never yet: at once");
        // in Damascus (UTC+3) nine in the evening is 18:00 UTC
        let damascus = 3 * HOUR;
        assert_eq!(
            p.due(Some(MIDNIGHT), MIDNIGHT, damascus),
            Some(nine - damascus)
        );
        // just after midnight there it is still the day before in UTC
        let night = plan(Every::Day, "00:30");
        let due = night.due(Some(MIDNIGHT - 2 * HOUR), MIDNIGHT, damascus);
        assert_eq!(due, Some(MIDNIGHT + 21 * HOUR + 30 * MINUTE));
    }

    #[test]
    fn hours_weeks_and_never() {
        let hour = plan(Every::Hour, "21:00");
        assert_eq!(hour.due(Some(MIDNIGHT), MIDNIGHT, 0), Some(MIDNIGHT + HOUR));
        let week = plan(Every::Week, "21:00");
        let nine = MIDNIGHT + 21 * HOUR;
        assert_eq!(
            week.due(Some(nine + 60), nine + 60, 0),
            Some(nine + 7 * DAY)
        );
        let never = plan(Every::Never, "21:00");
        assert_eq!(never.due(None, nine, 0), None);
        let off = Plan { on: false, ..hour };
        assert_eq!(off.due(None, nine, 0), None);
        // a clock that ran ahead: made "next year", now is now
        let ahead = plan(Every::Day, "21:00").due(Some(nine + 400 * DAY), nine, 0);
        assert_eq!(ahead, Some(nine));
    }

    #[test]
    fn it_says_when_the_last_version_is_too_old() {
        let p = plan(Every::Day, "21:00");
        assert!(!p.overdue(Some(MIDNIGHT), MIDNIGHT + 3 * DAY));
        assert!(p.overdue(Some(MIDNIGHT), MIDNIGHT + 3 * DAY + 1));
        assert!(!plan(Every::Week, "21:00").overdue(Some(MIDNIGHT), MIDNIGHT + 10 * DAY));
        assert!(!plan(Every::Never, "21:00").overdue(Some(0), MIDNIGHT));
        assert!(!Plan { on: false, ..p }.overdue(Some(0), MIDNIGHT));
    }

    #[test]
    fn the_settings_are_taken_and_nonsense_is_not() {
        let mut p = Plan::default();
        let text = |t: &str| SettingValue::Text(t.to_owned());
        assert!(p.take("backup.enabled", &SettingValue::Flag(true)));
        assert!(p.take("backup.schedule", &text("weekly")));
        assert!(p.take("backup.time", &text("06:30")));
        assert!(p.take("backup.keep_versions", &SettingValue::Integer(3)));
        assert!(p.take("sharing.device_name", &text("laptop")));
        let wanted = Plan {
            on: true,
            every: Every::Week,
            at: 390,
            keep: 3,
            called: "laptop".into(),
        };
        assert_eq!(p, wanted);
        assert!(!p.take("backup.time", &text("25:00")));
        assert!(!p.take("backup.enabled", &text("yes")));
        assert!(!p.take("privacy.camera", &SettingValue::Flag(false)));
        assert_eq!(p, wanted);
    }
}
