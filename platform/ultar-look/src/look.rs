//! The look in effect and the one function that takes a setting into it.

use crate::auto::Theme;
use crate::keys;
use ultar_bus::messages::settings::SettingValue;

/// The accent colours of the schema (gold first: the standard).
pub const ACCENTS: [&str; 6] = ["gold", "blue", "green", "red", "purple", "teal"];
/// Smallest and largest text size in percent.
pub const FONT_RANGE: (u16, u16) = (80, 200);
/// The id of the system's own look (no theme pack).
pub const SYSTEM_PACK: &str = "ultar";
/// With `accessibility.large_text` text is this many times larger, on top of the text size.
pub const LARGE_TEXT: f32 = 1.25;
/// Text grows to this many times its size at most, whatever the two settings say together.
pub const MOST_TEXT: f32 = 2.0;

/// The accent of a setting's word; an unknown word is the standard gold.
pub fn accent_word(word: &str) -> &'static str {
    let word = word.trim();
    ACCENTS
        .iter()
        .copied()
        .find(|a| *a == word)
        .unwrap_or(ACCENTS[0])
}

/// A text size of the setting, held inside [`FONT_RANGE`].
pub fn font_percent(value: i64) -> u16 {
    let (lo, hi) = FONT_RANGE;
    u16::try_from(value.clamp(i64::from(lo), i64::from(hi))).unwrap_or(100)
}

/// How many times larger text is drawn: the text size `factor` ([`Look::text_factor`]), with
/// large text a quarter more, never beyond [`MOST_TEXT`].
pub fn text_scale(factor: f32, large: bool) -> f32 {
    let factor = if large { factor * LARGE_TEXT } else { factor };
    factor.min(MOST_TEXT)
}

/// The theme pack id of a setting's text (empty: the system's look).
pub fn pack_id(text: &str) -> String {
    match text.trim() {
        "" => SYSTEM_PACK.to_owned(),
        id => id.to_owned(),
    }
}

/// The person's look: what every program draws with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    /// The theme in effect ([`keys::THEME_EFFECTIVE`]).
    pub theme: Theme,
    /// The accent colour's word ([`keys::ACCENT`], one of [`ACCENTS`]).
    pub accent: &'static str,
    /// The text size in percent ([`keys::FONT_SIZE`], inside [`FONT_RANGE`]).
    pub font_percent: u16,
    /// The theme pack's id ([`keys::THEME_PACK`]; [`SYSTEM_PACK`]: none).
    pub pack: String,
}

impl Default for Look {
    /// The schema's standard: dark, gold, 100 %, the system's look.
    fn default() -> Self {
        Look {
            theme: Theme::Dark,
            accent: ACCENTS[0],
            font_percent: 100,
            pack: SYSTEM_PACK.to_owned(),
        }
    }
}

impl Look {
    /// Takes one setting into the look; `true` when it was one of [`keys::FOLLOWED`] and the
    /// look changed. A value of the wrong type or an unknown theme word changes nothing.
    pub fn apply(&mut self, key: &str, value: &SettingValue) -> bool {
        let before = self.clone();
        match (key, value) {
            (keys::THEME_EFFECTIVE, SettingValue::Text(t)) => {
                if let Some(theme) = Theme::parse(t) {
                    self.theme = theme;
                }
            }
            (keys::ACCENT, SettingValue::Text(t)) => self.accent = accent_word(t),
            (keys::FONT_SIZE, SettingValue::Integer(v)) => self.font_percent = font_percent(*v),
            (keys::THEME_PACK, SettingValue::Text(t)) => self.pack = pack_id(t),
            _ => return false,
        }
        *self != before
    }

