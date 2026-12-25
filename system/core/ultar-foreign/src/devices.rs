//! What an Android app reads of the device through its line to the system: the position
//! and the person's contacts (`docs/archiv/integration/ultar-foreign.md` § Camera, location,
//! contacts).
//!
//! This module holds the two **provider interfaces** ([`LocationSource`],
//! [`ContactsSource`]), the decision who gets an answer ([`location_answer`],
//! [`contacts_answer`]) and the form of the answer line. It holds no data and invents
//! none: a system without a provider answers "unavailable" ([`Devices::default`]), and an
//! answer only ever carries what the provider handed over. The provider of contacts is
//! the contacts service ([`crate::contacts::BusContacts`]); there is none for positions
//! yet.

use crate::android::{self, Verdict};
use crate::state::AppRecord;
use ultar_bus::messages::foreign::{
    android_answer_ok, ANDROID_COUNT, ANDROID_DENIED, ANDROID_ERROR, ANDROID_FIX, ANDROID_LIST,
    ANDROID_LIST_END, ANDROID_NONE, ANDROID_READY, ANDROID_UNAVAILABLE, MAX_ANDROID_LINE,
};

/// The Android permission whose word is `location`.
const LOCATION: &str = "android.permission.ACCESS_FINE_LOCATION";
/// The Android permission whose word is `contacts` (reading).
const CONTACTS: &str = "android.permission.READ_CONTACTS";
/// The Android permission whose word is `camera`.
pub const CAMERA: &str = "android.permission.CAMERA";
/// Most contacts an app is ever handed.
pub const MAX_CONTACTS: usize = 2000;
/// Longest name of a contact in the answer (bytes of UTF-8).
pub const MAX_NAME_BYTES: usize = 96;
/// Longest number of a contact in the answer (bytes).
pub const MAX_NUMBER_BYTES: usize = 32;
/// A position older than this is not handed out as the device's position.
pub const MAX_FIX_AGE_MS: u64 = 30_000;

/// A position of the device as its receiver measured it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fix {
    /// Latitude in degrees, north positive.
    pub latitude_deg: f64,
    /// Longitude in degrees, east positive.
    pub longitude_deg: f64,
    /// Height above the ellipsoid in metres.
    pub altitude_m: f64,
    /// Horizontal accuracy in metres, if the receiver estimates it.
    pub accuracy_m: Option<f32>,
    /// Speed over ground in metres per second.
    pub speed_mps: f32,
    /// Course over ground in degrees from north.
    pub course_deg: f32,
    /// Time of the fix in milliseconds since the Unix epoch (UTC).
    pub unix_time_ms: u64,
}

/// The system's source of positions (a location service). `None`: no position right now.
pub trait LocationSource {
    /// The newest position the receiver measured.
    fn fix(&self) -> Option<Fix>;
}

/// One contact of the person.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Contact {
    /// Name as the person wrote it.
    pub name: String,
    /// Phone number.
    pub number: String,
}

/// A part of the person's contacts, as the store hands it out.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ContactsPart {
    /// The contacts of this part, in the store's order.
    pub contacts: Vec<Contact>,
    /// How many contacts the person keeps in all.
    pub total: u32,
}

/// The system's store of the person's contacts. Read only: an app from another system
/// never writes contacts through this interface.
pub trait ContactsSource {
    /// The contacts from position `offset` on in the store's stable order – as many as
    /// the store hands out at once, at least one while there are more. `None`: the
    /// contacts cannot be read right now (nobody is in front, the store is damaged or
    /// does not answer); the app is then told so and gets no list, not even an empty one.
    fn contacts(&self, offset: u32) -> Option<ContactsPart>;
}

/// The providers this system has. Without one the matching line is answered
/// "unavailable"; the word must then not be in the contract's list of available words.
#[derive(Default)]
pub struct Devices {
    /// Positions.
    pub location: Option<Box<dyn LocationSource + Send>>,
    /// Contacts.
    pub contacts: Option<Box<dyn ContactsSource + Send>>,
    /// The kernel's camera node (it exists while a camera is connected). Only looked at,
    /// never opened here: the pictures are the camera service's.
    pub camera_node: Option<std::path::PathBuf>,
}

/// Why an app gets no data for `permission` (`None`: it may read). `available`: the words
/// Android apps can use on this system.
fn refusal(
    record: &AppRecord,
    once: bool,
    permission: &str,
    available: &[&str],
) -> Option<&'static str> {
    match android::verdict_with(record, once, permission, false, available) {
        Verdict::Granted => None,
        Verdict::Unavailable => Some(ANDROID_UNAVAILABLE),
        // a data line never asks the person: the app asks first, like on Android
        Verdict::Denied | Verdict::AskPerson(_) => Some(ANDROID_DENIED),
    }
}

fn plausible(fix: &Fix) -> bool {
    let finite = [fix.latitude_deg, fix.longitude_deg, fix.altitude_m]
        .iter()
        .all(|v| v.is_finite())
        && fix.speed_mps.is_finite()
        && fix.course_deg.is_finite()
        && fix.accuracy_m.is_none_or(f32::is_finite);
    finite
        && (-90.0..=90.0).contains(&fix.latitude_deg)
        && (-180.0..=180.0).contains(&fix.longitude_deg)
        && fix.altitude_m.abs() < 100_000.0
        && (0.0..1_000_000.0).contains(&fix.speed_mps)
        && (0.0..=360.0).contains(&fix.course_deg)
        && fix
            .accuracy_m
            .is_none_or(|a| (0.0..1_000_000.0).contains(&a))
}

