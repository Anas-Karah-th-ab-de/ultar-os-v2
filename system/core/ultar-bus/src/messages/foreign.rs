//! Contract of the service for apps from other systems (`ultar-foreign`,
//! `docs/archiv/FREMD-APPS.md`, `docs/archiv/integration/ultar-foreign.md`).
//!
//! A file of the person (`.deb`, later `.exe`/`.msi`/`.apk`) or a package name of
//! the Linux area is installed into the shared, read-only Linux area; every
//! program it brings becomes an app of the profile `app.foreign` in the launcher.
//! What a file says about itself (name, publisher) is **never verified**: the
//! answers carry it as data, and every installation of a file of the person is
//! confirmed with an administrator's password in the system dialog first.
//!
//! Names of apps and packages are data written by others, never interface text.

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

pub use super::foreign_android::*;

/// Name of the service on the bus.
pub const SERVICE: &str = "foreign";
/// Longest path of a file to inspect or install.
pub const MAX_PATH: usize = 1024;
/// Longest name, version or publisher text.
pub const MAX_TEXT: usize = 128;
/// Most apps the list answers.
pub const MAX_APPS: usize = 512;
/// Most shared folders of one app.
pub const MAX_FOLDERS: usize = 8;
/// The person's folders an app from another system may be given (the user's file
/// areas of the launcher).
pub const FOLDERS: [&str; 7] = [
    "documents",
    "downloads",
    "desktop",
    "media-pictures",
    "media-music",
    "media-videos",
    "home",
];

/// The service's texts (keys `foreign.*`) as a catalog part, for the system dialog (the
/// confirmation) and the surfaces that show its jobs: Arabic and English built in, every other
/// language from the part `ultar-bus-foreign` of its language pack.
pub const PART: ultar_i18n::Part = ultar_i18n::part!("ultar-bus-foreign", "locales/foreign");

/// The built-in sources of [`PART`] by language tag, Arabic first.
pub const LOCALES: [(&str, &str); 2] = [("ar", PART.ar), ("en", PART.en)];

/// Where an app comes from.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// A Debian/Ubuntu package (`.deb`) or a package of the Linux area.
    Deb,
    /// A Windows program (`.exe`).
    Exe,
    /// A Windows installer (`.msi`).
    Msi,
    /// An Android app (`.apk`).
    Apk,
    /// Not a kind this service knows.
    Unknown,
}

impl Source {
    /// Every source.
    pub const ALL: [Source; 5] = [Self::Deb, Self::Exe, Self::Msi, Self::Apk, Self::Unknown];

    /// Stable word (records, app ids, the launcher's manifest `kind`).
    pub const fn word(self) -> &'static str {
        match self {
            Self::Deb => "deb",
            Self::Exe => "exe",
            Self::Msi => "msi",
            Self::Apk => "apk",
            Self::Unknown => "unknown",
        }
    }

    /// The source a word names.
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.word() == word)
    }

    /// Whether this version of the system can install it: Linux packages, Windows programs
    /// when the Linux area has the component „Windows programs“ and Android apps when it has
    /// „Android apps“ (else [`InstallOutcome::NotAvailable`] or the refusal
    /// [`Refusal::RuntimeMissing`]).
    pub const fn installable(self) -> bool {
        matches!(self, Self::Deb | Self::Exe | Self::Msi | Self::Apk)
    }
}

/// Why a file that this version could install is refused all the same (an Android app,
/// stage P5): shown to the person instead of the „Install“ button.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// Its native code is for ARM processors only (needs an ARM device).
    NeedsArm,
    /// Its native code is for another processor (32-bit x86 …).
    NeedsOtherProcessor,
    /// Not signed: an app whose origin cannot be followed across updates is refused.
    Unsigned,
    /// Signed with the old JAR scheme only (v1), which does not protect the whole file.
    OldSignature,
    /// The signature does not verify: the file was changed after signing.
    BadSignature,
    /// It has no start screen (no launcher activity).
    NoStartScreen,
    /// The runtime for this kind (component „Android apps“) is not installed.
    RuntimeMissing,
}