    /// The look of the standard with `values` taken in order.
    pub fn from_values<'a>(values: impl IntoIterator<Item = (&'a str, &'a SettingValue)>) -> Look {
        let mut look = Look::default();
        for (key, value) in values {
            look.apply(key, value);
        }
        look
    }

    /// The text size as a factor (1.0 = 100 %).
    pub fn text_factor(&self) -> f32 {
        f32::from(self.font_percent) / 100.0
    }

    /// Whether the light theme is in effect.
    pub fn is_light(&self) -> bool {
        self.theme == Theme::Light
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> SettingValue {
        SettingValue::Text(t.into())
    }

    #[test]
    fn large_text_comes_on_top_of_the_text_size_up_to_twice() {
        for (percent, large, wanted) in [
            (100, false, 1.0),
            (100, true, 1.25),
            (80, true, 1.0),
            (150, true, 1.875),
            (200, true, 2.0),
        ] {
            let factor = f32::from(font_percent(percent)) / 100.0;
            let scale = text_scale(factor, large);
            assert!((scale - wanted).abs() < 0.001, "{percent} {large}: {scale}");
        }
    }

    #[test]
    fn every_followed_key_reaches_the_look() {
        let mut look = Look::default();
        assert!(look.apply(keys::THEME_EFFECTIVE, &text("light")));
        assert_eq!(look.theme, Theme::Light);
        assert!(look.apply(keys::ACCENT, &text("teal")));
        assert_eq!(look.accent, "teal");
        assert!(look.apply(keys::FONT_SIZE, &SettingValue::Integer(150)));
        assert_eq!(look.font_percent, 150);
        assert!((look.text_factor() - 1.5).abs() < 0.001);
        assert!(look.apply(keys::THEME_PACK, &text(" sand ")));
        assert_eq!(look.pack, "sand");
        assert!(look.is_light());
    }

    #[test]
    fn the_same_value_again_is_no_change() {
        let mut look = Look::default();
        assert!(!look.apply(keys::THEME_EFFECTIVE, &text("dark")));
        assert!(!look.apply(keys::ACCENT, &text("gold")));
        assert!(!look.apply(keys::FONT_SIZE, &SettingValue::Integer(100)));
        assert!(!look.apply(keys::THEME_PACK, &text("ultar")));
    }

    #[test]
    fn the_choice_and_other_keys_are_not_followed() {
        let mut look = Look::default();
        assert!(!look.apply(keys::THEME, &text("light")), "only the effect");
        assert!(
            !look.apply(keys::THEME_EFFECTIVE, &text("auto")),
            "never a theme"
        );
        assert!(!look.apply("region.language", &text("en")));
        assert!(!look.apply(keys::ICON_SIZE, &text("large")));
        assert_eq!(look, Look::default());
    }

    #[test]
    fn bad_values_fall_back_or_change_nothing() {
        let mut look = Look::default();
        look.apply(keys::ACCENT, &text("teal"));
        assert!(look.apply(keys::ACCENT, &text("pink")));
        assert_eq!(look.accent, "gold", "unknown accent: the standard");
        assert!(look.apply(keys::FONT_SIZE, &SettingValue::Integer(4000)));
        assert_eq!(look.font_percent, 200);
        look.apply(keys::FONT_SIZE, &SettingValue::Integer(-5));
        assert_eq!(look.font_percent, 80);
        assert!(!look.apply(keys::FONT_SIZE, &text("big")), "wrong type");
        assert!(!look.apply(keys::THEME_EFFECTIVE, &SettingValue::Flag(true)));
        look.apply(keys::THEME_PACK, &text("sand"));
        look.apply(keys::THEME_PACK, &text("  "));
        assert_eq!(look.pack, SYSTEM_PACK, "empty: the system's look");
    }

    #[test]
    fn a_look_is_built_from_values() {
        let values = [
            (keys::THEME_EFFECTIVE, text("light")),
            (keys::ACCENT, text("blue")),
        ];
        let look = Look::from_values(values.iter().map(|(k, v)| (*k, v)));
        assert_eq!((look.theme, look.accent), (Theme::Light, "blue"));
    }
}
