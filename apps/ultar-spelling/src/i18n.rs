//! The question's texts (`locales/*.ftl`, Arabic first); an app adds them to its own.

use ultar_i18n::{Lang, Part, Translator};

/// The question's catalogs: Arabic and English built in, every other language from the part of
/// the same name in its language pack.
pub const PART: Part = ultar_i18n::part!();

/// The built-in catalog source for `lang` (`None`: it comes from a pack).
pub fn source(lang: Lang) -> Option<&'static str> {
    PART.built_in(lang)
}

/// Adds the texts to an app's translator.
pub fn add_to(tr: &mut Translator) {
    // The catalogs are part of the library and tested; a parse error leaves keys visible.
    let _ = tr.add_part(&PART);
}