impl Refusal {
    /// Every refusal.
    pub const ALL: [Refusal; 7] = [
        Self::NeedsArm,
        Self::NeedsOtherProcessor,
        Self::Unsigned,
        Self::OldSignature,
        Self::BadSignature,
        Self::NoStartScreen,
        Self::RuntimeMissing,
    ];

    /// Stable word (text keys `foreign.refusal.<word>`).
    pub const fn word(self) -> &'static str {
        match self {
            Self::NeedsArm => "needs_arm",
            Self::NeedsOtherProcessor => "needs_other_processor",
            Self::Unsigned => "unsigned",
            Self::OldSignature => "old_signature",
            Self::BadSignature => "bad_signature",
            Self::NoStartScreen => "no_start_screen",
            Self::RuntimeMissing => "runtime_missing",
        }
    }
}

/// What an app may reach on the network.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NetworkChoice {
    /// Nothing but its own loopback (the default).
    #[default]
    None,
    /// The internet: never the device itself, its other apps or services.
    Internet,
}

/// What the person grants an app at installation (and may change later).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Choices {
    /// Network.
    pub network: NetworkChoice,
    /// With [`NetworkChoice::Internet`]: also the local network (printers, NAS).
    pub lan: bool,
    /// Folders of the person the app may read and write (words of [`FOLDERS`]).
    pub folders: Vec<String>,
    /// The microphone, through the sound server (apps of Linux and Windows; an Android app
    /// asks while it runs, [`ANDROID_ON_REQUEST`]).
    #[serde(default)]
    pub microphone: bool,
}

impl Choices {
    /// Whether every value is one the service accepts.
    pub fn is_valid(&self) -> bool {
        let lan_ok = !self.lan || self.network == NetworkChoice::Internet;
        let mut folders = self.folders.clone();
        folders.sort();
        folders.dedup();
        lan_ok
            && folders.len() == self.folders.len()
            && self.folders.len() <= MAX_FOLDERS
            && self.folders.iter().all(|f| FOLDERS.contains(&f.as_str()))
    }

    /// Whether `self` grants anything `before` did not (network, the local network, a
    /// folder): such a change is confirmed by an administrator like an installation.
    pub fn widens(&self, before: &Choices) -> bool {
        (self.network == NetworkChoice::Internet && before.network == NetworkChoice::None)
            || (self.lan && !before.lan)
            || (self.microphone && !before.microphone)
            || self.folders.iter().any(|f| !before.folders.contains(f))
    }
}

/// `foreign.inspect` – what a file of the person is, before anything happens.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Inspect {
    /// Absolute path of the file (in one of the person's folders).
    pub path: String,
}

/// What [`Inspect`] found out about a file.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Inspected {
    /// Its kind.
    pub source: Source,
    /// Name the file gives itself (unverified).
    pub name: String,
    /// Version the file gives itself (unverified).
    pub version: String,
    /// Publisher the file names (unverified; empty when it names none).
    pub publisher: String,
    /// Size of the file in bytes.
    pub size_bytes: u64,
    /// Always `false`: nothing in a file of the person is checked by KM Code Craft.
    pub verified: bool,
    /// Whether this version of the system can install it.
    pub installable: bool,
    /// What the dialog offers first (the file's needs, never more than it asks).
    pub suggested: Choices,
    /// Android apps: SHA-256 fingerprint(s) of the signing certificate with its common
    /// name (`<hex> <name>`), unverified as to *who* that is – an update must carry the
    /// same signer. Empty for other kinds.
    #[serde(default)]
    pub signer: String,
    /// Why it is not installable although its kind is (see [`Refusal`]).
    #[serde(default)]
    pub refusal: Option<Refusal>,
    /// What the app asks for that apps from other systems never get here (Android
    /// permission words: `call_log`, `sms`, `sensors`).
    #[serde(default)]
    pub not_granted: Vec<String>,
    /// What the app may ask the person for while it runs ([`ANDROID_WORDS`]); nothing of
    /// it is granted by installing.
    #[serde(default)]
    pub asks: Vec<String>,
}

