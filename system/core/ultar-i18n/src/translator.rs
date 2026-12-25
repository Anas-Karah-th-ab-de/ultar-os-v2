//! The translator: looks up messages with the fallback chain
//! *requested language → English → Arabic*.

use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use crate::catalog::Catalog;
use crate::embedded;
use crate::error::ParseError;
use crate::lang::{Direction, Lang, PhysicalSide, Side};
use crate::packs::{self, Part};
use crate::pattern::{Arg, Message};

/// Translates message keys into text of the current language.
///
/// A translator holds one catalog per language. [`Translator::new`] starts with the built-in base
/// catalogs (Arabic, English) and the base part of the current language's pack; programs add their
/// parts with [`Translator::add_part`] (built-in Arabic and English, everything else from packs).
///
/// A key is looked up in the current language, then in English, then in Arabic, the complete
/// reference. Only a key that is missing even in Arabic – a programming error the catalog tests
/// catch – is shown as itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Translator {
    lang: Lang,
    catalogs: BTreeMap<Lang, Catalog>,
    parts: Vec<Part>,
    /// Pack languages whose parts were read.
    from_packs: BTreeSet<Lang>,
}

impl Translator {
    /// Creates a translator for `lang` with the built-in base catalogs and, for a pack language,
    /// the base texts of its pack.
    pub fn new(lang: Lang) -> Translator {
        let mut translator = Translator::empty(lang);
        for each in Lang::BUILT_IN {
            // The embedded catalogs are verified by the crate's tests; a failure leaves the
            // language empty and the fallback chain still yields the other built-in language.
            translator
                .catalogs
                .insert(each, embedded::catalog(each).unwrap_or_default());
        }
        translator.parts.push(embedded::PART);
        translator.parts.push(embedded::BRAND_PART);
        if !lang.is_built_in() {
            translator.add_catalog(lang, embedded::catalog(lang).unwrap_or_default());
        }
        translator.load_packs(lang);
        translator
    }

    /// Creates a translator without any messages (for tests and special tools).
    pub fn empty(lang: Lang) -> Translator {
        Translator {
            lang,
            ..Translator::default()
        }
    }

    /// The current language.
    pub const fn lang(&self) -> Lang {
        self.lang
    }

