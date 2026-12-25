//! When the sun sets and rises (`display.night_light.schedule` = `sunset_to_sunrise`). The place is
//! the city of the time zone – the setting `datetime.timezone.name` every device has –, not a
//! position of the device: nobody is asked for it and nothing is looked up. A city's distance
//! moves sunset by some minutes, which a light that comes slowly does not show.

/// The place of a time zone: degrees north, degrees east.
const PLACES: [(&str, f64, f64); 42] = [
    ("Africa/Algiers", 36.8, 3.1),
    ("Africa/Cairo", 30.0, 31.3),
    ("Africa/Casablanca", 33.6, -7.6),
    ("Africa/Johannesburg", -26.2, 28.0),
    ("Africa/Khartoum", 15.6, 32.5),
    ("Africa/Lagos", 6.5, 3.4),
    ("Africa/Nairobi", -1.3, 36.8),
    ("Africa/Tripoli", 32.9, 13.2),
    ("Africa/Tunis", 36.8, 10.2),
    ("America/Chicago", 41.9, -87.7),
    ("America/Denver", 39.7, -105.0),
    ("America/Los_Angeles", 34.1, -118.2),
    ("America/New_York", 40.7, -74.0),
    ("America/Sao_Paulo", -23.5, -46.6),
    ("America/Toronto", 43.7, -79.4),
    ("Asia/Amman", 31.9, 35.9),
    ("Asia/Baghdad", 33.3, 44.4),
    ("Asia/Bahrain", 26.2, 50.6),
    ("Asia/Beirut", 33.9, 35.5),
    ("Asia/Damascus", 33.5, 36.3),
    ("Asia/Dubai", 25.3, 55.3),
    ("Asia/Jakarta", -6.2, 106.8),
    ("Asia/Karachi", 24.9, 67.0),
    ("Asia/Kolkata", 22.6, 88.4),
    ("Asia/Kuwait", 29.4, 48.0),
    ("Asia/Muscat", 23.6, 58.4),
    ("Asia/Nicosia", 35.2, 33.4),
    ("Asia/Qatar", 25.3, 51.5),
    ("Asia/Riyadh", 24.6, 46.7),
    ("Asia/Shanghai", 31.2, 121.5),
    ("Asia/Tokyo", 35.7, 139.8),
    ("Australia/Sydney", -33.9, 151.2),
    ("Europe/Amsterdam", 52.4, 4.9),
    ("Europe/Berlin", 52.5, 13.4),
    ("Europe/Istanbul", 41.0, 29.0),
    ("Europe/London", 51.5, -0.1),
    ("Europe/Madrid", 40.4, -3.7),
    ("Europe/Moscow", 55.8, 37.6),
    ("Europe/Paris", 48.9, 2.3),
    ("Europe/Rome", 41.9, 12.5),
    ("Europe/Stockholm", 59.3, 18.1),
    ("Europe/Vienna", 48.2, 16.3),
];

/// The place of a time zone (degrees north, east); `None` for one that is not in the list.
pub fn place(zone: &str) -> Option<(f64, f64)> {
    let found = PLACES.iter().find(|(name, ..)| *name == zone)?;
    Some((found.1, found.2))
}

/// What the sun does on one day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Day {
    /// It rises and sets (seconds since 1970).
    Rises {
        /// Sunrise.
        rise: i64,
        /// Sunset.
        set: i64,
    },
    /// It stays up.
    Light,
    /// It does not come up.
    Dark,
}

/// Sunrise and sunset around the noon of day `day` (days since 1970, by the sun of the place).
/// The usual sunrise equation: right to about two minutes outside the polar circles.
pub fn day(day: i64, (north, east): (f64, f64)) -> Day {
    // days since noon of 1.1.2000, at the place's noon
    let noon = (day - 10_957) as f64 - east / 360.0;
    let turn = |degrees: f64| degrees.rem_euclid(360.0).to_radians();
    let anomaly = turn(357.5291 + 0.985_600_28 * noon);
    let centre =
        1.9148 * anomaly.sin() + 0.02 * (2.0 * anomaly).sin() + 0.0003 * (3.0 * anomaly).sin();
    let longitude = turn(anomaly.to_degrees() + centre + 180.0 + 102.9372);
    let highest = noon + 0.0053 * anomaly.sin() - 0.0069 * (2.0 * longitude).sin();
    let tilt = (longitude.sin() * 23.4397f64.to_radians().sin()).asin();
    let north = north.to_radians();
    // the upper edge of the sun, lifted by the air
    let low = (-0.833f64).to_radians().sin();
    let half = (low - north.sin() * tilt.sin()) / (north.cos() * tilt.cos());
    if half >= 1.0 {
        return Day::Dark;
    }
    if half <= -1.0 {
        return Day::Light;
    }
    let half = half.acos().to_degrees() / 360.0;
    let unix = |days: f64| ((days + 10_957.5) * 86_400.0).round() as i64;
    Day::Rises {
        rise: unix(highest - half),
        set: unix(highest + half),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `is` is within two minutes of `hour`:`minute` (UTC) of day `of`.
    fn near(is: i64, of: i64, hour: i64, minute: i64) -> bool {
        (is - (of * 86_400 + hour * 3600 + minute * 60)).abs() <= 150
    }

    /// Against the equations of NOAA's solar calculator (worked out apart from this code).
    #[test]
    fn known_days_of_known_cities() {
        for (zone, of, rise, set) in [
            ("Europe/Berlin", 20_625, (2, 43), (19, 33)),
            ("Europe/Berlin", 20_808, (7, 15), (14, 54)),
            ("Asia/Damascus", 20_533, (3, 37), (15, 47)),
            // (its day begins on the evening before, UTC)
            ("Australia/Sydney", 20_468, (-6, 59), (9, 9)),
        ] {
            let Day::Rises { rise: r, set: s } = day(of, place(zone).unwrap()) else {
                panic!("{zone}: rises")
            };
            assert!(near(r, of, rise.0, rise.1), "{zone}: rise {r}");
            assert!(near(s, of, set.0, set.1), "{zone}: set {s}");
        }
    }

    #[test]
    fn far_north_there_are_days_without() {
        let far = (70.0, 25.0);
        assert_eq!(day(20_625, far), Day::Light);
        assert_eq!(day(20_808, far), Day::Dark);
        assert_eq!(day(20_625, (-70.0, 25.0)), Day::Dark);
    }

    #[test]
    fn every_zone_with_a_known_offset_has_a_place() {
        for zone in ["Asia/Damascus", "Europe/Berlin", "Asia/Muscat"] {
            assert!(place(zone).is_some(), "{zone}");
        }
        assert!(PLACES.windows(2).all(|p| p[0].0 < p[1].0), "sorted");
        assert_eq!(place("Mars/Olympus"), None);
    }
}
