//! The few words the compositor draws itself – "Ultar asks" over a system dialog and the
//! origin badges of title bars – from its catalogs (`locales/*.ftl`, Arabic first).

use crate::decor_marks::Badge;
use ultar_i18n::{Lang, Translator};

const CATALOGS: [(Lang, &str); 3] = [
    (Lang::Ar, include_str!("../locales/ar.ftl")),
    (Lang::En, include_str!("../locales/en.ftl")),
    (Lang::De, include_str!("../locales/de.ftl")),
];

/// A word of the compositor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Label {
    /// The header of the security frame of a system dialog.
    SecureAsks,
    /// The badge of a window.
    Badge(Badge),
}

impl Label {
    /// Its catalog key.
    pub const fn key(self) -> &'static str {
        match self {
            Label::SecureAsks => "compositor.secure.asks",
            Label::Badge(Badge::Android) => "compositor.origin.android",
            Label::Badge(Badge::Windows) => "compositor.origin.windows",
            Label::Badge(Badge::Linux) => "compositor.origin.linux",
            Label::Badge(Badge::Helper) => "compositor.origin.helper",
        }
    }
}

/// The compositor's catalogs in one language.
#[derive(Debug)]
pub struct Labels {
    tr: Translator,
}

impl Labels {
    /// The words in `lang` (a catalog that does not parse adds nothing: the translator falls
    /// back to the other languages, never to the key).
    pub fn new(lang: Lang) -> Labels {
        let mut tr = Translator::empty(lang);
        for (lang, source) in CATALOGS {
            let _ = tr.add_source(lang, source);
        }
        tr.set_lang(lang);
        Labels { tr }
    }

    /// The text of `label`.
    pub fn text(&self, label: Label) -> String {
        self.tr.t(label.key()).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_label_exists_in_every_language_arabic_first() {
        let all = [
            Label::SecureAsks,
            Label::Badge(Badge::Android),
            Label::Badge(Badge::Windows),
            Label::Badge(Badge::Linux),
            Label::Badge(Badge::Helper),
        ];
        for (lang, source) in CATALOGS {
            let catalog = ultar_i18n::Catalog::parse(source).unwrap();
            for label in all {
                assert!(catalog.contains(label.key()), "{lang:?}: {}", label.key());
            }
        }
        let ar = Labels::new(Lang::Ar);
        assert!(ar
            .text(Label::SecureAsks)
            .chars()
            .any(|c| ('\u{600}'..='\u{6ff}').contains(&c)));
        assert_eq!(Labels::new(Lang::De).text(Label::SecureAsks), "Ultar fragt");
        assert_eq!(
            Labels::new(Lang::En).text(Label::Badge(Badge::Helper)),
            "Helper"
        );
    }
}
