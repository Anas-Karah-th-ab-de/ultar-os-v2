//! The kit's own words (`locales/*.ftl`, Arabic first): what the standard documents and the
//! screens made from a sheet are called.

use ultar_i18n::{Lang, Part, Translator};

/// The kit's catalogs: Arabic and English built in, every other language from the part
/// of the same name in its language pack.
pub const PART: Part = ultar_i18n::part!();

/// The built-in catalog source of the kit for `lang` (`None`: it comes from a pack).
pub fn source(lang: Lang) -> Option<&'static str> {
    PART.built_in(lang)
}

/// A translator in `lang` with the kit's catalogs of every language.
pub fn translator(lang: Lang) -> Translator {
    let mut tr = Translator::new(lang);
    // The catalogs are part of the library and tested; a parse error keeps keys visible.
    let _ = tr.add_part(&PART);
    tr
}