/// How [`Inspect`] ended.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum InspectOutcome {
    /// The file was read.
    Found(Inspected),
    /// It cannot be read (missing, no access, not a plain file).
    Unreadable,
    /// It is larger than the service reads.
    TooLarge,
    /// The path is not one the service accepts.
    Invalid,
}

/// Answer to [`Inspect`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct InspectReply {
    /// The result.
    pub outcome: InspectOutcome,
}

/// What is installed.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum InstallFrom {
    /// A file of the person (absolute path).
    File(String),
    /// A package of the Linux area's sources by name (verified by the sources'
    /// signatures).
    Archive(String),
}

/// `foreign.install` – installs a file or a package of the Linux area. A file of
/// the person needs an administrator's confirmation in the system dialog; the
/// work runs as a job ([`Progress`]).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Install {
    /// What.
    pub from: InstallFrom,
    /// What the person grants.
    pub choices: Choices,
}

/// How a request that starts a job ended.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallOutcome {
    /// The job runs; its steps follow on [`Progress`].
    Started(u64),
    /// Not available on this system: Windows programs without the component „Windows
    /// programs“ in the Linux area; Android follows in a later version.
    NotAvailable,
    /// The Linux area is not installed (component „Linux programs“).
    RuntimeMissing,
    /// Another job runs.
    Busy,
    /// A value of the request is refused (path, name, choices).
    Invalid,
}

/// Answer to [`Install`] and [`RuntimeUpdate`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct InstallReply {
    /// The result.
    pub outcome: InstallOutcome,
}

/// Where a job is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// Waiting for the administrator's confirmation.
    Confirm,
    /// Reading the file and preparing the installation cell.
    Prepare,
    /// The installation cell works (packages, downloads of the Linux area).
    Install,
    /// The programs become apps.
    Register,
    /// Finished.
    Done,
    /// The person (or nobody in time) did not confirm.
    Cancelled,
    /// Failed; nothing of it stays.
    Failed(Failure),
}

/// Why a job failed.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    /// The file is damaged or not what it claims to be.
    Damaged,
    /// The package manager of the Linux area refused it (dependencies, scripts).
    Refused,
    /// The package brings no program with a window.
    NoPrograms,
    /// A download of the Linux area failed.
    Network,
    /// Not enough space.
    Space,
    /// The launcher refused an app (limits, storage).
    Launcher,
    /// The confirmation could not be asked (no system dialog, no administrator).
    NoConfirmation,
    /// An update of an Android app signed by someone else than the installed app.
    SignerChanged,
    /// An update to an older version than the installed one.
    Older,
    /// Something else; the log has the details.
    Internal,
    /// The device could not write (its disk or file system refused, though there is room); the log
    /// names the kernel's error.
    NotWritten,
}

/// Topic `foreign.progress` – one step of a job.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Progress {
    /// The job.
    pub job: u64,
    /// Its step.
    pub step: Step,
    /// Rough progress of the job in percent (0–100).
    pub percent: u8,
    /// With [`Step::Done`]: the ids of the apps it made.
    pub apps: Vec<String>,
}

/// One app from another system in [`ListReply`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ForeignApp {
    /// Its id in the launcher (`foreign.<source>-<name>`).
    pub id: String,
    /// Its name from its own entry (unverified), in the language of the entry
    /// that fits the person best; [`ForeignApp::names`] has the others.
    pub name: String,
    /// Names by language code (`ar`, `en`, `de`) where the entry has them.
    pub names: Vec<(String, String)>,
    /// Where it comes from.
    pub source: Source,
    /// The package that brought it.
    pub package: String,
    /// Its version.
    pub version: String,
    /// Absolute path of its symbol (PNG, readable by everyone), empty if none.
    pub icon: String,
    /// What the person granted.
    pub choices: Choices,
    /// Android apps: the permissions it declares that the person decides about.
    #[serde(default)]
    pub android: Vec<AndroidPermission>,
}

