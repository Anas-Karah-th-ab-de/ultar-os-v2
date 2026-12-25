//! Time zones: the wall time of a place and the instant it stands for.

use chrono::{DateTime, LocalResult, NaiveDate, NaiveTime, Offset, TimeDelta, TimeZone, Timelike};
use chrono_tz::Tz;

/// Seconds of a day.
const DAY_SECONDS: i64 = 86_400;

/// A time zone of the world by its IANA name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone(pub(crate) Tz);

impl Zone {
    /// Universal time.
    pub const UTC: Zone = Zone(Tz::UTC);

    /// The zone called `name` (`Europe/Berlin`); `None`: there is none.
    pub fn named(name: &str) -> Option<Zone> {
        name.parse::<Tz>().ok().map(Zone)
    }

    /// Its name.
    pub fn name(self) -> &'static str {
        self.0.name()
    }

    /// Seconds east of UTC at `unix` seconds.
    pub fn offset(self, unix: i64) -> i64 {
        let at = DateTime::from_timestamp(unix, 0).unwrap_or_default();
        let there = at.with_timezone(&self.0);
        there.offset().fix().local_minus_utc().into()
    }

    /// The instant at which it is `minute` minutes after midnight on `day` there, in seconds
    /// since 1970. A time that comes twice is the first one; one the clock jumps over is
    /// counted as if the clock had not been changed yet (RFC 5545, 3.3.5).
    pub fn unix(self, day: NaiveDate, minute: u16) -> i64 {
        let wall = day.and_time(NaiveTime::MIN) + TimeDelta::minutes(minute.into());
        match self.0.from_local_datetime(&wall) {
            LocalResult::Single(at) | LocalResult::Ambiguous(at, _) => at.timestamp(),
            LocalResult::None => {
                let as_utc = wall.and_utc().timestamp();
                as_utc - self.offset(as_utc - self.offset(as_utc) - DAY_SECONDS)
            }
        }
    }

    /// The day and the minutes after midnight there at `unix` seconds.
    pub fn wall(self, unix: i64) -> (NaiveDate, u16) {
        let at = DateTime::from_timestamp(unix, 0).unwrap_or_default();
        let there = at.with_timezone(&self.0).naive_local();
        (there.date(), (there.hour() * 60 + there.minute()) as u16)
    }
}
