//! Operator messages of `ulaunch` and of the daemon's start errors: keys in
//! the logic, text in the catalogs (`locales`), Arabic first. (The daemon's records are
//! keys and words, not sentences.)

use ultar_bus::i18n::Part;

pub use ultar_bus::msg::{lang_of, language, Lang};

/// Everything `ulaunch` and the daemon can say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Msg {
    /// How to call the program (the synopsis follows).
    Usage,
    /// The command line was not understood.
    BadArguments,
    /// The launcher could not be reached; details follow.
    BusFailed,
    /// The caller may not do this.
    NotPermitted,
    /// No installed app of that name.
    UnknownApp,
    /// The manifest does not declare it.
    NotDeclared,
    /// The app's profile cannot be granted it.
    NotGrantable,
    /// A permission is missing (background for a service).
    NotGranted,
    /// The package was refused.
    PackageRefused,
    /// The kernel lacks an isolation feature.
    Platform,
    /// Too many apps run, or no user id is left.
    Limit,
    /// The app could not be started.
    StartFailed,
    /// The app is being removed or ended; try again.
    Busy,
    /// The running app cannot take a document yet.
    NoOpen,
    /// Not enough free space for the installation.
    NoSpace,
    /// Nobody is signed in.
    Nobody,
    /// Other refusal; the key follows.
    Refused,
    /// The request was done; details follow.
    Done,
    /// Column headers of the list.
    ListHeader,
    /// The daemon could not start; the key follows.
    DaemonFailed,
}

impl Msg {
    /// Every message (for the completeness test).
    pub const ALL: [Msg; 20] = [
        Msg::Usage,
        Msg::BadArguments,
        Msg::BusFailed,
        Msg::NotPermitted,
        Msg::UnknownApp,
        Msg::NotDeclared,
        Msg::NotGrantable,
        Msg::NotGranted,
        Msg::PackageRefused,
        Msg::Platform,
        Msg::Limit,
        Msg::StartFailed,
        Msg::Busy,
        Msg::NoOpen,
        Msg::NoSpace,
        Msg::Nobody,
        Msg::Refused,
        Msg::Done,
        Msg::ListHeader,
        Msg::DaemonFailed,
    ];
}

/// Synopsis of `ulaunch` (language independent).
pub const SYNOPSIS: &str = "ulaunch [--bus PATH] [--lang ar|en|de] (list \
| start APP [URI] [--service] [--token N] | stop APP [--service] | permissions APP \
| grant APP PERMISSION | revoke APP PERMISSION | install FILE.uap \
| uninstall APP [--keep-data])";

impl Msg {
    /// The key of the text in the catalog.
    pub const fn key(self) -> &'static str {
        match self {
            Msg::Usage => "ulaunch.usage",
            Msg::BadArguments => "ulaunch.bad_arguments",
            Msg::BusFailed => "ulaunch.bus_failed",
            Msg::NotPermitted => "ulaunch.not_permitted",
            Msg::UnknownApp => "ulaunch.unknown_app",
            Msg::NotDeclared => "ulaunch.not_declared",
            Msg::NotGrantable => "ulaunch.not_grantable",
            Msg::NotGranted => "ulaunch.not_granted",
            Msg::PackageRefused => "ulaunch.package_refused",
            Msg::Platform => "ulaunch.platform",
            Msg::Limit => "ulaunch.limit",
            Msg::StartFailed => "ulaunch.start_failed",
            Msg::Busy => "ulaunch.busy",
            Msg::NoOpen => "ulaunch.no_open",
            Msg::NoSpace => "ulaunch.no_space",
            Msg::Nobody => "ulaunch.nobody",
            Msg::Refused => "ulaunch.refused",
            Msg::Done => "ulaunch.done",
            Msg::ListHeader => "ulaunch.list_header",
            Msg::DaemonFailed => "ulaunch.daemon_failed",
        }
    }
}

/// The texts as a catalog part: Arabic and English built in, every other language (German too)
/// from the part `ultar-launcher` of its language pack.
pub const PART: Part = ultar_bus::i18n::part!();

/// The text of `msg` in `lang`.
pub fn text(lang: Lang, msg: Msg) -> String {
    ultar_bus::msg::operator_text(&PART, lang, msg.key())
}

/// The text of `key` in `lang` (names of folders, [`crate::people`]).
pub fn words(lang: Lang, key: &str) -> String {
    ultar_bus::msg::operator_text(&PART, lang, key)
}

/// The message for a service error code of the contract.
pub fn for_code(code: u32) -> Msg {
    use ultar_bus::messages::launcher as c;
    match code {
        c::ERROR_UNKNOWN_APP => Msg::UnknownApp,
        c::ERROR_NOT_DECLARED => Msg::NotDeclared,
        c::ERROR_NOT_GRANTABLE => Msg::NotGrantable,
        c::ERROR_NOT_GRANTED => Msg::NotGranted,
        c::ERROR_PACKAGE_REFUSED => Msg::PackageRefused,
        c::ERROR_PLATFORM => Msg::Platform,
        c::ERROR_LIMIT => Msg::Limit,
        c::ERROR_START_FAILED => Msg::StartFailed,
        c::ERROR_BUSY => Msg::Busy,
        c::ERROR_NO_OPEN => Msg::NoOpen,
        c::ERROR_NO_SPACE => Msg::NoSpace,
        c::ERROR_NOBODY => Msg::Nobody,
        _ => Msg::Refused,
    }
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
        assert!(SYNOPSIS.starts_with("ulaunch"));
        assert_eq!(for_code(1), Msg::UnknownApp);
        assert_eq!(for_code(15), Msg::NoSpace);
        assert_eq!(for_code(17), Msg::Nobody);
        assert_eq!(for_code(99), Msg::Refused);
        for code in 1..=11 {
            let _ = for_code(code);
        }
    }
}
