//! The app's texts (`locales/*.ftl`, Arabic first) and the toolkit's, in one translator.

use ultar_i18n::{Lang, Part, Translator};

/// The app's catalogs: Arabic and English built in, every other language from the part
/// of the same name in its language pack.
pub const PART: Part = ultar_i18n::part!();

/// The built-in catalog source of the app for `lang` (`None`: it comes from a pack).
pub fn source(lang: Lang) -> Option<&'static str> {
    PART.built_in(lang)
}

/// A translator in `lang` with the app's catalogs of every language (the fallback order of
/// `ultar-i18n`).
pub fn translator(lang: Lang) -> Translator {
    let mut tr = Translator::new(lang);
    // The catalogs are part of the binary and tested; a parse error keeps keys visible.
    let _ = tr.add_part(&PART);
    ultar_printing::i18n::add_to(&mut tr);
    ultar_textscan::i18n::add_to(&mut tr);
    tr
}
