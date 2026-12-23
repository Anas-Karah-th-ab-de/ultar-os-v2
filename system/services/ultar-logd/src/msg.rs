//! Operator messages of `ultar-logd` and `ulog`: keys in the logic, text in the
//! catalogs (`locales`), Arabic first. (Log *records* need no translation here:
//! they are message keys that the reading app translates.)

use ultar_bus::i18n::Part;

pub use ultar_bus::msg::{language, Lang};

/// Everything the two programs can say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Msg {
    /// How to call a program (the synopsis follows).
    Usage,
    /// The command line was not understood.
    BadArguments,
    /// Neither a policy file nor `--allow-all`.
    PolicyRequired,
    /// `--policy` together with `--allow-all`.
    PolicyConflict,
    /// The policy file was rejected; details follow.
    PolicyRejected,
    /// The uid map was rejected; details follow.
    UidMapRejected,
    /// The kernel reports no peer credentials.
    CredentialsUnsupported,
    /// A secret file (chain key, token) was rejected; details follow.
    SecretRejected,
    /// The limits given do not fit together.
    LimitsInvalid,
    /// Refusing to run as root.
    RootRefused,
    /// Self-limits could not be applied; details follow.
    HardeningFailed,
    /// A socket could not be opened; details follow.
    SocketFailed,
    /// The log directory cannot be used; the service keeps records in
    /// memory only.
    DirectoryUnusable,
    /// The service is ready.
    Ready,
    /// The service stopped.
    Stopped,
    /// The log service could not be reached; details follow.
    BusFailed,
    /// The caller may not do this.
    NotPermitted,
    /// The log directory could not be read; details follow.
    DirectoryUnreadable,
    /// The log is intact.
    VerifyIntact,
    /// The log is not intact.
    VerifyBroken,
    /// Verified without a key: what that proves.
    VerifyUnkeyedNote,
    /// Positions that were never written to disk.
    VerifyGap,
    /// The newest record is only partly written.
    VerifyTornTail,
    /// An anchor older than the oldest record (retention); its position follows.
    VerifyAnchorExpired,
    /// The head file is missing or not authentic.
    HeadNone,
    /// What to do with the printed head.
    HeadKeep,
    /// The export was written.
    ExportDone,
    /// How many kernel lines were withheld.
    ExportRedacted,
    /// The export could not be written; details follow.
    ExportFailed,
}

impl Msg {
    /// All messages, for completeness checks.
    pub const ALL: [Msg; 29] = [
        Msg::Usage,
        Msg::BadArguments,
        Msg::PolicyRequired,
        Msg::PolicyConflict,
        Msg::PolicyRejected,
        Msg::UidMapRejected,
        Msg::CredentialsUnsupported,
        Msg::SecretRejected,
        Msg::LimitsInvalid,
        Msg::RootRefused,
        Msg::HardeningFailed,
        Msg::SocketFailed,
        Msg::DirectoryUnusable,
        Msg::Ready,
        Msg::Stopped,
        Msg::BusFailed,
        Msg::NotPermitted,
        Msg::DirectoryUnreadable,
        Msg::VerifyIntact,
        Msg::VerifyBroken,
        Msg::VerifyUnkeyedNote,
        Msg::VerifyGap,
        Msg::VerifyTornTail,
        Msg::VerifyAnchorExpired,
        Msg::HeadNone,
        Msg::HeadKeep,
        Msg::ExportDone,
        Msg::ExportRedacted,
        Msg::ExportFailed,
    ];
}

/// Synopsis of `ultar-logd` (language independent).
pub const LOGD_SYNOPSIS: &str =
    "ultar-logd --dir DIR (--listen PATH | --listen PATH=NAME | --listen-output PATH)... \
[--mode OCTAL] [--group GID] [--confirm] \
[--uid-map FILE] [--bus PATH (--policy FILE | --allow-all) [--bus-token-file FILE | --bus-token-fd N]] \
[--chain-key-file FILE [--chain-key-create] | --chain-key-fd N] [--kernel-log PATH] [--segment-bytes N] [--total-bytes N] [--max-age-s N] \
[--ring-records N] [--rate-burst N] [--rate-per-second N] [--fsync always|batch|rotate] \
[--allow-root] [--lang ar|en|de]";

/// Synopsis of `ulog` (language independent).
pub const ULOG_SYNOPSIS: &str =
    "ulog [--bus PATH] [--token-file FILE | --token-fd N] [--lang ar|en|de] \
(query | follow [--count N] | stats) [--service NAME] [--level LEVEL] [--since MS] [--until MS] \
[--after SEQ] [--limit N]\n  ulog verify DIR [--key-file FILE | --key-fd N] [--anchor SEQ:LINK]...\n  \
ulog head DIR [--key-file FILE | --key-fd N]\n  \
ulog export DIR OUT [--key-file FILE | --key-fd N] [--include-kernel-text]";

impl Msg {
    /// The key of the text in the catalog.
    pub const fn key(self) -> &'static str {
        match self {
            Msg::Usage => "logd.usage",
            Msg::BadArguments => "logd.bad_arguments",
            Msg::PolicyRequired => "logd.policy_required",
            Msg::PolicyConflict => "logd.policy_conflict",
            Msg::PolicyRejected => "logd.policy_rejected",
            Msg::UidMapRejected => "logd.uid_map_rejected",
            Msg::CredentialsUnsupported => "logd.credentials_unsupported",
            Msg::SecretRejected => "logd.secret_rejected",
            Msg::LimitsInvalid => "logd.limits_invalid",
            Msg::RootRefused => "logd.root_refused",
            Msg::HardeningFailed => "logd.hardening_failed",
            Msg::SocketFailed => "logd.socket_failed",
            Msg::DirectoryUnusable => "logd.directory_unusable",
            Msg::Ready => "logd.ready",
            Msg::Stopped => "logd.stopped",
            Msg::BusFailed => "logd.bus_failed",
            Msg::NotPermitted => "logd.not_permitted",
            Msg::DirectoryUnreadable => "logd.directory_unreadable",
            Msg::VerifyIntact => "logd.verify_intact",
            Msg::VerifyBroken => "logd.verify_broken",
            Msg::VerifyUnkeyedNote => "logd.verify_unkeyed_note",
            Msg::VerifyGap => "logd.verify_gap",
            Msg::VerifyTornTail => "logd.verify_torn_tail",
            Msg::VerifyAnchorExpired => "logd.verify_anchor_expired",
            Msg::HeadNone => "logd.head_none",
            Msg::HeadKeep => "logd.head_keep",
            Msg::ExportDone => "logd.export_done",
            Msg::ExportRedacted => "logd.export_redacted",
            Msg::ExportFailed => "logd.export_failed",
        }
    }
}

/// The texts as a catalog part: Arabic and English built in, every other language (German too)
/// from the part `ultar-logd` of its language pack.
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
        assert!(LOGD_SYNOPSIS.starts_with("ultar-logd") && ULOG_SYNOPSIS.starts_with("ulog"));
    }
}
