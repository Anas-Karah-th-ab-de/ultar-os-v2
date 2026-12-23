//! Message tables for the command line output of `ultar-busd`.
//!
//! Operator-facing lines of the broker (and of `ultar-init`, `ultar-launcher`, `ultar-logd`,
//! which share [`language`] and [`operator_text`]) live here: keys in the logic, text in the
//! catalogs (`locales/busd`), Arabic first, German and every further language from its pack. The
//! texts that come with a contract and reach the surfaces are catalog parts instead
//! (`messages::agent::PART`, `messages::foreign::PART`).

use ultar_i18n::{Part, Translator};

pub use ultar_i18n::Lang;

/// The language of the operator lines for a locale tag such as `de_DE.UTF-8` or `en`: any
/// language that is built in or installed; anything else is Arabic, the reference.
pub fn lang_of(tag: &str) -> Lang {
    Lang::parse(tag).unwrap_or_default()
}

/// `--lang` wherever it stands on the command line (also when the rest cannot be parsed),
/// else the environment (`ULTAR_LANG`, `LC_ALL`, `LC_MESSAGES`, `LANG`).
pub fn language(words: &[String]) -> Lang {
    words
        .iter()
        .position(|word| word == "--lang")
        .and_then(|index| words.get(index + 1))
        .map_or_else(Lang::from_env, |tag| lang_of(tag))
}

/// The text `key` of `part` in `lang`; a text the language's pack lacks is English. Read anew
/// each time: a program says a handful of such lines in its life.
pub fn operator_text(part: &Part, lang: Lang, key: &str) -> String {
    let mut translator = Translator::empty(lang);
    // the built-in catalogs are checked by the tests
    let _ = translator.add_part(part);
    translator.t(key).into_owned()
}

/// Everything `ultar-busd` can say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MsgKey {
    /// How to call the program.
    Usage,
    /// The broker serves the socket named after the message.
    Listening,
    /// The command line could not be understood.
    BadArguments,
    /// Neither a policy file nor `--allow-all` was given.
    PolicyRequired,
    /// The policy file was rejected; details follow.
    PolicyRejected,
    /// The broker could not start; details follow.
    StartFailed,
    /// Warning that every client may do everything.
    AllowAllWarning,
    /// `--policy` and `--allow-all` were given together.
    PolicyConflict,
    /// The kernel does not report peer credentials; a credential listener
    /// cannot identify anybody.
    CredentialsUnsupported,
    /// The uid map file was rejected; details follow.
    UidMapRejected,
    /// The token file was rejected; details follow.
    TokenFileRejected,
    /// The process runs as root without `--allow-root`.
    RootRefused,
    /// The self-limits could not be applied; details follow.
    HardeningFailed,
    /// Something that is not a socket lies at a socket path.
    PathNotSocket,
    /// The broker stopped.
    Stopped,
    /// The listeners' connection bounds need more descriptors or threads
    /// than the process may have; details follow.
    LimitsTooSmall,
}

impl MsgKey {
    /// All keys, for completeness checks.
    pub const ALL: [MsgKey; 16] = [
        MsgKey::Usage,
        MsgKey::Listening,
        MsgKey::BadArguments,
        MsgKey::PolicyRequired,
        MsgKey::PolicyRejected,
        MsgKey::StartFailed,
        MsgKey::AllowAllWarning,
        MsgKey::PolicyConflict,
        MsgKey::CredentialsUnsupported,
        MsgKey::UidMapRejected,
        MsgKey::TokenFileRejected,
        MsgKey::RootRefused,
        MsgKey::HardeningFailed,
        MsgKey::PathNotSocket,
        MsgKey::Stopped,
        MsgKey::LimitsTooSmall,
    ];
}

const USAGE_SYNOPSIS: &str =
    "ultar-busd [--listen PATH=IDENTITY | --listen-cred PATH | --listen-token PATH]... \
     [--mode OCTAL] [--owner UID] [--group GID] [--max-connections N] [--uid-map FILE] \
     [--token-file FILE | --token-fd N] [--policy FILE | --allow-all] [--log-socket PATH] \
     [--allow-root] [PATH]";

impl MsgKey {
    /// The key of the text in the catalog.
    pub const fn key(self) -> &'static str {
        match self {
            MsgKey::Usage => "busd.usage",
            MsgKey::Listening => "busd.listening",
            MsgKey::BadArguments => "busd.bad_arguments",
            MsgKey::PolicyRequired => "busd.policy_required",
            MsgKey::PolicyRejected => "busd.policy_rejected",
            MsgKey::StartFailed => "busd.start_failed",
            MsgKey::AllowAllWarning => "busd.allow_all_warning",
            MsgKey::PolicyConflict => "busd.policy_conflict",
            MsgKey::CredentialsUnsupported => "busd.credentials_unsupported",
            MsgKey::UidMapRejected => "busd.uid_map_rejected",
            MsgKey::TokenFileRejected => "busd.token_file_rejected",
            MsgKey::RootRefused => "busd.root_refused",
            MsgKey::HardeningFailed => "busd.hardening_failed",
            MsgKey::PathNotSocket => "busd.path_not_socket",
            MsgKey::Stopped => "busd.stopped",
            MsgKey::LimitsTooSmall => "busd.limits_too_small",
        }
    }
}

/// The texts as a catalog part: Arabic and English built in, every other language (German too)
/// from the part `ultar-bus-busd` of its language pack.
pub const PART: Part = ultar_i18n::part!("ultar-bus-busd", "locales/busd");

/// The text of `key` in `lang`.
pub fn text(lang: Lang, key: MsgKey) -> String {
    operator_text(&PART, lang, key.key())
}

/// The language-independent synopsis printed after [`MsgKey::Usage`].
pub fn synopsis() -> &'static str {
    USAGE_SYNOPSIS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_exists_and_differs_in_all_languages() {
        let de = lang_of("de");
        assert_eq!(de.code(), "de", "German is a pack");
        for msg in MsgKey::ALL {
            let texts = [Lang::Ar, Lang::En, de].map(|lang| text(lang, msg));
            assert!(texts.iter().all(|t| !t.is_empty() && *t != msg.key()));
            assert_ne!(texts[0], texts[1], "{msg:?}");
            assert_ne!(texts[1], texts[2], "{msg:?}");
        }
        assert!(synopsis().starts_with("ultar-busd"));
    }

    #[test]
    fn arabic_is_the_reference() {
        assert_eq!(lang_of("ar_SY.UTF-8"), Lang::Ar);
        assert_eq!(lang_of("en_US.UTF-8"), Lang::En);
        assert_eq!(lang_of("DE").code(), "de");
        for unknown in ["C", "", "xq"] {
            assert_eq!(lang_of(unknown), Lang::Ar, "{unknown}");
        }
        let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        assert_eq!(language(&words(&["--bogus", "--lang", "en"])), Lang::En);
        assert_eq!(language(&words(&["x", "--lang", "ar"])), Lang::Ar);
    }
}