/// `foreign.list` – the apps from other systems.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct List {}

/// Answer to [`List`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ListReply {
    /// The apps, by id (at most [`MAX_APPS`]).
    pub apps: Vec<ForeignApp>,
}

/// How a simple change ended.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Done.
    Done,
    /// The change grants more: an administrator is asked first. The end follows on
    /// [`Progress`] of this job (`Done`, `Cancelled` or `Failed`).
    Asking(u64),
    /// No app from another system has this id.
    Unknown,
    /// A value is refused.
    Invalid,
    /// Another job runs.
    Busy,
    /// The change could not be stored or made.
    Failed,
}

/// Answer to [`SetChoices`] and [`Remove`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutcomeReply {
    /// The result.
    pub outcome: Outcome,
}

/// `foreign.set_choices` – what an installed app may reach from its next start.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetChoices {
    /// App id.
    pub id: String,
    /// The new choices.
    pub choices: Choices,
}

/// `foreign.remove` – removes an app (and its package when no other app needs it).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Remove {
    /// App id.
    pub id: String,
    /// Keep its data for a later installation.
    pub keep_data: bool,
}

/// `foreign.runtime_state` – the Linux area.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RuntimeState {}

/// Answer to [`RuntimeState`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct RuntimeStateReply {
    /// The component „Linux programs“ is installed.
    pub installed: bool,
    /// Its version (empty when not installed).
    pub version: String,
    /// Space it takes in bytes.
    pub size_bytes: u64,
    /// A job runs.
    pub busy: bool,
    /// The area has the component „Windows programs“ (Wine).
    #[serde(default)]
    pub windows: bool,
    /// The area has the component „Android apps“.
    #[serde(default)]
    pub android: bool,
}

/// `foreign.runtime_update` – installs or replaces the Linux area from a signed component
/// on a drive or in the person's areas (answers with a job like [`Install`]; an
/// administrator confirms in the system dialog).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct RuntimeUpdate {
    /// The file name of the component's small signed file
    /// (`foreign.linux-runtime-….uap`) when the caller means exactly one (the Ultar Store
    /// names the one it downloaded); empty: the newest valid component the service finds.
    #[serde(default)]
    pub package: String,
}

/// The longest [`RuntimeUpdate::package`].
pub const MAX_PACKAGE_NAME: usize = 128;

/// `foreign.microphones` – the apps from other systems that may record (asked by the sound
/// server, which lets nobody else of them near the microphone).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Microphones {}

/// Answer to [`Microphones`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct MicrophonesReply {
    /// Launcher ids of the apps the person allowed the microphone (at most [`MAX_APPS`]).
    pub apps: Vec<String>,
}

/// Topic `foreign.changed` – the list of apps from other systems changed.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Changed {}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(
    Inspect,
    InspectReply,
    Install,
    InstallReply,
    Progress,
    List,
    ListReply,
    OutcomeReply,
    SetChoices,
    Remove,
    RuntimeState,
    RuntimeStateReply,
    RuntimeUpdate,
    Microphones,
    MicrophonesReply,
    Changed
);

macro_rules! call {
    ($t:ty, $m:literal, $r:ty) => {
        impl Call for $t {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $m;
            type Reply = $r;
        }
    };
}
call!(Inspect, "inspect", InspectReply);
call!(Install, "install", InstallReply);
call!(List, "list", ListReply);
call!(SetChoices, "set_choices", OutcomeReply);
call!(Remove, "remove", OutcomeReply);
call!(RuntimeState, "runtime_state", RuntimeStateReply);
call!(RuntimeUpdate, "runtime_update", InstallReply);
call!(Microphones, "microphones", MicrophonesReply);

impl Topic for Progress {
    const TOPIC: &'static str = "foreign.progress";
}

impl Topic for Changed {
    const TOPIC: &'static str = "foreign.changed";
}

#[cfg(test)]
#[path = "foreign_tests.rs"]
mod tests;