    /// Switches the current language; a pack language's parts are read on first use, after that
    /// switching is cheap.
    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
        self.load_packs(lang);
    }

    /// Reads the packs again (after a pack was installed or removed and
    /// [`crate::registry::rescan`] ran). Texts of a removed pack disappear, so its keys fall back
    /// to English and Arabic; texts added with [`Translator::add_source`] for pack languages are
    /// dropped too.
    pub fn reload(&mut self) {
        let languages: Vec<Lang> = core::mem::take(&mut self.from_packs).into_iter().collect();
        for lang in languages {
            self.catalogs.remove(&lang);
            if lang == self.lang {
                self.add_catalog(lang, embedded::catalog(lang).unwrap_or_default());
            }
        }
        self.load_packs(self.lang);
    }

    fn load_packs(&mut self, lang: Lang) {
        if lang.is_built_in() || !self.from_packs.insert(lang) {
            return;
        }
        for part in self.parts.clone() {
            self.load_pack_part(lang, &part);
        }
    }

    fn load_pack_part(&mut self, lang: Lang, part: &Part) {
        if let Some(catalog) = packs::pack_catalog(lang, part) {
            self.add_catalog(lang, catalog);
        }
    }

    /// Adds a program part: its built-in Arabic and English catalogs, and its file in the pack of
    /// every pack language in use.
    pub fn add_part(&mut self, part: &Part) -> Result<(), ParseError> {
        self.add_source(Lang::Ar, part.ar)?;
        self.add_source(Lang::En, part.en)?;
        if !self.parts.contains(part) {
            self.parts.push(*part);
            let languages: Vec<Lang> = self.from_packs.iter().copied().collect();
            for lang in languages {
                self.load_pack_part(lang, part);
            }
        }
        self.load_packs(self.lang);
        Ok(())
    }

    /// Base direction of the current language.
    pub fn direction(&self) -> Direction {
        self.lang.direction()
    }

    /// Resolves a logical layout side for the current language.
    pub fn side(&self, side: Side) -> PhysicalSide {
        side.resolve(self.lang.direction())
    }

    /// The catalog of a language (empty if nothing was loaded for it).
    pub fn catalog(&self, lang: Lang) -> &Catalog {
        static EMPTY: Catalog = Catalog::new();
        self.catalogs.get(&lang).unwrap_or(&EMPTY)
    }

    /// Merges a catalog into the messages of `lang`; existing keys are replaced.
    pub fn add_catalog(&mut self, lang: Lang, catalog: Catalog) {
        self.catalogs.entry(lang).or_default().merge(catalog);
    }

    /// Parses `source` and merges it into the messages of `lang`.
    pub fn add_source(&mut self, lang: Lang, source: &str) -> Result<(), ParseError> {
        self.add_catalog(lang, Catalog::parse(source)?);
        Ok(())
    }

    /// Parses an app catalog and merges it under `namespace` (`title` → `<namespace>.title`).
    pub fn add_namespaced_source(
        &mut self,
        lang: Lang,
        namespace: &str,
        source: &str,
    ) -> Result<(), ParseError> {
        self.add_catalog(lang, Catalog::parse_namespaced(namespace, source)?);
        Ok(())
    }

    /// The languages a key is looked up in, in order: current, English, Arabic.
    pub fn chain(&self) -> impl Iterator<Item = Lang> + '_ {
        [self.lang, Lang::En, Lang::Ar]
            .into_iter()
            .enumerate()
            .filter(|(i, lang)| *i == 0 || *lang != self.lang)
            .map(|(_, lang)| lang)
    }

    /// Finds the message for `key` along the fallback chain; a month has the name the person
    /// chose (`session`).
    ///
    /// Returns the language in which it was found, so plural rules match the text.
    pub fn lookup(&self, key: &str) -> Option<(Lang, &Message)> {
        #[cfg(feature = "std")]
        if let Some(named) = crate::session::month_key(key) {
            return self.find(&named).or_else(|| self.find(key));
        }
        self.find(key)
    }

    fn find(&self, key: &str) -> Option<(Lang, &Message)> {
        self.chain()
            .find_map(|lang| self.catalog(lang).get(key).map(|message| (lang, message)))
    }

    /// `true` if `key` can be translated (in the current language or a fallback).
    pub fn has(&self, key: &str) -> bool {
        #[cfg(feature = "std")]
        if crate::session::clock_of(key).is_some() {
            return true;
        }
        self.lookup(key).is_some()
    }

    /// Translates `key` along the fallback chain; only a key unknown even in Arabic is returned
    /// as itself.
    ///
    /// Messages without placeholders are returned without allocating. A time of day has a key of
    /// its own (`session::clock_key`).
    pub fn t<'a>(&'a self, key: &'a str) -> Cow<'a, str> {
        #[cfg(feature = "std")]
        if let Some(minute) = crate::session::clock_of(key) {
            return Cow::Owned(crate::session::clock(minute, self));
        }
        match self.lookup(key) {
            None => Cow::Borrowed(key),
            Some((lang, message)) => match message.as_static_text() {
                Some(text) => Cow::Borrowed(text),
                None => Cow::Owned(message.format(lang, &[])),
            },
        }
    }

    /// Translates `key` and fills in the arguments, along the fallback chain.
    ///
    /// Numbers select the plural form of the language in which the message was found.
    pub fn t_args(&self, key: &str, args: &[(&str, Arg<'_>)]) -> String {
        match self.lookup(key) {
            None => String::from(key),
            Some((lang, message)) => message.format(lang, args),
        }
    }

    /// Like [`Translator::t`], but `None` if the key is unknown everywhere.
    pub fn try_t<'a>(&'a self, key: &'a str) -> Option<Cow<'a, str>> {
        self.has(key).then(|| self.t(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    fn sample() -> Translator {
        let mut tr = Translator::empty(Lang::De);
        tr.add_source(
            Lang::Ar,
            "a = ألف\nonly_ar = عربي فقط\nn = {n -> [two] اثنان *[other] {n}}\n",
        )
        .unwrap();
        tr.add_source(Lang::De, "a = A-de\nhi = Hallo {name}\n")
            .unwrap();
        tr.add_source(Lang::En, "a = A-en\nonly_en = English only\n")
            .unwrap();
        tr
    }

    #[test]
    fn fallback_chain_is_requested_then_english_then_arabic() {
        let tr = sample();
        assert_eq!(tr.t("a"), "A-de");
        assert_eq!(tr.t("only_ar"), "عربي فقط");
        assert_eq!(tr.t("only_en"), "English only");
        assert_eq!(tr.t("missing.key"), "missing.key");
        assert_eq!(
            tr.t_args("missing.key", &[("x", Arg::Int(1))]),
            "missing.key"
        );
        assert!(tr.has("only_ar"));
        assert!(tr.has("only_en"));
        assert_eq!(tr.try_t("missing.key"), None);
        assert_eq!(tr.try_t("a").as_deref(), Some("A-de"));
        assert_eq!(
            tr.chain().collect::<Vec<_>>(),
            [Lang::De, Lang::En, Lang::Ar]
        );
        let ar = Translator::empty(Lang::Ar);
        assert_eq!(ar.chain().collect::<Vec<_>>(), [Lang::Ar, Lang::En]);
    }

    #[test]
    fn fallback_uses_plural_rules_of_the_found_language() {
        let tr = sample();
        assert_eq!(tr.lookup("n").map(|(lang, _)| lang), Some(Lang::Ar));
        assert_eq!(tr.t_args("n", &[("n", Arg::Int(2))]), "اثنان");
        assert_eq!(tr.t_args("n", &[("n", Arg::Int(7))]), "7");
    }

    #[test]
    fn static_messages_do_not_allocate() {
        let tr = sample();
        assert!(matches!(tr.t("a"), Cow::Borrowed(_)));
        assert!(matches!(tr.t("nope"), Cow::Borrowed(_)));
        assert!(matches!(tr.t("hi"), Cow::Owned(_)));
        assert_eq!(tr.t("hi"), "Hallo {name}");
        assert_eq!(tr.t_args("hi", &[("name", Arg::Str("Anas"))]), "Hallo Anas");
    }

    #[test]
    fn language_switch_and_direction() {
        let mut tr = sample();
        assert_eq!(tr.lang(), Lang::De);
        assert_eq!(tr.direction(), Direction::Ltr);
        assert_eq!(tr.side(Side::Start), PhysicalSide::Left);
        tr.set_lang(Lang::Ar);
        assert_eq!(tr.t("a"), "ألف");
        assert_eq!(tr.direction(), Direction::Rtl);
        assert_eq!(tr.side(Side::Start), PhysicalSide::Right);
        tr.set_lang(Lang::En);
        assert_eq!(tr.t("a"), "A-en");
    }

    #[test]
    fn app_catalogs_are_namespaced_and_override() {
        let mut tr = Translator::new(Lang::En);
        tr.add_namespaced_source(Lang::En, "apps.notes", "title = Notes\n")
            .unwrap();
        tr.add_namespaced_source(
            Lang::Ar,
            "apps.notes",
            "title = الملاحظات\nempty = لا ملاحظات\n",
        )
        .unwrap();
        assert_eq!(tr.t("apps.notes.title"), "Notes");
        assert_eq!(tr.t("apps.notes.empty"), "لا ملاحظات");
        assert_eq!(tr.t("action.cancel"), "Cancel");
        tr.add_source(Lang::En, "action.cancel = Abort\n").unwrap();
        assert_eq!(tr.t("action.cancel"), "Abort");
        assert!(tr.add_source(Lang::En, "broken").is_err());
        assert!(tr
            .add_namespaced_source(Lang::En, "bad ns", "a = b")
            .is_err());
        assert!(tr.catalog(Lang::Ar).contains("apps.notes.empty"));
    }

    #[test]
    fn default_translator_is_arabic_and_empty() {
        let tr = Translator::default();
        assert_eq!(tr.lang(), Lang::Ar);
        assert!(tr.catalog(Lang::Ar).is_empty());
        assert_eq!(Translator::empty(Lang::Ar), tr);
    }
}
