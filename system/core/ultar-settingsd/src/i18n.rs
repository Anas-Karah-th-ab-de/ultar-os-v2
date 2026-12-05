//! The catalogs of this crate (`locales/{ar,en,de}.ftl`): label and
//! description of every declared setting, labels of all choices, panel
//! titles, and the messages of the daemon and the `usettings` command.

use ultar_bus::messages::settings::StoreNoticeKind;
use ultar_i18n::{Lang, ParseError, Part, Translator};

/// The part's catalogs for the translator: Arabic and English built in, every other language
/// from the part of the same name in its language pack.
pub const PART: Part = ultar_i18n::part!();

/// Arabic catalog (the reference).
pub const AR: &str = include_str!("../locales/ar.ftl");
/// English catalog.
pub const EN: &str = include_str!("../locales/en.ftl");
/// German catalog.
pub const DE: &str = include_str!("../locales/de.ftl");

/// The catalog source of each language, Arabic first (compared by the tests; at run time
/// German comes from its pack).
pub const fn sources() -> [(Lang, &'static str); 3] {
    [(Lang::Ar, AR), (Lang::En, EN), (Lang::De, DE)]
}

/// A translator that holds the catalogs of this crate.
pub fn translator(lang: Lang) -> Result<Translator, ParseError> {
    let mut translator = Translator::empty(lang);
    translator.add_part(&PART)?;
    Ok(translator)
}

/// Key of the label of a language choice that has no own key: the language's own name
/// (`{a}`), for languages installed as packs.
pub const LANGUAGE_NAME_KEY: &str = "settings.region.language.choice.pack";

/// The choices of `region.language`: every available language, Arabic first (built in), then
/// English, then the installed packs by tag. The pack folders are read again when the last
/// reading is older than two seconds, so a pack installed or removed while the daemon runs is
/// offered or dropped without a restart.
pub fn language_choices() -> Vec<&'static str> {
    ultar_i18n::registry::refresh();
    Lang::available().into_iter().map(Lang::code).collect()
}

/// Whether `tag` names a language that can be chosen now (exactly its tag). A pack installed a
/// moment ago is found at once: an unknown tag whose folder exists makes the registry read the
/// pack folders again.
pub fn is_language_choice(tag: &str) -> bool {
    Lang::parse(tag).is_some_and(|lang| lang.code() == tag) && language_choices().contains(&tag)
}

/// `true` if the built-in Arabic reference catalog has `key`.
pub fn has_key(key: &str) -> bool {
    static REFERENCE: std::sync::OnceLock<ultar_i18n::Catalog> = std::sync::OnceLock::new();
    REFERENCE
        .get_or_init(|| ultar_i18n::Catalog::parse(AR).unwrap_or_default())
        .contains(key)
}

/// Key of the message that tells the user about a store notice; its
/// placeholders are `{file}` and `{detail}`.
pub const fn store_notice_key(kind: StoreNoticeKind) -> &'static str {
    match kind {
        StoreNoticeKind::Quarantined => "settingsd.store.quarantined",
        StoreNoticeKind::NewerSchema => "settingsd.store.newer_schema",
        StoreNoticeKind::Migrated => "settingsd.store.migrated",
        StoreNoticeKind::UnknownKeyDropped => "settingsd.store.unknown_key_dropped",
        StoreNoticeKind::InvalidValueDropped => "settingsd.store.invalid_value_dropped",
        StoreNoticeKind::Unreadable => "settingsd.store.unreadable",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Arg;

    #[test]
    fn catalogs_load_and_arabic_is_the_fallback() {
        let tr = translator(Lang::Ar).unwrap();
        assert_eq!(tr.t("settings.panel.display"), "الشاشات");
        assert_eq!(
            translator(Lang::En).unwrap().t("settings.panel.display"),
            "Displays"
        );
        assert_eq!(
            translator(Lang::De).unwrap().t("settings.panel.display"),
            "Anzeige"
        );
        assert_eq!(tr.t("no.such.key"), "no.such.key");
    }

    #[test]
    fn store_notice_messages_exist_with_their_placeholders() {
        let kinds = [
            StoreNoticeKind::Quarantined,
            StoreNoticeKind::NewerSchema,
            StoreNoticeKind::Migrated,
            StoreNoticeKind::UnknownKeyDropped,
            StoreNoticeKind::InvalidValueDropped,
            StoreNoticeKind::Unreadable,
        ];
        for (lang, _) in sources() {
            let tr = translator(lang).unwrap();
            for kind in kinds {
                let key = store_notice_key(kind);
                assert!(tr.catalog(lang).contains(key), "{key}");
                let args = [
                    ("file", Arg::Str("FILE-NAME")),
                    ("detail", Arg::Str("DETAIL")),
                ];
                let text = tr.t_args(key, &args);
                assert!(text.contains("FILE-NAME"), "{text}");
            }
        }
    }
}
