//! The person's look for the phone's shell, lock screen and system dialogs (plan UI-UMBAU B3,
//! S07): the theme in effect, the accent and the theme pack come from `ultar-look` – read at the
//! start and followed on `settings.changed` – not from the start flag `--light`, which only
//! holds until the settings service has said what is in effect (and when there is no bus). The
//! language (`region.language`, before that `--lang`), how the person reads dates, times and
//! numbers (`ultar_i18n::session`), and larger text, high contrast and less motion are followed
//! the same way.

use std::time::Duration;
use ultar_bus::messages::settings::{Changed, Get, SettingValue};
use ultar_bus::{Client, TypedSubscription};
use ultar_i18n::session::{self, Reading};
use ultar_i18n::{Lang, Translator};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{Ui, UiError};
use ultar_ui::Size;

/// How long one read at the start may take.
const WAIT: Duration = Duration::from_millis(500);
/// The setting of the language.
const LANGUAGE: &str = "region.language";
/// The accessibility settings of the shell: larger text, high contrast, less motion.
const ACCESS: [&str; 3] = [
    "accessibility.large_text",
    "accessibility.high_contrast",
    "accessibility.reduce_motion",
];

/// Whether [`Follow`] takes the setting `key`.
pub fn follows(key: &str) -> bool {
    let word = key == LANGUAGE || Reading::KEYS.contains(&key);
    word || ACCESS.contains(&key) || ultar_look::keys::is_followed(key)
}

/// The look a program follows.
#[derive(Debug, Clone, Default)]
pub struct Follow {
    look: ultar_look::Look,
    /// The language the settings service said.
    lang: Option<Lang>,
    /// The settings service said which theme is in effect.
    told: bool,
    /// The theme of the start flag (`--light`), until told.
    start: ThemeKind,
    /// The values of [`ACCESS`].
    access: [bool; 3],
}

impl Follow {
    /// Follows the look, with `start` until the settings service said which theme is in
    /// effect.
    pub fn starting(start: ThemeKind) -> Follow {
        Follow {
            start,
            ..Follow::default()
        }
    }

    /// The person's language, once the settings service said it.
    pub fn lang(&self) -> Option<Lang> {
        self.lang
    }

    /// Takes one setting; `true` when it changed what the program shows.
    pub fn apply(&mut self, key: &str, value: &SettingValue) -> bool {
        if let Some(i) = ACCESS.iter().position(|k| *k == key) {
            let on = matches!(value, SettingValue::Flag(true));
            return std::mem::replace(&mut self.access[i], on) != on;
        }
        if !ultar_look::keys::is_followed(key) {
            return matches!(value, SettingValue::Text(word) if self.apply_words(key, word));
        }
        let first = key == ultar_look::keys::THEME_EFFECTIVE && !self.told;
        self.told |= key == ultar_look::keys::THEME_EFFECTIVE;
        let changed = self.look.apply(key, value);
        if changed && key == ultar_look::keys::THEME_PACK {
            self.look.switch_pack(&ultar_ui::pack::DIRS);
        }
        changed || first
    }

    /// Takes the language, or how the person reads dates, times and numbers: this program
    /// writes them so from now on.
    fn apply_words(&mut self, key: &str, word: &str) -> bool {
        if key == LANGUAGE {
            let lang = Lang::parse(word).or(self.lang);
            return std::mem::replace(&mut self.lang, lang) != lang;
        }
        let before = session::reading();
        let mut reading = before;
        reading.apply(key, word);
        session::read_as(reading);
        reading != before
    }

    /// The theme to show: the one in effect once told, else the start's (`--light`).
    pub fn theme(&self) -> ThemeKind {
        if self.told {
            self.look.theme_kind()
        } else {
            self.start
        }
    }

    /// Puts language, theme, accent, the size of the text and high contrast into `env`; with
    /// another language `tr` is its translator.
    pub fn put(&self, env: &mut PaintEnv, tr: &mut Translator) {
        env.theme = self.theme();
        env.accent = self.look.accent_kind();
        let text = ultar_look::text_scale(self.look.text_factor(), self.access[0]);
        env.text_scale = text.clamp(1.0, crate::look::MOST_TEXT);
        env.high_contrast = self.access[1];
        if let Some(lang) = self.lang.filter(|lang| *lang != tr.lang()) {
            env.lang = lang;
            env.direction = lang.direction();
            *tr = crate::i18n::translator_or_keys(lang);
        }
    }

    /// An empty tree of `size` for fingers in the look `env` ([`Follow::put`]).
    pub fn tree(&self, env: PaintEnv, size: Size, tr: &Translator) -> Result<Ui, UiError> {
        let mut ui = Ui::new(env, InputMode::Touch, size, tr.clone())?;
        ui.set_reduce_motion(self.access[2]);
        Ok(ui)
    }

