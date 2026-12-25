//! Languages, text direction and logical layout sides.

use alloc::vec::Vec;
use core::fmt;
use core::str::FromStr;

use crate::langinfo::LangInfo;
use crate::registry;

/// A language of Ultar OS: a small copyable handle into the language registry ([`crate::registry`]).
///
/// What a language *is* – tag, own name, direction, script, plural rule, separators, first weekday –
/// is data from its `lang.toml` ([`crate::langinfo::LangInfo`]), never decided by matching on the
/// handle. Arabic and English are built in; every other language (German too) comes as a language
/// pack (`docs/archiv/integration/sprachpakete.md`). The constants [`Lang::Ar`], [`Lang::En`] and
/// [`Lang::De`] stay for existing callers; outside this crate they must not be used to branch
/// (rule R10 of `ultar-check`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Lang(u16);

/// Base direction of text and layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Right-to-left (Arabic).
    Rtl,
    /// Left-to-right (English, German).
    Ltr,
}

/// A logical layout side. UI code uses these instead of left/right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// The side where a line of text begins.
    Start,
    /// The side where a line of text ends.
    End,
}

/// A physical side of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhysicalSide {
    /// The left edge.
    Left,
    /// The right edge.
    Right,
}

/// Error returned when a text does not name a supported language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownLangError;

impl fmt::Display for UnknownLangError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown language")
    }
}

impl core::error::Error for UnknownLangError {}

impl UnknownLangError {
    /// Message key that describes this error in the catalogs.
    pub const fn message_key(self) -> &'static str {
        "i18n.error.unknown_lang"
    }
}

#[allow(non_upper_case_globals)]
impl Lang {
    /// Arabic (Modern Standard Arabic) – reference language, built in.
    pub const Ar: Lang = Lang(0);
    /// English – built in, first fallback of every other language.
    pub const En: Lang = Lang(1);
    /// German – shipped as a language pack; the constant stays for existing callers.
    pub const De: Lang = Lang(2);

    /// The languages that have a constant, reference language first. Pickers list
    /// [`Lang::available`] instead.
    pub const ALL: [Lang; 3] = [Lang::Ar, Lang::En, Lang::De];
    /// The languages whose catalogs are part of every program (the last-resort fallback).
    pub const BUILT_IN: [Lang; 2] = [Lang::Ar, Lang::En];

    /// The handle of registry slot `index` (only the registry hands out new slots).
    #[cfg_attr(not(feature = "std"), allow(dead_code))]
    pub(crate) const fn from_index(index: u16) -> Lang {
        Lang(index)
    }

    /// Parses a language tag or POSIX locale name such as `ar`, `ar_SY.UTF-8`, `en-US`, `de_DE@euro`
    /// or `fa-IR` against the languages that are available now (built in or installed as a pack).
    ///
    /// Returns `None` for anything else (including `C`, `POSIX` and removed packs).
    pub fn parse(text: &str) -> Option<Lang> {
        registry::find(text)
    }

