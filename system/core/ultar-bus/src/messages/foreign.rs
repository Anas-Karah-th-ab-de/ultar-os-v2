//! Contract of the service for apps from other systems (`ultar-foreign`,
//! `docs/FREMD-APPS.md`, `docs/integration/ultar-foreign.md`).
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

/// The service's texts (keys `foreign.*`) by language tag, for the system dialog (the
/// confirmation) and the surfaces that show its jobs.
pub const LOCALES: [(&str, &str); 3] = [
    ("ar", include_str!("../../locales/foreign/ar.ftl")),
    ("en", include_str!("../../locales/foreign/en.ftl")),
    ("de", include_str!("../../locales/foreign/de.ftl")),
];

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

/// Android permissions that apps from other systems never get here, and the word the
/// surfaces show for each (`foreign.android.<word>`).
pub const ANDROID_NOT_GRANTED: [(&str, &str); 10] = [
    ("android.permission.READ_PHONE_STATE", "phone"),
    ("android.permission.READ_PHONE_NUMBERS", "phone"),
    ("android.permission.CALL_PHONE", "phone"),
    ("android.permission.READ_CALL_LOG", "phone"),
    ("android.permission.WRITE_CALL_LOG", "phone"),
    ("android.permission.READ_SMS", "sms"),
    ("android.permission.SEND_SMS", "sms"),
    ("android.permission.RECEIVE_SMS", "sms"),
    ("android.permission.BODY_SENSORS", "sensors"),
    ("android.permission.BODY_SENSORS_BACKGROUND", "sensors"),
];

/// Android permissions an app may ask the person for while it runs, and the word of each
/// (`foreign.android.<word>`). The person answers in the system dialog and may change the
/// answer in the settings; nothing of this list is ever granted at installation.
pub const ANDROID_ON_REQUEST: [(&str, &str); 9] = [
    ("android.permission.CAMERA", "camera"),
    ("android.permission.RECORD_AUDIO", "microphone"),
    ("android.permission.ACCESS_FINE_LOCATION", "location"),
    ("android.permission.ACCESS_COARSE_LOCATION", "location"),
    ("android.permission.ACCESS_BACKGROUND_LOCATION", "location"),
    ("android.permission.READ_CONTACTS", "contacts"),
    ("android.permission.WRITE_CONTACTS", "contacts"),
    ("android.permission.GET_ACCOUNTS", "contacts"),
    ("android.permission.POST_NOTIFICATIONS", "notifications"),
];

/// The words of [`ANDROID_ON_REQUEST`], in the order the surfaces list them.
pub const ANDROID_WORDS: [&str; 5] = [
    "camera",
    "microphone",
    "location",
    "contacts",
    "notifications",
];

/// The words whose device or service an Android app can reach on this version of the
/// system. A permission of another word is recorded when the person decides, but an app
/// that asks is told "not available" and nothing is asked: no answer is ever given for
/// show.
pub const ANDROID_AVAILABLE: [&str; 1] = ["notifications"];

/// The word of an Android permission the person may be asked for.
pub fn android_word(permission: &str) -> Option<&'static str> {
    ANDROID_ON_REQUEST
        .iter()
        .find(|(p, _)| *p == permission)
        .map(|(_, w)| *w)
}

/// Whether an Android app can use what `word` names on this version of the system.
pub fn android_available(word: &str) -> bool {
    ANDROID_AVAILABLE.contains(&word)
}

/// What the person decided about one Android permission of an app.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AndroidState {
    /// Not decided: the app may ask.
    #[default]
    NotAsked,
    /// Allowed from now on.
    Granted,
    /// Refused: the app is not asked for again until the person changes it.
    Denied,
}

/// One Android permission an app declares and may ask for ([`ANDROID_WORDS`]).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AndroidPermission {
    /// Its word.
    pub word: String,
    /// The person's decision.
    pub state: AndroidState,
    /// Whether an Android app can use it on this version ([`android_available`]).
    pub available: bool,
}

/// Longest line an Android app's runtime sends or gets ([`AndroidLine`]).
pub const MAX_ANDROID_LINE: usize = 1024;
/// Answers to an Android app's line ([`AndroidLineReply::answer`]).
pub const ANDROID_GRANTED: &str = "granted";
/// The permission is refused.
pub const ANDROID_DENIED: &str = "denied";
/// What the permission names cannot be used by Android apps on this version.
pub const ANDROID_UNAVAILABLE: &str = "unavailable";
/// Done (a notification was shown or withdrawn).
pub const ANDROID_OK: &str = "ok";
/// The line was not understood or could not be handled.
pub const ANDROID_ERROR: &str = "error";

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
    /// permission words: `phone`, `sms`, `sensors`).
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

/// `foreign.set_android` – the person's decision about one Android permission of an
/// app (settings). Takes effect at once: the running app is answered by it at its next
/// check.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetAndroid {
    /// App id.
    pub id: String,
    /// Word of [`ANDROID_WORDS`] the app declares.
    pub word: String,
    /// Allow (`true`) or refuse.
    pub allow: bool,
}

/// `foreign.android_line` – one line of the running Android app `id` to the system,
/// passed on by the launcher from the app's cell (the cell has no bus):
///
/// * `query <android permission>` – answers [`ANDROID_GRANTED`] or [`ANDROID_DENIED`];
/// * `ask <android permission>` – asks the person in the system dialog when nothing is
///   decided; answers as above or [`ANDROID_UNAVAILABLE`];
/// * `notify <number> <title, hex of UTF-8> <text, hex of UTF-8>` and `cancel <number>` –
///   a notification of the app (needs `notifications`); answers [`ANDROID_OK`] or
///   [`ANDROID_DENIED`].
///
/// Everything in the line is written by the app: data, never trusted.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AndroidLine {
    /// App id (the launcher knows whose cell wrote the line).
    pub id: String,
    /// The line (at most [`MAX_ANDROID_LINE`] bytes, printable ASCII).
    pub line: String,
}

/// Answer to [`AndroidLine`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AndroidLineReply {
    /// One word for the app's runtime.
    pub answer: String,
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
}

/// `foreign.runtime_update` – updates the packages of the Linux area from its
/// sources (in the installation cell; answers with a job like [`Install`]).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RuntimeUpdate {}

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
    SetAndroid,
    AndroidLine,
    AndroidLineReply,
    Remove,
    RuntimeState,
    RuntimeStateReply,
    RuntimeUpdate,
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
call!(SetAndroid, "set_android", OutcomeReply);
call!(AndroidLine, "android_line", AndroidLineReply);
call!(Remove, "remove", OutcomeReply);
call!(RuntimeState, "runtime_state", RuntimeStateReply);
call!(RuntimeUpdate, "runtime_update", InstallReply);

impl Topic for Progress {
    const TOPIC: &'static str = "foreign.progress";
}

impl Topic for Changed {
    const TOPIC: &'static str = "foreign.changed";
}

#[cfg(test)]
#[path = "foreign_tests.rs"]
mod tests;
