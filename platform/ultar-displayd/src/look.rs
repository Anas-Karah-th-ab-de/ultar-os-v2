//! The language and the theme of the compositor's own drawing (title bars and their
//! buttons, system dialog frames, the ground): `region.language` and the theme in effect
//! (`ultar-look`; `auto` is resolved by the settings service) become `Request::ConfigureLook`, so a change in Settings shows at once on every window –
//! the buttons of a title bar move to the side the new language reads from.

use ultar_bus::messages::settings::SettingValue;
use ultar_surface::proto::{AppLook, LookLang, Request};

/// Setting: the system language (a BCP-47 tag: `ar`, `en`, every language installed as a pack).
pub const LANGUAGE: &str = "region.language";
/// Setting: the theme in effect (`dark`, `light`), derived by the settings service.
pub const THEME: &str = ultar_look::keys::THEME_EFFECTIVE;
/// The settings panels that hold the language and the accent, text size and theme pack (read
/// when the compositor comes; the theme in effect is listed in no panel and read on its own,
/// [`THEME`]).
pub const PANELS: [&str; 2] = ["region", "appearance"];

/// What the compositor was last told about its look (or should be).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LookSettings {
    /// The language.
    pub lang: LookLang,
    /// The light theme.
    pub light: bool,
    /// A value came from the settings service (before that nothing is sent: the
    /// compositor keeps what it was started with).
    pub known: bool,
    /// The look of the app windows (`ultar-look`), once a value of it came.
    pub apps: Option<ultar_look::Look>,
}

impl LookSettings {
    /// Takes a setting that changed; `true` when it was one of these and differs from what
    /// is known. A value that is not a well-formed language tag changes nothing (whether the
    /// language is installed is the compositor's question); `auto` is the dark standard.
    pub fn on_changed(&mut self, key: &str, value: &SettingValue) -> bool {
        let before = self.clone();
        match (key, value) {
            (LANGUAGE, SettingValue::Text(t)) => {
                if let Some(lang) = LookLang::from_word(t) {
                    self.lang = lang;
                    self.known = true;
                }
            }
            (THEME, SettingValue::Text(t)) => {
                if let Some(theme) = ultar_look::Theme::parse(t) {
                    self.light = theme == ultar_look::Theme::Light;
                    self.known = true;
                }
            }
            _ => {}
        }
        if ultar_look::keys::is_followed(key) {
            self.apps
                .get_or_insert_with(ultar_look::Look::default)
                .apply(key, value);
        }
        *self != before
    }

    /// The request that puts these values into effect (none until a value came).
    pub fn requests(&self) -> Vec<Request> {
        let mut out = Vec::new();
        if self.known {
            out.push(Request::ConfigureLook {
                lang: self.lang,
                light: self.light,
            });
        }
        if let Some(look) = &self.apps {
            out.push(Request::ConfigureAppLook(AppLook {
                light: look.is_light(),
                accent: look.accent.to_owned(),
                font_percent: look.font_percent,
                pack: look.pack.clone(),
            }));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_of_the_app_windows_follows_the_model() {
        let mut p = LookSettings::default();
        // a value that is no language tag changes nothing
        assert!(!p.on_changed("region.language", &SettingValue::Text("not a tag".into())));
        assert!(p.on_changed(ultar_look::keys::ACCENT, &SettingValue::Text("teal".into())));
        assert!(p.on_changed(ultar_look::keys::FONT_SIZE, &SettingValue::Integer(150)));
        assert!(!p.on_changed(ultar_look::keys::THEME, &SettingValue::Text("light".into())));
        assert_eq!(
            p.requests(),
            vec![Request::ConfigureAppLook(AppLook {
                light: false,
                accent: "teal".into(),
                font_percent: 150,
                pack: "ultar".into(),
            })],
            "only the app windows' look is known yet"
        );
    }

    #[test]
    fn language_and_theme_reach_the_compositor() {
        let mut p = LookSettings::default();
        assert!(p.requests().is_empty(), "nothing before the service said");
        assert!(!p.on_changed("pointer.speed", &SettingValue::Integer(5)));
        assert!(p.on_changed(LANGUAGE, &SettingValue::Text("de".into())));
        assert!(p.on_changed(THEME, &SettingValue::Text("light".into())));
        assert_eq!(
            p.requests(),
            vec![
                Request::ConfigureLook {
                    lang: LookLang::parse("de").unwrap(),
                    light: true
                },
                Request::ConfigureAppLook(AppLook {
                    light: true,
                    accent: "gold".into(),
                    font_percent: 100,
                    pack: "ultar".into(),
                }),
            ]
        );
        // every language installed as a pack reaches the compositor by its tag
        assert!(p.on_changed(LANGUAGE, &SettingValue::Text("ku-Arab".into())));
        assert_eq!(p.lang.as_str(), "ku-Arab");
        assert!(!p.on_changed(LANGUAGE, &SettingValue::Text("ku-Arab".into())));
        assert!(!p.on_changed(LANGUAGE, &SettingValue::Text("not a tag".into())));
        assert!(!p.on_changed(LANGUAGE, &SettingValue::Text("x".repeat(40))));
        assert!(!p.on_changed(LANGUAGE, &SettingValue::Flag(true)));
        assert!(
            !p.on_changed(THEME, &SettingValue::Text("auto".into())),
            "never a theme"
        );
        assert!(p.light);
        assert!(p.on_changed(THEME, &SettingValue::Text("dark".into())));
        assert!(!p.light);
    }
}
