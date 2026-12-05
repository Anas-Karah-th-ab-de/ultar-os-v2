//! The dialog's texts (`locales/*.ftl`, Arabic first) in one translator.

use ultar_i18n::{Lang, Part, Translator};

/// The dialog's catalogs: Arabic and English built in, every other language from the part
/// of the same name in its language pack.
pub const PART: Part = ultar_i18n::part!();

/// The built-in catalog source of the dialog for `lang` (`None`: it comes from a pack).
pub fn source(lang: Lang) -> Option<&'static str> {
    PART.built_in(lang)
}

/// A translator in `lang` with the catalogs of every language (fallback order of
/// `ultar-i18n`).
pub fn translator(lang: Lang) -> Translator {
    let mut tr = Translator::new(lang);
    // The catalogs are part of the binary and tested; a parse error leaves keys visible.
    let _ = tr.add_part(&PART);
    tr
}
