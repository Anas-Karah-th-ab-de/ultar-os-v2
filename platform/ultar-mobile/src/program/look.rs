//! The person's look for the phone's lock screen and system dialogs (plan UI-UMBAU B3, S07):
//! the theme in effect, the accent and the theme pack come from `ultar-look` – read at the
//! start and followed on `settings.changed` – not from the start flag `--light`, which only
//! holds until the settings service has said what is in effect (and when there is no bus).

use std::time::Duration;
use ultar_bus::messages::settings::{Changed, Get, SettingValue};
use ultar_bus::{Client, TypedSubscription};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::ThemeKind;

/// How long one read at the start may take.
const WAIT: Duration = Duration::from_millis(500);

/// The look a program follows.
#[derive(Debug, Clone, Default)]
pub struct Follow {
    look: ultar_look::Look,
    /// The settings service said which theme is in effect.
    told: bool,
    /// The theme of the start flag (`--light`), until told.
    start: ThemeKind,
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

    /// Takes one setting; `true` when it changed what the program shows.
    pub fn apply(&mut self, key: &str, value: &SettingValue) -> bool {
        if !ultar_look::keys::is_followed(key) {
            return false;
        }
        let first = key == ultar_look::keys::THEME_EFFECTIVE && !self.told;
        self.told |= key == ultar_look::keys::THEME_EFFECTIVE;
        let changed = self.look.apply(key, value);
        if changed && key == ultar_look::keys::THEME_PACK {
            self.look.switch_pack(&ultar_ui::pack::DIRS);
        }
        changed || first
    }

    /// The theme to show: the one in effect once told, else the start's (`--light`).
    pub fn theme(&self) -> ThemeKind {
        if self.told {
            self.look.theme_kind()
        } else {
            self.start
        }
    }

    /// Puts theme and accent into `env`.
    pub fn put(&self, env: &mut PaintEnv) {
        env.theme = self.theme();
        env.accent = self.look.accent_kind();
    }

    /// Reads the followed keys once (best effort).
    pub fn read(&mut self, client: &Client) {
        for key in ultar_look::keys::FOLLOWED {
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
        let mut f = Follow::default();
        assert_eq!(f.theme(ThemeKind::Light), ThemeKind::Light, "not told yet");
        assert!(f.apply(keys::THEME_EFFECTIVE, &text("dark")), "first word");
        assert_eq!(
            f.theme(ThemeKind::Light),
            ThemeKind::Dark,
            "--light no more"
        );
        assert!(f.apply(keys::THEME_EFFECTIVE, &text("light")));
        let mut env = PaintEnv::new(ultar_ui::Lang::Ar, ThemeKind::Dark);
        f.put(&mut env, ThemeKind::Dark);
        assert_eq!(env.theme, ThemeKind::Light);
        assert!(
            !f.apply(keys::THEME, &text("dark")),
            "the choice is never followed, only the theme in effect"
        );
        assert!(!f.apply("display.night_light.enabled", &SettingValue::Flag(true)));
        assert!(f.apply(keys::ACCENT, &text("teal")));
        f.put(&mut env);
        assert_eq!(env.accent, ultar_ui::tokens::Accent::Teal);
    }
}