    /// The data of the language (from its `lang.toml`, or built in).
    pub fn info(self) -> &'static LangInfo {
        registry::info(self)
    }

    /// BCP-47 tag (`ar`, `en`, `de`, `fa`, `ku-Arab` …).
    pub fn code(self) -> &'static str {
        self.info().tag
    }

    /// Default POSIX locale name handed to child processes and compatibility layers.
    pub fn locale(self) -> &'static str {
        self.info().locale
    }

    /// The language's own name, for language pickers.
    pub fn native_name(self) -> &'static str {
        self.info().name
    }

    /// Base direction of the language.
    pub fn direction(self) -> Direction {
        self.info().direction
    }

    /// `true` for right-to-left languages (layout is mirrored).
    pub fn is_rtl(self) -> bool {
        self.direction().is_rtl()
    }

    /// The script the language is written in (ISO 15924, `Arab`, `Latn`, `Cyrl` …).
    pub fn script(self) -> &'static str {
        self.info().script
    }

    /// `true` if the language is written in the Arabic script (Arabic, Persian, Urdu, Kurdish
    /// Sorani …): text metrics, line height and weights follow the script, not the language.
    pub fn is_arabic_script(self) -> bool {
        self.script() == "Arab"
    }

    /// Picks the value for this language from per-language data given as `(tag, value)` pairs,
    /// along the fallback chain: the language, English, Arabic, then the first pair.
    pub fn pick<T: Copy>(self, options: &[(&str, T)]) -> Option<T> {
        let by_tag = |tag: &str| {
            options
                .iter()
                .find(|(t, _)| t.eq_ignore_ascii_case(tag))
                .map(|(_, value)| *value)
        };
        by_tag(self.code())
            .or_else(|| by_tag(Lang::En.code()))
            .or_else(|| by_tag(Lang::Ar.code()))
            .or_else(|| options.first().map(|(_, value)| *value))
    }

    /// `true` if the catalogs of the language are part of every program.
    pub fn is_built_in(self) -> bool {
        self.0 < 2
    }

    /// `true` if the language can be chosen now (built in, or its pack is installed).
    pub fn is_available(self) -> bool {
        registry::is_available(self)
    }

    /// Every language that can be chosen now, Arabic first, then English, then packs by tag.
    pub fn available() -> Vec<Lang> {
        registry::available()
    }

    /// Stable index into per-language tables (0 = Arabic, 1 = English, 2 = German, then packs in
    /// the order they were registered in this process).
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// The language itself if it is available, otherwise English (the fallback chain's next step).
    pub fn or_fallback(self) -> Lang {
        if self.is_available() {
            self
        } else {
            Lang::En
        }
    }

    /// Returns the first value that names an available language.
    ///
    /// Callers pass candidate settings in priority order (for example `ULTAR_LANG`, `LC_ALL`,
    /// `LC_MESSAGES`, `LANG`, then the stored system setting).
    pub fn from_candidates<'a, I>(candidates: I) -> Option<Lang>
    where
        I: IntoIterator<Item = &'a str>,
    {
        candidates.into_iter().find_map(Lang::parse)
    }

    /// Detects the language from `ULTAR_LANG`, `LC_ALL`, `LC_MESSAGES` and `LANG` (in this order).
    ///
    /// Falls back to Arabic, the reference language.
    #[cfg(feature = "std")]
    pub fn from_env() -> Lang {
        ["ULTAR_LANG", "LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|name| std::env::var(name).ok())
            .find_map(|value| Lang::parse(&value))
            .unwrap_or_default()
    }
}

impl FromStr for Lang {
    type Err = UnknownLangError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Lang::parse(text).ok_or(UnknownLangError)
    }
}

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Base direction of a language (free-function form of [`Lang::direction`]).
pub fn direction(lang: Lang) -> Direction {
    lang.direction()
}

impl Direction {
    /// `true` for right-to-left.
    pub const fn is_rtl(self) -> bool {
        matches!(self, Direction::Rtl)
    }

    /// The opposite direction.
    pub const fn opposite(self) -> Direction {
        match self {
            Direction::Rtl => Direction::Ltr,
            Direction::Ltr => Direction::Rtl,
        }
    }

    /// Value of the HTML/CSS `dir` attribute (`rtl` or `ltr`), used by the web administration.
    pub const fn html_dir(self) -> &'static str {
        match self {
            Direction::Rtl => "rtl",
            Direction::Ltr => "ltr",
        }
    }
}

impl Side {
    /// Resolves the logical side to a physical side for the given direction.
    pub const fn resolve(self, direction: Direction) -> PhysicalSide {
        match (self, direction) {
            (Side::Start, Direction::Ltr) | (Side::End, Direction::Rtl) => PhysicalSide::Left,
            (Side::Start, Direction::Rtl) | (Side::End, Direction::Ltr) => PhysicalSide::Right,
        }
    }

    /// Resolves the logical side for the base direction of a language.
    pub fn resolve_for(self, lang: Lang) -> PhysicalSide {
        self.resolve(lang.direction())
    }

    /// The opposite logical side.
    pub const fn opposite(self) -> Side {
        match self {
            Side::Start => Side::End,
            Side::End => Side::Start,
        }
    }
}