/// The answer to the line `location` of the app `record`. `now_ms`: the clock (Unix,
/// milliseconds); a position that is implausible, from the future or older than
/// [`MAX_FIX_AGE_MS`] is not handed out.
pub fn location_answer(
    record: &AppRecord,
    once: bool,
    available: &[&str],
    source: Option<&dyn LocationSource>,
    now_ms: u64,
) -> String {
    // without a provider nothing can be read, whatever the list of words says
    let Some(source) = source else {
        return ANDROID_UNAVAILABLE.to_owned();
    };
    if let Some(word) = refusal(record, once, LOCATION, available) {
        return word.to_owned();
    }
    let fresh = |f: &Fix| {
        f.unix_time_ms <= now_ms.saturating_add(1000)
            && now_ms.saturating_sub(f.unix_time_ms) <= MAX_FIX_AGE_MS
    };
    let Some(fix) = source.fix().filter(|f| plausible(f) && fresh(f)) else {
        return ANDROID_NONE.to_owned();
    };
    let accuracy = fix
        .accuracy_m
        .map_or_else(|| "-".to_owned(), |a| format!("{a:.1}"));
    let line = format!(
        "{ANDROID_FIX} {:.7} {:.7} {:.1} {accuracy} {:.2} {:.1} {}",
        fix.latitude_deg,
        fix.longitude_deg,
        fix.altitude_m,
        fix.speed_mps,
        fix.course_deg,
        fix.unix_time_ms
    );
    if android_answer_ok(&line) {
        line
    } else {
        ANDROID_NONE.to_owned()
    }
}

/// `text` without control characters, cut to `max` bytes at a character, as hex of UTF-8.
fn hex(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for c in text.trim().chars().filter(|c| !c.is_control()) {
        let mut buf = [0u8; 4];
        let bytes = c.encode_utf8(&mut buf).as_bytes();
        if used + bytes.len() > max {
            break;
        }
        used += bytes.len();
        for b in bytes {
            out.push_str(&format!("{b:02x}"));
        }
    }
    out
}

/// The answer to the line `contacts <offset>` of the app `record`: as many contacts from
/// `offset` on as fit one line (and as the store handed out at once), and where the next
/// page starts. The store is asked only for an app that may read.
pub fn contacts_answer(
    record: &AppRecord,
    once: bool,
    available: &[&str],
    source: Option<&dyn ContactsSource>,
    offset: u32,
) -> String {
    let Some(source) = source else {
        return ANDROID_UNAVAILABLE.to_owned();
    };
    if let Some(word) = refusal(record, once, CONTACTS, available) {
        return word.to_owned();
    }
    let Some(part) = source.contacts(offset) else {
        return ANDROID_ERROR.to_owned();
    };
    let all = usize::try_from(part.total).map_or(MAX_CONTACTS, |t| t.min(MAX_CONTACTS));
    let from = usize::try_from(offset).map_or(all, |o| o.min(all));
    let (mut page, mut at) = (String::new(), from);
    for contact in part.contacts.iter().take(all - from) {
        let (name, number) = (
            hex(&contact.name, MAX_NAME_BYTES),
            hex(&contact.number, MAX_NUMBER_BYTES),
        );
        // a contact without a number is nothing an app can use
        if !number.is_empty() {
            let name = if name.is_empty() { "-" } else { name.as_str() };
            // the head "list <next>" is at most 5 + 4 bytes
            if 10 + page.len() + name.len() + number.len() + 2 > MAX_ANDROID_LINE {
                break;
            }
            page.push_str(&format!(" {name} {number}"));
        }
        at += 1;
    }
    // the end – also when the store handed out nothing although it counts more: a page
    // that does not move on would be asked for again and again
    if at >= all || at == from {
        format!("{ANDROID_LIST} {ANDROID_LIST_END}{page}")
    } else {
        format!("{ANDROID_LIST} {at}{page}")
    }
}

/// The answer to the line `cameras` of the app `record`: `count 1` when the device has a
/// camera (`present`) that Android apps can use and the app's manifest declares the camera,
/// otherwise `count 0`. As on Android this needs no answer of the person: it says that
/// there is a camera, nothing more.
pub fn cameras_answer(record: &AppRecord, available: &[&str], present: bool) -> String {
    let declared = record.apk.android.declared.iter().any(|w| w == "camera");
    let count = u8::from(declared && available.contains(&"camera") && present);
    format!("{ANDROID_COUNT} {count}")
}

/// The answer to the line `camera` of the app `record`. `prepare` tells the camera
/// service that an allowed app is coming (`None`: no camera service answers; `Some(false)`:
/// the device has no camera) – it is called only for an app the person allowed, so a
/// refused app can neither start the camera service nor learn whether there is a camera.
/// The pictures themselves never come this way, and the camera service decides by itself
/// whom it serves (`foreign.cameras`).
pub fn camera_answer(
    record: &AppRecord,
    once: bool,
    available: &[&str],
    prepare: impl FnOnce() -> Option<bool>,
) -> &'static str {
    if let Some(word) = refusal(record, once, CAMERA, available) {
        return word;
    }
    match prepare() {
        Some(true) => ANDROID_READY,
        Some(false) => ANDROID_NONE,
        None => ANDROID_UNAVAILABLE,
    }
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
