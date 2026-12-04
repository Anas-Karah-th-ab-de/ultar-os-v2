//! The theme and what `auto` means: light during the day, dark in the evening and at night
//! (standard: light from 07:00 to 19:00 local time). The settings service decides with
//! [`resolve`] and announces the result; nobody else resolves `auto`.

/// A theme in effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    /// Dark ("Ultar Noir", the standard).
    #[default]
    Dark,
    /// Light.
    Light,
}

impl Theme {
    /// The word of the setting.
    pub const fn word(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
        }
    }

    /// The theme of a word (`None` for anything but `dark` and `light`).
    pub fn parse(word: &str) -> Option<Theme> {
        match word.trim() {
            "dark" => Some(Theme::Dark),
            "light" => Some(Theme::Light),
            _ => None,
        }
    }
}

/// The person's choice of theme ([`crate::keys::THEME`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Choice {
    /// Always dark (the standard).
    #[default]
    Dark,
    /// Always light.
    Light,
    /// Light by day, dark by night.
    Auto,
}

impl Choice {
    /// The choice of a word (`None` for an unknown word).
    pub fn parse(word: &str) -> Option<Choice> {
        match word.trim() {
            "dark" => Some(Choice::Dark),
            "light" => Some(Choice::Light),
            "auto" => Some(Choice::Auto),
            _ => None,
        }
    }
}

/// Minute of the day (local time) at which `auto` turns light.
pub const DAY_STARTS: u16 = 7 * 60;
/// Minute of the day (local time) at which `auto` turns dark.
pub const DAY_ENDS: u16 = 19 * 60;
/// Minutes in a day.
const DAY: i64 = 24 * 60;

/// The theme in effect for `choice` at `minute` of the local day (0–1439).
pub fn resolve(choice: Choice, minute: u16) -> Theme {
    match choice {
        Choice::Dark => Theme::Dark,
        Choice::Light => Theme::Light,
        Choice::Auto if (DAY_STARTS..DAY_ENDS).contains(&minute) => Theme::Light,
        Choice::Auto => Theme::Dark,
    }
}

/// The minute of the local day at `unix` seconds for a zone `offset_s` seconds east of UTC.
pub fn minute_of_day(unix: i64, offset_s: i32) -> u16 {
    let local = unix.saturating_add(i64::from(offset_s)).div_euclid(60);
    u16::try_from(local.rem_euclid(DAY)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_choices_ignore_the_time() {
        for minute in [0, DAY_STARTS, 12 * 60, DAY_ENDS, 1439] {
            assert_eq!(resolve(Choice::Dark, minute), Theme::Dark);
            assert_eq!(resolve(Choice::Light, minute), Theme::Light);
        }
    }

    #[test]
    fn auto_is_light_from_seven_to_nineteen() {
        assert_eq!(resolve(Choice::Auto, DAY_STARTS - 1), Theme::Dark);
        assert_eq!(resolve(Choice::Auto, DAY_STARTS), Theme::Light);
        assert_eq!(resolve(Choice::Auto, 12 * 60), Theme::Light);
        assert_eq!(resolve(Choice::Auto, DAY_ENDS - 1), Theme::Light);
        assert_eq!(resolve(Choice::Auto, DAY_ENDS), Theme::Dark);
        assert_eq!(resolve(Choice::Auto, 0), Theme::Dark);
    }

    #[test]
    fn the_local_minute_counts_the_zone() {
        // 2026-12-04 10:00 UTC; Damascus is three hours east
        let unix = 1_796_378_400;
        assert_eq!(minute_of_day(unix, 0), 10 * 60);
        assert_eq!(minute_of_day(unix, 3 * 3600), 13 * 60);
        assert_eq!(minute_of_day(unix, -11 * 3600), 23 * 60);
        assert_eq!(minute_of_day(-60, 0), 1439, "before 1970 stays in the day");
    }

    #[test]
    fn words_round_trip() {
        for t in [Theme::Dark, Theme::Light] {
            assert_eq!(Theme::parse(t.word()), Some(t));
        }
        assert_eq!(
            Theme::parse("auto"),
            None,
            "auto is a choice, never a theme"
        );
        assert_eq!(Choice::parse(" auto "), Some(Choice::Auto));
        assert_eq!(Choice::parse("noir"), None);
    }
}
