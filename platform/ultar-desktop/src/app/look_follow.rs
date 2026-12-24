//! The look of the settings for the desktop's small programs (system dialogs, on-screen
//! keyboard): language, theme, accent colour and text size are read at start and followed
//! on `settings.changed`, so a dialog speaks the language the person chose – also right
//! after the installation, without a new start.

use crate::view::Look;
use std::time::Duration;
use ultar_bus::messages::settings::{Get, SettingValue};
use ultar_bus::Client;
use ultar_look::keys;

/// The settings that change the look.
pub const KEYS: [&str; 5] = [
    "region.language",
    keys::THEME_EFFECTIVE,
    keys::ACCENT,
    keys::FONT_SIZE,
    keys::THEME_PACK,
];

/// How long one read at start may take.
const WAIT: Duration = Duration::from_millis(500);

/// Puts one setting into `look`; `true` when it was one of [`KEYS`] and changed the look (a
/// new theme pack: from the next frame on). The look's keys are read by `ultar-look` alone.
pub fn apply(look: &mut Look, key: &str, value: &SettingValue) -> bool {
    if let ("region.language", SettingValue::Text(t)) = (key, value) {
        let before = look.lang;
        if let Some(lang) = ultar_i18n::Lang::parse(t) {
            look.lang = lang;
        }
        return look.lang != before;
    }
    let percent = (look.text_scale * 100.0).round() as u16;
    let mut model = ultar_look::Look::from_kinds(look.theme, look.accent, percent);
    if !model.apply(key, value) {
        return false;
    }
    if key == keys::THEME_PACK {
        return model.switch_pack(&ultar_ui::pack::DIRS);
    }
    look.theme = model.theme_kind();
    look.accent = model.accent_kind();
    look.text_scale = model.text_factor();
    true
}

/// Switches this program to the theme pack `id` found below `dirs` (`ultar`, an unknown or a
/// refused pack: the system's own look); `true` when the pack in use changed. The pack in use
/// is not read from its file again.
pub fn use_pack(id: &str, dirs: &[&str]) -> bool {
    let active = ultar_ui::pack::active().map_or(ultar_look::SYSTEM_PACK, |p| p.id.as_str());
    id != active && ultar_ui::pack::switch_to(id, dirs)
}

/// Reads [`KEYS`] once (best effort: without an answer the look stays).
pub fn read(client: &Client, look: &mut Look) {
    for key in KEYS {
        let reply = client.call(&Get { key: key.into() }, WAIT);
        match reply.ok().and_then(|r| r.value) {
            Some(value) => {
                apply(look, key, &value);
            }
            None => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;
    use ultar_ui::tokens::{Accent, ThemeKind};

    #[test]
    fn the_four_settings_reach_the_look() {
        let mut look = Look::new(Lang::Ar, ThemeKind::Dark);
        let text = |t: &str| SettingValue::Text(t.into());
        assert!(apply(&mut look, "region.language", &text("en")));
        assert_eq!(look.lang, Lang::En);
        assert!(apply(&mut look, keys::THEME_EFFECTIVE, &text("light")));
        assert_eq!(look.theme, ThemeKind::Light);
        assert!(
            !apply(&mut look, keys::THEME, &text("dark")),
            "the choice is not followed"
        );
        assert_eq!(look.theme, ThemeKind::Light);
        assert!(apply(&mut look, keys::ACCENT, &text("green")));
        assert_eq!(look.accent, Accent::Green);
        assert!(apply(
            &mut look,
            keys::FONT_SIZE,
            &SettingValue::Integer(120)
        ));
        assert!((look.text_scale - 1.2).abs() < 0.001);
        assert!(
            !apply(&mut look, "region.language", &text("en")),
            "no change"
        );
        assert!(!apply(&mut look, "bar.autohide", &SettingValue::Flag(true)));
    }
}
