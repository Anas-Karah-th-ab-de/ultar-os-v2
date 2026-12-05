//! The few words the compositor draws itself – "Ultar asks" over a system dialog and the
//! origin badges of title bars – from its catalogs (`locales/*.ftl`, Arabic first; Arabic and
//! English built in, every other language from its pack, [`crate::msg::PART`]).

use crate::decor_marks::Badge;
use ultar_i18n::{Lang, Translator};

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
        Labels {
            tr: crate::msg::translator(lang),
        }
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
        const CATALOGS: [(&str, &str); 3] = [
            ("ar", include_str!("../locales/ar.ftl")),
            ("en", include_str!("../locales/en.ftl")),
            ("de", include_str!("../locales/de.ftl")),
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
        // German comes as a pack: its catalog carries the words
        let mut de = Translator::empty(Lang::De);
        de.add_source(Lang::De, CATALOGS[2].1).unwrap();
        de.set_lang(Lang::De);
        assert_eq!(de.t(Label::SecureAsks.key()), "Ultar fragt");
        assert_eq!(
            Labels::new(Lang::En).text(Label::Badge(Badge::Helper)),
            "Helper"
        );
    }
}
