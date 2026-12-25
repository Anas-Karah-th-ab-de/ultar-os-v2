//! Android part of the contract of `ultar-foreign` (re-exported by [`super::foreign`]):
//! which Android permissions an app from another system may ask the person for, which it
//! never gets, and the line an app's runtime sends from its cell
//! (`docs/archiv/integration/ultar-foreign.md`, "Android permissions").

use super::foreign::{OutcomeReply, SERVICE};
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Android permissions that apps from other systems never get here, and the word the
/// surfaces show for each (`foreign.android.<word>`).
pub const ANDROID_NOT_GRANTED: [(&str, &str); 7] = [
    ("android.permission.READ_CALL_LOG", "call_log"),
    ("android.permission.WRITE_CALL_LOG", "call_log"),
    ("android.permission.READ_SMS", "sms"),
    ("android.permission.SEND_SMS", "sms"),
    ("android.permission.RECEIVE_SMS", "sms"),
    ("android.permission.BODY_SENSORS", "sensors"),
    ("android.permission.BODY_SENSORS_BACKGROUND", "sensors"),
];

/// Android permissions an app may ask the person for while it runs, and the word of each
/// (`foreign.android.<word>`). The person answers in the system dialog and may change the
/// answer in the settings; nothing of this list is ever granted at installation.
pub const ANDROID_ON_REQUEST: [(&str, &str); 12] = [
    ("android.permission.CAMERA", "camera"),
    ("android.permission.RECORD_AUDIO", "microphone"),
    ("android.permission.ACCESS_FINE_LOCATION", "location"),
    ("android.permission.ACCESS_COARSE_LOCATION", "location"),
    ("android.permission.ACCESS_BACKGROUND_LOCATION", "location"),
    ("android.permission.READ_CONTACTS", "contacts"),
    ("android.permission.WRITE_CONTACTS", "contacts"),
    ("android.permission.GET_ACCOUNTS", "contacts"),
    ("android.permission.POST_NOTIFICATIONS", "notifications"),
    ("android.permission.READ_PHONE_STATE", "phone"),
    ("android.permission.READ_PHONE_NUMBERS", "phone"),
    ("android.permission.CALL_PHONE", "phone"),
];

/// The words of [`ANDROID_ON_REQUEST`], in the order the surfaces list them.
pub const ANDROID_WORDS: [&str; 6] = [
    "camera",
    "microphone",
    "location",
    "contacts",
    "notifications",
    "phone",
];

/// The words whose device or service an Android app can reach on this version of the
/// system. A permission of another word is recorded when the person decides, but an app
/// that asks is told "not available" and nothing is asked: no answer is ever given for
/// show. `phone` is what the Android runtime knows of the device's telephony – on a device
/// without a SIM that is "no SIM, no number", exactly as on a tablet. `microphone` is the
/// sound server's capture stream of the app (only while the person's answer is yes).
/// `camera` is the camera service's stream of pictures for the app ([`super::camera`]; only
/// while the person's answer is yes).
/// `contacts` are the contacts of the person in front, read from the contacts service
/// ([`super::contacts`]) page by page and only for the app the person allowed; an app
/// never writes them.
pub const ANDROID_AVAILABLE: [&str; 5] =
    ["camera", "contacts", "microphone", "notifications", "phone"];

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
/// Allowed, but the system has no position right now (answer to `location`).
pub const ANDROID_NONE: &str = "none";
/// Allowed, and the camera service expects the app at its stream socket (answer to `camera`).
pub const ANDROID_READY: &str = "ready";
/// First word of the number of cameras (answer to `cameras`).
pub const ANDROID_COUNT: &str = "count";
/// First word of a position (answer to `location`).
pub const ANDROID_FIX: &str = "fix";
/// First word of a page of contacts (answer to `contacts <offset>`).
pub const ANDROID_LIST: &str = "list";
/// Second word of the last page of contacts.
pub const ANDROID_LIST_END: &str = "end";

/// Whether `answer` may be written back into an app's cell: one line of at most
/// [`MAX_ANDROID_LINE`] bytes of lower-case letters, digits, spaces, `.` and `-`, starting
/// with a letter. The launcher writes nothing else, whatever the answering service sent.
pub fn android_answer_ok(answer: &str) -> bool {
    answer.len() <= MAX_ANDROID_LINE
        && answer
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase())
        && answer.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b' ' | b'.' | b'-')
        })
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
///   [`ANDROID_DENIED`];
/// * `location` – the device's position (needs `location`); answers
///   `fix <latitude> <longitude> <height m> <accuracy m or -> <speed m/s> <course> <unix ms>`
///   ([`ANDROID_FIX`]), [`ANDROID_NONE`], [`ANDROID_DENIED`] or [`ANDROID_UNAVAILABLE`];
/// * `contacts <offset>` – the person's contacts from `offset` on, read only (needs
///   `contacts`); answers `list <next offset or end> <name, hex> <number, hex> …`
///   ([`ANDROID_LIST`]), [`ANDROID_DENIED`], [`ANDROID_UNAVAILABLE`] or – allowed, but the
///   contacts cannot be read right now (nobody in front, the store damaged or silent) –
///   [`ANDROID_ERROR`]: never an empty list in its place;
/// * `camera` – the app is about to read the camera's pictures from the camera service's
///   stream socket in its cell (needs `camera`); answers [`ANDROID_READY`], [`ANDROID_NONE`]
///   (allowed, but the device has no camera), [`ANDROID_DENIED`] or [`ANDROID_UNAVAILABLE`].
///   The answer is a courtesy: the camera service decides by itself whom it serves;
/// * `cameras` – how many cameras the device has, for an app whose manifest declares the
///   camera (no answer of the person needed, as on Android); answers `count <0 or 1>`
///   ([`ANDROID_COUNT`]).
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
    /// One line for the app's runtime ([`android_answer_ok`]): a word, a position or a
    /// page of contacts.
    pub answer: String,
}

/// `foreign.cameras` – the Android apps the person allowed the camera (for the camera
/// service, which lets no other app from another system near the pictures): the stored
/// answers and, while that app runs, an answer "this time only".
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cameras {}

/// Answer to [`Cameras`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct CamerasReply {
    /// Launcher ids of the apps the person allowed the camera (at most
    /// [`super::foreign::MAX_APPS`]).
    pub apps: Vec<String>,
}

impl Message for SetAndroid {
    const VERSION: u16 = 1;
}
impl Message for AndroidLine {
    const VERSION: u16 = 1;
}
impl Message for AndroidLineReply {
    const VERSION: u16 = 1;
}
impl Message for Cameras {
    const VERSION: u16 = 1;
}
impl Message for CamerasReply {
    const VERSION: u16 = 1;
}

impl Call for SetAndroid {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "set_android";
    type Reply = OutcomeReply;
}

impl Call for AndroidLine {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "android_line";
    type Reply = AndroidLineReply;
}

impl Call for Cameras {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "cameras";
    type Reply = CamerasReply;
}
