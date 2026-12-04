//! The person's look for every app (`region.language`, `appearance.theme`,
//! `appearance.accent_color`, `appearance.font_size`, `region.format.date`): the launcher
//! reads it at start and follows `settings.changed` ([`crate::follow`]), and hands it to each
//! app it starts as `ULTAR_LANG`, `ULTAR_THEME`, `ULTAR_ACCENT`, `ULTAR_FONT_SIZE` and
//! `ULTAR_DATE_ORDER`. An app started after
//! the person changed the language or the theme opens in it – nothing waits for a new
//! start of the system. Only known words and numbers in range pass; anything else keeps the
//! schema's default (the value is the person's, but an app's environment takes no free text).

use ultar_bus::messages::settings::SettingValue;

/// The settings that make the look.
pub const KEYS: [&str; 6] = [
    "region.language",
    "region.format.date",
    "appearance.theme",
    "appearance.accent_color",
    "appearance.font_size",
    "appearance.theme_pack",
];

/// Where theme packs live (`<dir>/<id>/theme.toml`): the person's, installed from the Store,
/// before the system's. The pack of the setting's id is handed to an app as `ULTAR_THEME_PACK`
/// (the path of its file); `ultar` is the system's own look and hands over nothing.
pub const PACK_DIRS: [&str; 2] = ["/data/ultar/themes", "/usr/share/ultar/themes"];

/// The file of pack `id` below `dirs` (`None`: the system's look, not an id, or not installed).
pub fn pack_file(id: &str, dirs: &[&str]) -> Option<String> {
    let is_id = !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !is_id || id == "ultar" {
        return None;
    }
    dirs.iter()
        .map(|d| std::path::Path::new(d).join(id).join("theme.toml"))
        .find(|p| p.is_file())
        .and_then(|p| p.to_str().map(str::to_owned))
}

/// Languages of the schema.
const LANGS: [&str; 3] = ["ar", "en", "de"];
/// Themes of the schema.
const THEMES: [&str; 3] = ["dark", "light", "auto"];
/// Accent colours of the schema.
const ACCENTS: [&str; 6] = ["gold", "blue", "green", "red", "purple", "teal"];
/// Orders of a numeric date of the schema (`ultar_i18n::datefmt::DateOrder`).
const DATE_ORDERS: [&str; 3] = ["dmy", "mdy", "ymd"];

/// The look in effect (`None`: the schema's default, nothing is handed over).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    lang: Option<&'static str>,
    theme: Option<&'static str>,
    accent: Option<&'static str>,
    font_percent: Option<u16>,
    date_order: Option<&'static str>,
    /// Id of the theme pack the person chose (checked when handed over).
    pack: Option<String>,
}

fn known(list: &'static [&'static str], word: &str) -> Option<&'static str> {
    list.iter().copied().find(|w| *w == word.trim())
}

impl Look {
    /// Takes a changed setting; `true` when it was one of [`KEYS`].
    pub fn on_changed(&mut self, key: &str, value: &SettingValue) -> bool {
        match (key, value) {
            ("region.language", SettingValue::Text(t)) => self.lang = known(&LANGS, t),
            ("region.format.date", SettingValue::Text(t)) => {
                self.date_order = known(&DATE_ORDERS, t);
            }
            ("appearance.theme", SettingValue::Text(t)) => self.theme = known(&THEMES, t),
            ("appearance.accent_color", SettingValue::Text(t)) => {
                self.accent = known(&ACCENTS, t);
            }
            ("appearance.font_size", SettingValue::Integer(v)) => {
                self.font_percent = u16::try_from((*v).clamp(80, 200)).ok();
            }
            ("appearance.theme_pack", SettingValue::Text(t)) => {
                self.pack = Some(t.trim().to_owned())
            }
            _ => return false,
        }
        true
    }

    /// The environment of an app (only what is known; `auto` hands over nothing).
    pub fn env(&self) -> Vec<(String, String)> {
        let mut env = Vec::new();
        if let Some(lang) = self.lang {
            env.push(("ULTAR_LANG".to_owned(), lang.to_owned()));
        }
        if let Some(theme) = self.theme.filter(|t| *t != "auto") {
            env.push(("ULTAR_THEME".to_owned(), theme.to_owned()));
        }
        if let Some(accent) = self.accent {
            env.push(("ULTAR_ACCENT".to_owned(), accent.to_owned()));
        }
        if let Some(percent) = self.font_percent {
            env.push(("ULTAR_FONT_SIZE".to_owned(), percent.to_string()));
        }
        if let Some(order) = self.date_order {
            env.push(("ULTAR_DATE_ORDER".to_owned(), order.to_owned()));
        }
        if let Some(file) = self
            .pack
            .as_deref()
            .and_then(|id| pack_file(id, &PACK_DIRS))
        {
            env.push(("ULTAR_THEME_PACK".to_owned(), file));
        }
        env
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_values_reach_an_app() {
        let mut look = Look::default();
        assert!(look.env().is_empty());
        let text = |t: &str| SettingValue::Text(t.into());
        assert!(look.on_changed("region.language", &text("de")));
        assert!(look.on_changed("appearance.theme", &text("light")));
        assert!(look.on_changed("appearance.accent_color", &text("teal")));
        assert!(look.on_changed("appearance.font_size", &SettingValue::Integer(500)));
        assert!(!look.on_changed("bar.autohide", &SettingValue::Flag(true)));
        let env = look.env();
        assert!(env.contains(&("ULTAR_LANG".into(), "de".into())));
        assert!(env.contains(&("ULTAR_THEME".into(), "light".into())));
        assert!(env.contains(&("ULTAR_ACCENT".into(), "teal".into())));
        assert!(env.contains(&("ULTAR_FONT_SIZE".into(), "200".into())));
        assert!(look.on_changed("region.format.date", &text("ymd")));
        let dated = ("ULTAR_DATE_ORDER".to_owned(), "ymd".to_owned());
        assert!(look.env().contains(&dated));
        // free text never reaches an environment
        look.on_changed("region.format.date", &text("ymd\nLD_PRELOAD=/x"));
        assert!(!look.env().iter().any(|(k, _)| k == "ULTAR_DATE_ORDER"));
        look.on_changed("region.language", &text("de\nLD_PRELOAD=/x"));
        look.on_changed("appearance.theme", &text("auto"));
        let env = look.env();
        assert!(!env
            .iter()
            .any(|(k, _)| k == "ULTAR_LANG" || k == "ULTAR_THEME"));
    }

    #[test]
    fn a_theme_pack_is_handed_over_only_as_the_file_of_an_installed_id() {
        let root = std::env::temp_dir().join(format!("launcher-packs-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sand")).unwrap();
        std::fs::write(root.join("sand").join("theme.toml"), "id = \"sand\"\n").unwrap();
        let dirs = [root.to_str().unwrap()];
        let file = root.join("sand").join("theme.toml");
        assert_eq!(pack_file("sand", &dirs).as_deref(), file.to_str());
        for bad in ["", "ultar", "night", "../sand", "sand/../sand", "Sand"] {
            assert_eq!(pack_file(bad, &dirs), None, "{bad}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
