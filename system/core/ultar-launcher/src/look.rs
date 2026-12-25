//! The person's look for every app (`region.language`, the time zone, how they read dates and
//! numbers and the look of `ultar-look`: the theme in effect, accent colour, text size, theme
//! pack): the launcher reads it at start and follows `settings.changed` ([`crate::follow`]), and
//! hands it to each app it starts as `ULTAR_LANG`, `ULTAR_THEME`, `ULTAR_ACCENT`,
//! `ULTAR_FONT_SIZE`, `ULTAR_ZONE` (`datetime.timezone.name`), `ULTAR_THEME_PACK` and the
//! variables of `ultar_i18n::session` (order of day, month and year, names of the months, Hijri
//! date, signs in numbers, first day of the week, 12 or 24 hours), and whether videos show their
//! captions and opened files are remembered ([`SWITCHES`]). An app
//! started after the person changed the language or the theme opens in it – nothing waits for a
//! new start of the system. The theme is the one in effect (`auto` is resolved by the settings
//! service), never the choice. Only known words, tags, zone names and numbers in range pass;
//! anything else keeps the schema's default (the value is the person's, but an app's
//! environment takes no free text).

use ultar_bus::messages::settings::SettingValue;
use ultar_i18n::session::Reading;
use ultar_look::keys;

/// The settings that make the look.
pub const KEYS: [&str; 14] = [
    "region.language",
    "datetime.timezone.name",
    keys::THEME_EFFECTIVE,
    keys::ACCENT,
    keys::FONT_SIZE,
    keys::THEME_PACK,
    Reading::KEYS[0],
    Reading::KEYS[1],
    Reading::KEYS[2],
    Reading::KEYS[3],
    Reading::KEYS[4],
    Reading::KEYS[5],
    SWITCHES[0].0,
    SWITCHES[1].0,
];

/// Switches an app is told as `on` or `off`: videos show their captions by themselves, and the
/// files the person opened are remembered.
pub const SWITCHES: [(&str, &str); 2] = [
    ("accessibility.captions", "ULTAR_CAPTIONS"),
    ("privacy.file_history", "ULTAR_FILE_HISTORY"),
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

/// The look in effect (`None`: the schema's default, nothing is handed over).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    lang: Option<String>,
    zone: Option<String>,
    /// Dates, times and numbers, once the settings service told one of them.
    reading: Option<Reading>,
    /// Theme, accent, text size and pack, once the settings service told one of them.
    look: Option<ultar_look::Look>,
    /// Those of [`SWITCHES`] the settings service told.
    switches: [Option<bool>; SWITCHES.len()],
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
            (k, SettingValue::Text(word)) if Reading::KEYS.contains(&k) => {
                self.reading
                    .get_or_insert_with(Default::default)
                    .apply(k, word);
            }
            (k, v) if keys::is_followed(k) => {
                self.look.get_or_insert_with(Default::default).apply(k, v);
            }
            (k, SettingValue::Flag(on)) => {
                let Some(at) = SWITCHES.iter().position(|(key, _)| *key == k) else {
                    return false;
                };
                self.switches[at] = Some(*on);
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
        if let Some(zone) = &self.zone {
            push(ultar_i18n::tz::SESSION_ZONE, zone);
        }
        for (name, word) in self.reading.iter().flat_map(Reading::env) {
            push(name, word);
        }
        for ((_, name), on) in SWITCHES.iter().zip(self.switches) {
            if let Some(on) = on {
                push(name, if on { "on" } else { "off" });
            }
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
        assert!(look.env().contains(&dated), "kept");
        assert!(look.env().iter().all(|(_, v)| !v.contains('\n')));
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
    fn dates_and_numbers_are_handed_over_as_the_person_reads_them() {
        let mut look = Look::default();
        let text = |t: &str| SettingValue::Text(t.into());
        for (key, word) in Reading::KEYS.into_iter().zip([
            "alternative",
            "gregorian",
            "comma",
            "sunday",
            "h12",
            "mdy",
        ]) {
            assert!(KEYS.contains(&key), "{key} is followed");
            assert!(look.on_changed(key, &text(word)));
        }
        let given = [
            ("ULTAR_MONTH_NAMES", "alternative"),
            ("ULTAR_CALENDAR", "gregorian"),
            ("ULTAR_NUMBERS", "comma"),
            ("ULTAR_FIRST_WEEKDAY", "sunday"),
            ("ULTAR_CLOCK", "h12"),
            ("ULTAR_DATE_ORDER", "mdy"),
        ];
        let given = given.map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(look.env(), given);
        look.on_changed("region.calendar", &text("x\nLD_PRELOAD=/x"));
        assert_eq!(look.env(), given, "a word nobody knows changes nothing");
        assert!(look.on_changed("accessibility.captions", &SettingValue::Flag(false)));
        assert!(look.on_changed("privacy.file_history", &SettingValue::Flag(true)));
        let told = [("ULTAR_CAPTIONS", "off"), ("ULTAR_FILE_HISTORY", "on")];
        let told = told.map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(look.env()[given.len()..], told);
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
