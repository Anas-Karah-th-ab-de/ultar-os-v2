//! The moment, as the window counts it.

use ultar_bus::messages::calendar::Date;
use ultar_ical::zone::Zone;

/// The moment, as the window counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    /// Today, where the person is.
    pub today: Date,
    /// Minutes after midnight.
    pub minute: u16,
    /// Seconds since 1970.
    pub unix: i64,
}

impl Now {
    /// `unix` seconds since 1970 for somebody in `here`.
    pub fn at(unix: i64, here: Zone) -> Now {
        let (day, minute) = here.wall(unix);
        Now {
            today: ultar_ical::date_of(day).unwrap_or_default(),
            minute,
            unix,
        }
    }
}
