//! Operator messages of `uinit`: keys in the logic, text in the
//! catalogs (`locales`), Arabic first. (Init's own journal lines are words and numbers, like the
//! kernel's, not sentences.)

use ultar_bus::i18n::Part;

pub use ultar_bus::msg::{language, Lang};

/// Everything `uinit` can say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Msg {
    /// How to call the program (the synopsis follows).
    Usage,
    /// The command line was not understood.
    BadArguments,
    /// The bus could not be reached; details follow.
    BusFailed,
    /// The caller may not do this.
    NotPermitted,
    /// No service of that name.
    UnknownService,
    /// The service already is in the requested state.
    Already,
    /// The system is shutting down.
    ShuttingDown,
    /// The token was rejected; details follow.
    TokenRejected,
    /// The request was accepted; the new state follows.
    Accepted,
    /// Column headers of the status table.
    StatusHeader,
}

impl Msg {
    /// Every message (for the completeness test).
    pub const ALL: [Msg; 10] = [
        Msg::Usage,
        Msg::BadArguments,
        Msg::BusFailed,
        Msg::NotPermitted,
        Msg::UnknownService,
        Msg::Already,
        Msg::ShuttingDown,
        Msg::TokenRejected,
        Msg::Accepted,
        Msg::StatusHeader,
    ];
}

/// Synopsis of `uinit` (language independent).
pub const UINIT_SYNOPSIS: &str = "uinit [--bus PATH] [--token-file FILE | --token-fd N] \
[--lang ar|en|de] (status | start SERVICE | stop SERVICE | restart SERVICE)";

impl Msg {
    /// The key of the text in the catalog.
    pub const fn key(self) -> &'static str {
        match self {
            Msg::Usage => "uinit.usage",
            Msg::BadArguments => "uinit.bad_arguments",
            Msg::BusFailed => "uinit.bus_failed",
            Msg::NotPermitted => "uinit.not_permitted",
            Msg::UnknownService => "uinit.unknown_service",
            Msg::Already => "uinit.already",
            Msg::ShuttingDown => "uinit.shutting_down",
            Msg::TokenRejected => "uinit.token_rejected",
            Msg::Accepted => "uinit.accepted",
            Msg::StatusHeader => "uinit.status_header",
        }
    }
}

/// The texts as a catalog part: Arabic and English built in, every other language (German too)
/// from the part `ultar-init` of its language pack.
pub const PART: Part = ultar_bus::i18n::part!();

/// The text of `msg` in `lang`.
pub fn text(lang: Lang, msg: Msg) -> String {
    ultar_bus::msg::operator_text(&PART, lang, msg.key())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_exists_and_differs_in_all_languages() {
        let de = ultar_bus::msg::lang_of("de");
        assert_eq!(de.code(), "de", "German is a pack");
        for msg in Msg::ALL {
            let texts = [Lang::Ar, Lang::En, de].map(|lang| text(lang, msg));
            assert!(texts.iter().all(|t| !t.is_empty() && *t != msg.key()));
            assert_ne!(texts[0], texts[1], "{msg:?}");
            assert_ne!(texts[1], texts[2], "{msg:?}");
        }
        assert!(UINIT_SYNOPSIS.starts_with("uinit"));
    }
}
