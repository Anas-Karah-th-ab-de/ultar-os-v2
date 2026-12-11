//! The catalogs of the TV shell (`locales/{ar,en,de}.ftl`, Arabic first and the reference).

use ultar_i18n::{Lang, ParseError, Part, Translator};

/// The part's catalogs: Arabic and English built in, every other language from its pack.
pub const PART: Part = ultar_i18n::part!();

/// The catalog source of each language, Arabic first (compared by the tests).
pub const SOURCES: [(Lang, &str); 3] = [
    (Lang::Ar, include_str!("../locales/ar.ftl")),
    (Lang::En, include_str!("../locales/en.ftl")),
    (Lang::De, include_str!("../locales/de.ftl")),
];

/// A translator with the base catalogs and the TV shell's.
pub fn translator(lang: Lang) -> Result<Translator, ParseError> {
    let mut tr = Translator::new(lang);
    tr.add_part(&PART)?;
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
    fn every_language_has_the_keys_of_arabic_and_every_key_of_the_code() {
        let reference = keys(SOURCES[0].1);
        for (lang, source) in SOURCES {
            assert_eq!(keys(source), reference, "{lang:?}");
            assert!(translator(lang).is_ok(), "{lang:?}");
        }
        for tile in crate::model::known_tiles() {
            assert!(
                reference.contains(&tile.name_key().as_str()),
                "{}",
                tile.app
            );
        }
        for key in crate::view::KEYS {
            assert!(reference.contains(&key), "{key}");
        }
    }
}
