//! The catalogs of the phone shell (`locales/{ar,en,de}.ftl`, Arabic first and the reference)
//! on top of the system's base catalogs (weekdays, Hijri months).

use ultar_i18n::{Lang, ParseError, Part, Translator};

/// The part's catalogs for the translator: Arabic and English built in, every other language
/// from the part of the same name in its language pack.
pub const PART: Part = ultar_i18n::part!();

/// The catalog source of each language, Arabic first (compared by the tests; German is read
/// from its pack).
pub const SOURCES: [(Lang, &str); 3] = [
    (Lang::Ar, include_str!("../locales/ar.ftl")),
    (Lang::En, include_str!("../locales/en.ftl")),
    (Lang::De, include_str!("../locales/de.ftl")),
];

/// A translator with the base catalogs and the phone shell's.
pub fn translator(lang: Lang) -> Result<Translator, ParseError> {
    let mut tr = Translator::new(lang);
    tr.add_part(&PART)?;
    // The confirmation of apps from other systems is asked by the system dialog; its texts
    // come with the contract (like on the desktop).
    tr.add_part(&ultar_bus::messages::foreign::PART)?;
    // the launcher's question before the Store changes what is installed (OFFEN-PLAN 2.11)
    tr.add_part(&ultar_bus::messages::launcher::PART)?;
    tr.add_part(&ultar_bus::messages::model::PART)?;
    // the developer access's questions before SSH is switched on or its keys change (7.6)
    tr.add_part(&ultar_bus::messages::ssh::PART)?;
    // the task manager's question before a system service is started, stopped or restarted
    tr.add_part(&ultar_bus::messages::tasks::PART)?;
    // the settings service's question before a setting only an administrator may change
    tr.add_part(&ultar_bus::messages::settings::PART)?;
    // the drive service's question before a disk is changed as a whole (9.9c)
    tr.add_part(&ultar_bus::messages::volumes_disks::PART)?;
    Ok(tr)
}

/// Like [`translator`]; a catalog that cannot be read leaves the keys visible instead of
/// stopping the shell (the catalogs are checked by the tests).
pub fn translator_or_keys(lang: Lang) -> Translator {
    translator(lang).unwrap_or_else(|_| Translator::new(lang))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(source: &str) -> Vec<&str> {
        let mut keys: Vec<&str> = source
            .lines()
            .filter(|l| !l.starts_with('#') && l.contains(" = "))
            .filter_map(|l| l.split(" = ").next())
            .collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn the_confirmation_of_apps_from_other_systems_is_in_every_language() {
        for lang in [Lang::Ar, Lang::En, Lang::De] {
            let tr = translator(lang).unwrap();
            let text = tr.t("foreign.confirm.install");
            assert_ne!(text, "foreign.confirm.install", "{lang:?}");
        }
    }

    #[test]
    fn every_permission_the_dialog_can_be_asked_for_has_its_text_in_every_language() {
        // the contract's list: a question without a text would show its key to the person
        for permission in ultar_bus::messages::sysdialog::Permission::ALL {
            let key = format!("mobile.dialog.permission.{}", permission.word());
            for (lang, source) in SOURCES {
                let own = keys(source).contains(&key.as_str());
                assert!(own, "{key} in {lang:?}");
                assert_ne!(translator(lang).unwrap().t(&key), key.as_str());
            }
        }
    }

    #[test]
    fn catalogs_parse_and_have_the_same_keys() {
        for (lang, _) in SOURCES {
            translator(lang).unwrap();
        }
        let ar = keys(SOURCES[0].1);
        assert!(!ar.is_empty());
        for (lang, source) in &SOURCES[1..] {
            assert_eq!(keys(source), ar, "{lang:?} has other keys than Arabic");
        }
    }
}