    /// Reads the followed keys once (best effort).
    pub fn read(&mut self, client: &Client) {
        let words = [LANGUAGE].into_iter().chain(Reading::KEYS).chain(ACCESS);
        for key in words.chain(ultar_look::keys::FOLLOWED) {
            let reply = client.call(&Get { key: key.into() }, WAIT);
            match reply.ok().and_then(|r| r.value) {
                Some(value) => {
                    self.apply(key, &value);
                }
                None => break,
            }
        }
    }

    /// Takes every waiting `settings.changed`; `true` when the look changed.
    pub fn poll(&mut self, sub: &Option<TypedSubscription<Changed>>) -> bool {
        let mut changed = false;
        while let Some(Ok(Some(c))) = sub.as_ref().map(|s| s.try_recv()) {
            changed |= self.apply(&c.key, &c.value);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_look::keys;

    fn text(t: &str) -> SettingValue {
        SettingValue::Text(t.into())
    }

    #[test]
    fn b3_the_theme_in_effect_wins_over_the_start_flag() {
        let mut f = Follow::starting(ThemeKind::Light);
        assert_eq!(f.theme(), ThemeKind::Light, "not told yet");
        assert!(f.apply(keys::THEME_EFFECTIVE, &text("dark")), "first word");
        assert_eq!(f.theme(), ThemeKind::Dark, "--light no more");
        assert!(f.apply(keys::THEME_EFFECTIVE, &text("light")));
        let mut env = PaintEnv::new(Lang::Ar, ThemeKind::Dark);
        let mut tr = crate::i18n::translator_or_keys(Lang::Ar);
        f.put(&mut env, &mut tr);
        assert_eq!((env.theme, tr.lang()), (ThemeKind::Light, Lang::Ar));
        assert!(
            !f.apply(keys::THEME, &text("dark")),
            "the choice is never followed, only the theme in effect"
        );
        assert!(!f.apply("display.night_light.enabled", &SettingValue::Flag(true)));
        assert!(f.apply(keys::ACCENT, &text("teal")));
        f.put(&mut env, &mut tr);
        assert_eq!(env.accent, ultar_ui::tokens::Accent::Teal);
    }

    /// They changed the desktop's shell and Settings only (found 25.12.2026).
    #[test]
    fn the_phone_follows_the_accessibility_settings() {
        let mut f = Follow::starting(ThemeKind::Dark);
        let mut env = PaintEnv::new(Lang::Ar, ThemeKind::Dark);
        let mut tr = crate::i18n::translator_or_keys(Lang::Ar);
        for key in ACCESS {
            assert!(
                follows(key) && f.apply(key, &SettingValue::Flag(true)),
                "{key}"
            );
            assert!(!f.apply(key, &SettingValue::Flag(true)), "nothing new");
        }
        f.put(&mut env, &mut tr);
        assert!(env.high_contrast && (env.text_scale - 1.25).abs() < 0.001);
        let ui = f.tree(env, Size::new(360.0, 780.0), &tr).unwrap();
        assert!(ui.reduce_motion());
        // the shell's text grows no further than its bars and tiles have room for
        assert!(f.apply(keys::FONT_SIZE, &SettingValue::Integer(200)));
        f.put(&mut env, &mut tr);
        assert!((env.text_scale - crate::look::MOST_TEXT).abs() < 0.001);
        for key in ACCESS {
            assert!(f.apply(key, &SettingValue::Flag(false)));
        }
        assert!(f.apply(keys::FONT_SIZE, &SettingValue::Integer(80)));
        f.put(&mut env, &mut tr);
        assert!(!env.high_contrast && (env.text_scale - 1.0).abs() < 0.001);
    }

    #[test]
    fn the_phone_speaks_the_language_of_the_settings() {
        let mut f = Follow::starting(ThemeKind::Dark);
        let mut env = PaintEnv::new(Lang::Ar, ThemeKind::Dark);
        let mut tr = crate::i18n::translator_or_keys(Lang::Ar);
        assert!(follows(LANGUAGE) && f.apply(LANGUAGE, &text("de")));
        f.put(&mut env, &mut tr);
        assert_eq!((env.lang, tr.lang()), (Lang::De, Lang::De));
        assert_eq!(env.direction, Lang::De.direction());
        assert_eq!(tr.t("mobile.qs.settings"), "Einstellungen");
        // an unknown language, and the same one again, change nothing
        assert!(!f.apply(LANGUAGE, &text("xx")) && !f.apply(LANGUAGE, &text("de")));
        assert_eq!(f.lang, Some(Lang::De));
        assert!(follows("datetime.clock_format"));
        assert!(f.apply("datetime.clock_format", &text("h12")));
        assert!(
            !f.apply("datetime.clock_format", &text("h12")),
            "nothing new"
        );
        assert!(tr.t(&session::clock_key(13 * 60)).starts_with("1:00"));
    }
}
