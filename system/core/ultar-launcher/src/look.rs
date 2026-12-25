//! The person's look for every app (`region.language`, `region.format.date`, the time zone and
//! the look of `ultar-look`: the theme in effect, accent colour, text size, theme pack): the
//! launcher reads it at start and follows `settings.changed` ([`crate::follow`]), and hands it
//! to each app it starts as `ULTAR_LANG`, `ULTAR_THEME`, `ULTAR_ACCENT`, `ULTAR_FONT_SIZE`,
//! `ULTAR_DATE_ORDER`, `ULTAR_ZONE` (`datetime.timezone.name`) and `ULTAR_THEME_PACK`. An app
//! started after the person changed the language or the theme opens in it – nothing waits for a
//! new start of the system. The theme is the one in effect (`auto` is resolved by the settings
//! service), never the choice. Only known words, tags, zone names and numbers in range pass;
//! anything else keeps the schema's default (the value is the person's, but an app's
//! environment takes no free text).

use ultar_bus::messages::settings::SettingValue;
use ultar_look::keys;

/// The settings that make the look.
pub const KEYS: [&str; 7] = [
    "region.language",
    "region.format.date",
    "datetime.timezone.name",
    keys::THEME_EFFECTIVE,
    keys::ACCENT,
    keys::FONT_SIZE,
    keys::THEME_PACK,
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

/// Whether `tag` may be handed over as the language: a built-in one or the tag of a language
/// pack (letters, digits and `-` in the fixed form of a tag, never free text). An app that
/// does not find the pack falls back by itself.
fn is_language(tag: &str) -> bool {
    ["ar", "en"].contains(&tag) || ultar_i18n::langinfo::valid_tag(tag)
}

/// Orders of a numeric date of the schema (`ultar_i18n::datefmt::DateOrder`).
const DATE_ORDERS: [&str; 3] = ["dmy", "mdy", "ymd"];

/// The look in effect (`None`: the schema's default, nothing is handed over).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    lang: Option<String>,
    date_order: Option<&'static str>,
    zone: Option<String>,
    /// Theme, accent, text size and pack, once the settings service told one of them.
    look: Option<ultar_look::Look>,
}

fn known(list: &'static [&'static str], word: &str) -> Option<&'static str> {
    list.iter().copied().find(|w| *w == word.trim())
}

impl Look {
    /// Takes a changed setting; `true` when it was one of [`KEYS`].
    pub fn on_changed(&mut self, key: &str, value: &SettingValue) -> bool {
        match (key, value) {
            ("region.language", SettingValue::Text(t)) => {
                self.lang = Some(t.trim().to_owned()).filter(|t| is_language(t));
            }
            ("datetime.timezone.name", SettingValue::Text(t)) => {
                self.zone = Some(t.clone()).filter(|t| ultar_i18n::tz::valid(t));
            }
            ("region.format.date", SettingValue::Text(t)) => {
                self.date_order = known(&DATE_ORDERS, t);
            }
            (k, v) if keys::is_followed(k) => {
                self.look.get_or_insert_with(Default::default).apply(k, v);
            }
            _ => return false,
        }
        true
    }

    /// The language's tag (the schema's default while none is known).
    pub fn lang(&self) -> &str {
        self.lang.as_deref().unwrap_or("ar")
    }

    /// The environment of an app (only what is known).
    pub fn env(&self) -> Vec<(String, String)> {
        let mut env = Vec::new();
        let mut push = |k: &str, v: &str| env.push((k.to_owned(), v.to_owned()));
        if let Some(lang) = &self.lang {
            push("ULTAR_LANG", lang);
        }
        if let Some(look) = &self.look {
            push("ULTAR_THEME", look.theme.word());
            push("ULTAR_ACCENT", look.accent);
            push("ULTAR_FONT_SIZE", &look.font_percent.to_string());
            if let Some(file) = pack_file(&look.pack, &PACK_DIRS) {
                push("ULTAR_THEME_PACK", &file);
            }
        }
        if let Some(order) = self.date_order {
            push("ULTAR_DATE_ORDER", order);
        }
        if let Some(zone) = &self.zone {
            push(ultar_i18n::tz::SESSION_ZONE, zone);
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
        assert!(look.on_changed(keys::THEME_EFFECTIVE, &text("light")));
        assert!(look.on_changed(keys::ACCENT, &text("teal")));
        assert!(look.on_changed(keys::FONT_SIZE, &SettingValue::Integer(500)));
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
        look.on_changed(keys::THEME_EFFECTIVE, &text("light\nLD_PRELOAD=/x"));
        let env = look.env();
        assert!(!env.iter().any(|(k, _)| k == "ULTAR_LANG"));
        assert!(
            env.contains(&("ULTAR_THEME".into(), "light".into())),
            "kept"
        );
    }

    #[test]
    fn a_pack_language_and_the_zone_reach_an_app_and_free_text_does_not() {
        let mut look = Look::default();
        let text = |t: &str| SettingValue::Text(t.into());
        let has = |look: &Look, k: &str, v: &str| look.env().contains(&(k.into(), v.into()));
        assert!(look.on_changed("region.language", &text("fa")));
        assert!(has(&look, "ULTAR_LANG", "fa"), "the language of a pack");
        assert!(look.on_changed("datetime.timezone.name", &text("Europe/Berlin")));
        assert!(has(&look, "ULTAR_ZONE", "Europe/Berlin"));
        for bad in [
            "",
            "../../etc/passwd",
            "Asia/Damascus\nLD_PRELOAD=/x",
            "/etc/passwd",
        ] {
            look.on_changed("datetime.timezone.name", &text(bad));
            look.on_changed("region.language", &text(bad));
            assert!(look.env().is_empty(), "{bad:?}");
        }
        assert!(!look.env().iter().any(|(k, _)| k == "TZ"), "never TZ");
    }

    #[test]
    fn the_theme_in_effect_is_handed_over_never_the_choice() {
        let mut look = Look::default();
        let text = |t: &str| SettingValue::Text(t.into());
        assert!(
            !look.on_changed(keys::THEME, &text("auto")),
            "the choice is not followed"
        );
        assert!(look.env().is_empty());
        look.on_changed(keys::THEME_EFFECTIVE, &text("dark"));
        assert!(look.env().contains(&("ULTAR_THEME".into(), "dark".into())));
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
