//! Room on the device, as far as the launcher manages it (part of the launcher's contract,
//! see [`super::launcher`]): the error of an installation that has no room, what can be
//! freed without losing anything of the person, and how far an installation got.
//!
//! `free_items` and `free` are for the installer: the launcher asks for
//! [`super::launcher::ADMIN_METHOD`] like for `install` and `uninstall`.

use super::launcher::SERVICE;
use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Not enough free space for the installation: nothing was installed, nothing is left of
/// the attempt. Also when the device ran full while the package was unpacked or recorded.
pub const ERROR_NO_SPACE: u32 = 15;
/// Most items one [`FreeItemsReply`] lists and one [`Free`] names.
pub const MAX_FREE_ITEMS: usize = 256;

/// What kind of thing can go. Every kind is something the launcher made itself and no
/// longer needs; none is data of the person or of an app.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum FreeKind {
    /// What an installation that did not finish left unpacked.
    Staging,
    /// The version before an update, kept while the app ran and not removed since. Never
    /// listed (or freed) while an instance of the app runs.
    OldVersion,
}

impl FreeKind {
    /// Every kind.
    pub const ALL: [FreeKind; 2] = [FreeKind::Staging, FreeKind::OldVersion];

    /// Stable lower-case word.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Staging => "staging",
            Self::OldVersion => "old-version",
        }
    }
}

/// One thing that can be freed: a kind and the app it belongs to – never a path.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FreeItem {
    /// What it is.
    pub kind: FreeKind,
    /// The app id it belongs to.
    pub app: String,
    /// Bytes it takes (file lengths, links not followed); `None`: not measured within the
    /// launcher's bounds.
    pub bytes: Option<u64>,
}

/// `launcher.free_items` – what the launcher could free now.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FreeItems {}

/// Answer to [`FreeItems`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FreeItemsReply {
    /// The items (at most [`MAX_FREE_ITEMS`]).
    pub items: Vec<FreeItem>,
    /// Bytes free where the programs of apps are kept; `None`: not known (the launcher
    /// keeps no programs, or the file system did not answer).
    pub available: Option<u64>,
    /// Bytes the launcher keeps free beyond what an installation takes.
    pub reserve: u64,
}

/// Names one [`FreeItem`] in [`Free`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FreeRef {
    /// What it is.
    pub kind: FreeKind,
    /// The app id it belongs to.
    pub app: String,
}

/// `launcher.free` – frees exactly the named items (at most [`MAX_FREE_ITEMS`]; more, or
/// an invalid app id, is [`super::launcher::ERROR_INVALID`] and frees nothing). An item
/// that is not there (any more), or that is in use again, is passed over.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Free {
    /// What to free.
    pub items: Vec<FreeRef>,
}

/// Answer to [`Free`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FreeReply {
    /// Bytes of the files that were removed (their lengths).
    pub freed: u64,
    /// Items that were removed completely.
    pub removed: u32,
}

/// `launcher.cache_items` – the cache folders of installed apps that do not run now (what an app
/// keeps in the folder `XDG_CACHE_HOME` names, it can make again). A call of its own beside
/// [`FreeItems`]: a Store or a launcher of an earlier version knows nothing of it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CacheItems {}

/// One app's cache.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct CacheItem {
    /// The app id.
    pub app: String,
    /// Bytes it takes; `None`: not measured within the launcher's bounds.
    pub bytes: Option<u64>,
}

/// Answer to [`CacheItems`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct CacheItemsReply {
    /// The caches (at most [`MAX_FREE_ITEMS`]).
    pub items: Vec<CacheItem>,
}

/// `launcher.cache_free` – empties the caches of exactly these apps (at most
/// [`MAX_FREE_ITEMS`]); one that runs meanwhile is passed over. Answered like [`Free`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct CacheFree {
    /// The app ids.
    pub apps: Vec<String>,
}

/// Topic `launcher.progress` – how far one `launcher.install` got. Published while the
/// package is checked and unpacked, at most once per percent; the answer to the call says
/// how it ended (there is no "done" or "failed" here).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Progress {
    /// The package as the caller named it in `launcher.install`.
    pub package: String,
    /// The app id from its manifest; empty until the signature was verified.
    pub app: String,
    /// Share of the work in percent (0–100): the first half is the check of the signature,
    /// the second the unpacking, each by the bytes of the package read.
    pub percent: u8,
}

/// `launcher.install_cancel` – the person cancelled the installation of `package` while the
/// launcher worked on it. The launcher stops at the next point where nothing has changed yet
/// (after the check, after the question, after the unpacking) and the waiting
/// `launcher.install` answers [`super::launcher::ERROR_DECLINED`]. Needs what `install` needs.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct InstallCancel {
    /// The package as it was named in `launcher.install`.
    pub package: String,
}

/// Answer to [`InstallCancel`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct InstallCancelReply {
    /// Such an installation was running. (It may still be too late: then `install` answers
    /// that the app is installed.)
    pub running: bool,
}

