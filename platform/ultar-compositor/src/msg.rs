//! Operator-facing lines of the `ultar-compositor` program: keys of the catalogs in `locales/`
//! (Arabic first), read through an `ultar-i18n` translator. Logic uses [`MsgKey`]; the text
//! lives only in the catalogs, every language other than Arabic and English in its pack.

use ultar_i18n::{Arg, Lang, Part, Translator};

/// The part's catalogs: Arabic and English built in, every other language from the part of
/// the same name in its language pack.
pub const PART: Part = ultar_i18n::part!();

/// Everything the program prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgKey {
    /// How to call the program.
    Usage,
    /// Serving clients on the socket named after the message.
    Listening,
    /// The command line could not be understood.
    BadArguments,
    /// No display could be opened.
    NoDisplay,
    /// The socket could not be created.
    BindFailed,
    /// The rights file was refused.
    RightsRejected,
    /// The service runtime could not start.
    StartFailed,
}

impl MsgKey {
    /// Every message.
    pub const ALL: [MsgKey; 7] = [
        MsgKey::Usage,
        MsgKey::Listening,
        MsgKey::BadArguments,
        MsgKey::NoDisplay,
        MsgKey::BindFailed,
        MsgKey::RightsRejected,
        MsgKey::StartFailed,
    ];

    /// The catalog key of the message.
    pub const fn key(self) -> &'static str {
        match self {
            MsgKey::Usage => "compositor.usage",
            MsgKey::Listening => "compositor.listening",
            MsgKey::BadArguments => "compositor.bad_arguments",
            MsgKey::NoDisplay => "compositor.no_display",
            MsgKey::BindFailed => "compositor.bind_failed",
            MsgKey::RightsRejected => "compositor.rights_rejected",
            MsgKey::StartFailed => "compositor.start_failed",
        }
    }
}

/// A translator for `lang` with the program's catalogs (a catalog that cannot be read leaves
/// the keys visible; the tests check every catalog).
pub fn translator(lang: Lang) -> Translator {
    let mut tr = Translator::empty(lang);
    let _ = tr.add_part(&PART);
    tr
}

/// The text of a message in a language (fallback chain: the language, English, Arabic).
pub fn text(key: MsgKey, lang: Lang) -> String {
    translator(lang).t(key.key()).into_owned()
}

/// The line printed once the socket is served.
pub fn listening(lang: Lang, path: &str) -> String {
    translator(lang).t_args(MsgKey::Listening.key(), &[("path", Arg::Str(path))])
}

#[cfg(test)]
mod tests {
    use super::*;

    const DE: &str = include_str!("../locales/de.ftl");

    fn is_arabic(text: &str) -> bool {
        text.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c))
    }

    #[test]
    fn every_message_exists_in_arabic_and_english_and_the_german_pack() {
        let german = ultar_i18n::Catalog::parse(DE).unwrap();
        for key in MsgKey::ALL {
            let ar = text(key, Lang::Ar);
            assert!(is_arabic(&ar), "{key:?}");
            let en = text(key, Lang::En);
            assert_ne!(en, key.key(), "{key:?}");
            assert!(!is_arabic(&en), "{key:?}");
            assert!(german.contains(key.key()), "{key:?}");
        }
        assert!(listening(Lang::En, "/run/ultar/ui").contains("/run/ultar/ui"));
        assert!(text(MsgKey::Usage, Lang::En).contains("--lang TAG"));
    }

    #[test]
    fn a_pack_language_without_the_part_falls_back_to_english() {
        // a language whose pack has no `ultar-compositor.ftl` never prints a key
        let unknown = Lang::parse("xx-none").unwrap_or(Lang::En);
        assert_eq!(text(MsgKey::NoDisplay, unknown), "no display");
    }
}
