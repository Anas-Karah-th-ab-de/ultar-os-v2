//! The app's texts (`locales/*.ftl`, Arabic first) in one translator with the toolkit's.

use ultar_i18n::{Lang, Part, Translator};

/// The app's catalogs: Arabic and English built in, every other language from the part
/// of the same name in its language pack.
pub const PART: Part = ultar_i18n::part!();

/// The built-in catalog source of the app for `lang` (`None`: it comes from a pack).
pub fn source(lang: Lang) -> Option<&'static str> {
    PART.built_in(lang)
}

/// A translator in `lang` with the app's catalogs of every language.
pub fn translator(lang: Lang) -> Translator {
    let mut tr = Translator::new(lang);
    // Compiled in and tested (tests/texts.rs); a parse error would leave keys visible.
    let _ = tr.add_part(&PART);
    tr
}