impl Message for InstallCancel {
    const VERSION: u16 = 1;
}
impl Message for InstallCancelReply {
    const VERSION: u16 = 1;
}
impl Message for FreeItems {
    const VERSION: u16 = 1;
}
impl Message for FreeItemsReply {
    const VERSION: u16 = 1;
}
impl Message for Free {
    const VERSION: u16 = 1;
}
impl Message for FreeReply {
    const VERSION: u16 = 1;
}
impl Message for CacheItems {
    const VERSION: u16 = 1;
}
impl Message for CacheItemsReply {
    const VERSION: u16 = 1;
}
impl Message for CacheFree {
    const VERSION: u16 = 1;
}
impl Message for Progress {
    const VERSION: u16 = 1;
}

impl Call for InstallCancel {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "install_cancel";
    type Reply = InstallCancelReply;
}

impl Call for FreeItems {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "free_items";
    type Reply = FreeItemsReply;
}

impl Call for Free {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "free";
    type Reply = FreeReply;
}

impl Call for CacheItems {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "cache_items";
    type Reply = CacheItemsReply;
}

impl Call for CacheFree {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "cache_free";
    type Reply = FreeReply;
}

impl Topic for Progress {
    const TOPIC: &'static str = "launcher.progress";
}

/// `launcher.locales` – a language pack was installed or removed (OFFEN-PLAN 1.10). Programs
/// that show text read their language packs again (`ultar_i18n::registry::rescan`); when the
/// pack of the language in use is gone they fall back to English, then Arabic, at once
/// instead of at their next reading of the language.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct LocalesChanged {
    /// Tag of the pack (`fa`, `ku-Arab`).
    pub tag: String,
    /// `true`: installed or updated; `false`: removed.
    pub installed: bool,
}

impl Message for LocalesChanged {
    const VERSION: u16 = 1;
}

impl Topic for LocalesChanged {
    const TOPIC: &'static str = "launcher.locales";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode_versioned, encode};

    fn round<T>(value: &T)
    where
        T: Message + Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let back: T = decode_versioned(T::VERSION, &encode(value).unwrap()).unwrap();
        assert_eq!(&back, value);
    }

    #[test]
    fn the_language_pack_event_round_trips() {
        round(&LocalesChanged {
            tag: "fa".into(),
            installed: false,
        });
        assert_eq!(LocalesChanged::TOPIC, "launcher.locales");
    }

    #[test]
    fn the_free_space_messages_round_trip() {
        round(&FreeItems {});
        round(&FreeItemsReply {
            items: vec![
                FreeItem {
                    kind: FreeKind::Staging,
                    app: "acme.game".into(),
                    bytes: Some(u64::MAX),
                },
                FreeItem {
                    kind: FreeKind::OldVersion,
                    app: "camera".into(),
                    bytes: None,
                },
            ],
            available: Some(1 << 40),
            reserve: 64 << 20,
        });
        round(&FreeItemsReply::default());
        round(&Free {
            items: vec![FreeRef {
                kind: FreeKind::OldVersion,
                app: "camera".into(),
            }],
        });
        round(&FreeReply {
            freed: 12_345,
            removed: 2,
        });
        round(&CacheItemsReply {
            items: vec![CacheItem {
                app: "browser".into(),
                bytes: Some(9),
            }],
        });
        round(&CacheFree {
            apps: vec!["browser".into()],
        });
        round(&Progress {
            package: "/areas/downloads/game.uap".into(),
            app: String::new(),
            percent: 100,
        });
    }

    #[test]
    fn names_codes_and_words_are_the_contracts() {
        assert_eq!(<FreeItems as Call>::METHOD, "free_items");
        assert_eq!(<Free as Call>::METHOD, "free");
        assert_eq!(<Free as Call>::SERVICE, "launcher");
        assert_eq!(<Progress as Topic>::TOPIC, "launcher.progress");
        // its own code: not the one of "cannot open" (12) or of any other refusal
        use super::super::launcher as l;
        let others = [
            l::ERROR_NO_OPEN,
            l::ERROR_BUSY,
            l::ERROR_PROTECTED,
            l::ERROR_STORAGE,
        ];
        assert_eq!(ERROR_NO_SPACE, 15);
        assert!(!others.contains(&ERROR_NO_SPACE));
        let words = FreeKind::ALL.map(FreeKind::word);
        assert_eq!(words, ["staging", "old-version"]);
        // a full list fits one bus frame
        let full = FreeItemsReply {
            items: vec![
                FreeItem {
                    kind: FreeKind::OldVersion,
                    app: "p".repeat(64),
                    bytes: Some(u64::MAX),
                };
                MAX_FREE_ITEMS
            ],
            available: Some(u64::MAX),
            reserve: u64::MAX,
        };
        assert!(encode(&full).unwrap().len() < 64 * 1024);
    }
}