impl PhysicalSide {
    /// Converts a physical side back to the logical side for the given direction.
    pub const fn to_logical(self, direction: Direction) -> Side {
        match (self, direction) {
            (PhysicalSide::Left, Direction::Ltr) | (PhysicalSide::Right, Direction::Rtl) => {
                Side::Start
            }
            (PhysicalSide::Left, Direction::Rtl) | (PhysicalSide::Right, Direction::Ltr) => {
                Side::End
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tags_and_locales() {
        assert_eq!(Lang::parse("ar"), Some(Lang::Ar));
        assert_eq!(Lang::parse("ar_SY.UTF-8"), Some(Lang::Ar));
        assert_eq!(Lang::parse("AR-sy"), Some(Lang::Ar));
        assert_eq!(Lang::parse(" \"en\" "), Some(Lang::En));
        assert_eq!(Lang::parse("en_US"), Some(Lang::En));
        assert_eq!(Lang::parse("de_DE@euro"), Some(Lang::De));
        assert_eq!(Lang::parse("deu"), Some(Lang::De));
        assert_eq!(Lang::parse("C"), None);
        assert_eq!(Lang::parse("POSIX"), None);
        assert_eq!(Lang::parse(""), None);
        assert_eq!(Lang::parse("arabic"), None);
        assert_eq!(Lang::parse("fr_FR.UTF-8"), None);
    }

    #[test]
    fn from_str_and_display() {
        assert_eq!("de".parse::<Lang>(), Ok(Lang::De));
        assert_eq!("xx".parse::<Lang>(), Err(UnknownLangError));
        assert_eq!(UnknownLangError.message_key(), "i18n.error.unknown_lang");
        assert_eq!(alloc::format!("{}", Lang::Ar), "ar");
        assert_eq!(alloc::format!("{UnknownLangError}"), "unknown language");
    }

    #[test]
    fn codes_names_and_indices() {
        assert_eq!(Lang::default(), Lang::Ar);
        assert_eq!(Lang::ALL[0], Lang::Ar);
        for (i, lang) in Lang::ALL.iter().enumerate() {
            assert_eq!(lang.index(), i);
            assert_eq!(Lang::parse(lang.code()), Some(*lang));
            assert_eq!(Lang::parse(lang.locale()), Some(*lang));
            assert!(!lang.native_name().is_empty());
        }
    }

    #[test]
    fn candidates_in_priority_order() {
        assert_eq!(
            Lang::from_candidates(["C", "", "de_DE", "en"]),
            Some(Lang::De)
        );
        assert_eq!(Lang::from_candidates(["C", "POSIX"]), None);
        assert_eq!(Lang::from_candidates([]), None);
    }

    #[test]
    fn data_is_picked_along_the_fallback_chain() {
        let names = [("ar", "عربي"), ("en", "English"), ("de", "Deutsch")];
        assert_eq!(Lang::Ar.pick(&names), Some("عربي"));
        assert_eq!(Lang::De.pick(&names), Some("Deutsch"));
        assert_eq!(Lang::De.pick(&names[..2]), Some("English"));
        assert_eq!(Lang::En.pick(&[("ar", 1)]), Some(1));
        assert_eq!(Lang::En.pick::<u8>(&[]), None);
        assert!(Lang::Ar.is_arabic_script());
        assert!(!Lang::En.is_arabic_script());
        assert!(Lang::Ar.is_rtl() && !Lang::De.is_rtl());
    }

    #[test]
    fn directions() {
        assert_eq!(direction(Lang::Ar), Direction::Rtl);
        assert_eq!(direction(Lang::En), Direction::Ltr);
        assert_eq!(direction(Lang::De), Direction::Ltr);
        assert!(Direction::Rtl.is_rtl());
        assert!(!Direction::Ltr.is_rtl());
        assert_eq!(Direction::Rtl.opposite(), Direction::Ltr);
        assert_eq!(Direction::Ltr.opposite(), Direction::Rtl);
        assert_eq!(Direction::Rtl.html_dir(), "rtl");
        assert_eq!(Direction::Ltr.html_dir(), "ltr");
    }

    #[test]
    fn logical_sides_resolve() {
        assert_eq!(Side::Start.resolve(Direction::Ltr), PhysicalSide::Left);
        assert_eq!(Side::Start.resolve(Direction::Rtl), PhysicalSide::Right);
        assert_eq!(Side::End.resolve(Direction::Ltr), PhysicalSide::Right);
        assert_eq!(Side::End.resolve(Direction::Rtl), PhysicalSide::Left);
        assert_eq!(Side::Start.resolve_for(Lang::Ar), PhysicalSide::Right);
        assert_eq!(Side::Start.resolve_for(Lang::De), PhysicalSide::Left);
        assert_eq!(Side::Start.opposite(), Side::End);
        assert_eq!(Side::End.opposite(), Side::Start);
        for dir in [Direction::Ltr, Direction::Rtl] {
            for side in [Side::Start, Side::End] {
                assert_eq!(side.resolve(dir).to_logical(dir), side);
            }
        }
    }
}
