//! Android permissions asked while the app runs, and its notifications
//! (`docs/archiv/integration/ultar-foreign.md` § Android permissions).
//!
//! The app's cell has no bus. Its runtime writes one line to the launcher (which knows
//! whose cell wrote it) and the launcher passes it on as `foreign.android_line`. This
//! module reads such a line and says what the service does with it. Every word of the
//! line is written by the app: nothing here trusts it, and no answer is given for show –
//! what Android apps cannot use on this version is answered "unavailable" without asking.

use crate::state::AppRecord;
use ultar_bus::messages::foreign::{
    android_word, AndroidState, ANDROID_AVAILABLE, ANDROID_NOT_GRANTED, MAX_ANDROID_LINE,
};
use ultar_bus::messages::sysdialog::Permission;

/// Longest title of an app's notification (characters).
const MAX_TITLE: usize = 96;
/// Longest text of an app's notification (characters).
const MAX_TEXT: usize = 320;

/// What the app's runtime wants.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Line {
    /// Whether the permission is granted (never asks the person).
    Query(String),
    /// Ask the person for the permission when nothing is decided.
    Ask(String),
    /// Show (or replace) the app's notification `number`.
    Notify {
        /// The app's own number of the notification.
        number: u32,
        /// Title, written by the app.
        title: String,
        /// Text, written by the app.
        text: String,
    },
    /// Withdraw the app's notification `number`.
    Cancel(u32),
    /// The device's position (needs `location`).
    Location,
    /// The person's contacts from this offset on (needs `contacts`).
    Contacts(u32),
    /// The app is about to read the camera's pictures from the camera service (needs
    /// `camera`).
    Camera,
    /// How many cameras the device has (for an app that declares the camera; no pictures).
    Cameras,
    /// The launcher: the app's instance ended ("this time only" ends with it).
    Ended {
        /// It ended by itself after its runtime had said that the memory was used up.
        memory: bool,
    },
}

/// The answer to a permission line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// Granted.
    Granted,
    /// Refused.
    Denied,
    /// Android apps cannot use it on this version.
    Unavailable,
    /// The person is asked for this word.
    AskPerson(&'static str),
}

fn permission_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

/// Text written by the app from its hex form: valid UTF-8, no control characters, cut to
/// `max` characters.
fn written(hex: &str, max: usize) -> Option<String> {
    if hex == "-" {
        return Some(String::new());
    }
    if !hex.len().is_multiple_of(2) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect();
    let text = String::from_utf8(bytes).ok()?;
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max)
        .collect();
    Some(clean.trim().to_owned())
}

/// Reads a line of an app's runtime (`None`: not understood).
pub fn parse(line: &str) -> Option<Line> {
    if line.len() > MAX_ANDROID_LINE || !line.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
        return None;
    }
    let mut words = line.split(' ');
    let verb = words.next()?;
    let parsed = match verb {
        "query" => Line::Query(words.next().filter(|p| permission_ok(p))?.to_owned()),
        "ask" => Line::Ask(words.next().filter(|p| permission_ok(p))?.to_owned()),
        "notify" => Line::Notify {
            number: words.next()?.parse().ok()?,
            title: written(words.next()?, MAX_TITLE)?,
            text: written(words.next()?, MAX_TEXT)?,
        },
        "cancel" => Line::Cancel(words.next()?.parse().ok()?),
        "location" => Line::Location,
        "contacts" => Line::Contacts(
            words
                .next()
                .filter(|w| w.len() <= 6 && w.bytes().all(|b| b.is_ascii_digit()))?
                .parse()
                .ok()?,
        ),
        "camera" => Line::Camera,
        "cameras" => Line::Cameras,
        "ended" => Line::Ended {
            memory: match words.next() {
                None => false,
                Some("memory") => true,
                Some(_) => return None,
            },
        },
        _ => return None,
    };
    words.next().is_none().then_some(parsed)
}

/// The words of [`ultar_bus::messages::foreign::ANDROID_WORDS`] the app's manifest
/// declares (`permissions`: the Android names it asks for), in that order.
pub fn declared(permissions: &[String]) -> Vec<String> {
    ultar_bus::messages::foreign::ANDROID_WORDS
        .iter()
        .filter(|w| {
            permissions
                .iter()
                .any(|p| android_word(p).is_some_and(|x| x == **w))
        })
        .map(|w| (*w).to_owned())
        .collect()
}

/// What `record` gets for the Android permission `permission`. `once`: granted "this
/// time only" to the running instance; `may_ask`: the line asks (a query never does).
pub fn verdict(record: &AppRecord, once: bool, permission: &str, may_ask: bool) -> Verdict {
    verdict_with(record, once, permission, may_ask, &ANDROID_AVAILABLE)
}

/// [`verdict`] for a system on which Android apps can use the words `available` (the
/// contract's list on a device; a test names its own).
pub fn verdict_with(
    record: &AppRecord,
    once: bool,
    permission: &str,
    may_ask: bool,
    available: &[&str],
) -> Verdict {
    if ANDROID_NOT_GRANTED.iter().any(|(p, _)| *p == permission) {
        return Verdict::Denied;
    }
    let Some(word) = android_word(permission) else {
        return Verdict::Denied;
    };
    // Android's own rule: an app gets only what its manifest declares
    if !record.apk.android.declared.iter().any(|w| w == word) {
        return Verdict::Denied;
    }
    if !available.contains(&word) {
        return if may_ask {
            Verdict::Unavailable
        } else {
            Verdict::Denied
        };
    }
    match record.apk.android.state(word) {
        AndroidState::Granted => Verdict::Granted,
        AndroidState::Denied => Verdict::Denied,
        AndroidState::NotAsked if once => Verdict::Granted,
        AndroidState::NotAsked if may_ask => Verdict::AskPerson(word),
        AndroidState::NotAsked => Verdict::Denied,
    }
}

/// The system dialog's permission for a word (`None`: the dialog has no such question).
pub fn dialog_permission(word: &str) -> Option<Permission> {
    match word {
        "camera" => Some(Permission::Camera),
        "microphone" => Some(Permission::Microphone),
        "location" => Some(Permission::Location),
        "notifications" => Some(Permission::Notifications),
        "phone" => Some(Permission::Phone),
        "contacts" => Some(Permission::Contacts),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::{AndroidDecisions, ApkFacts};

    pub(crate) fn app(declared: &[&str]) -> AppRecord {
        AppRecord {
            id: "foreign.apk-chat".into(),
            name: "Chat".into(),
            names: Vec::new(),
            source: "apk".into(),
            package: "org.example.chat".into(),
            entry: "org.example.chat".into(),
            version: "1".into(),
            icon: String::new(),
            exec: crate::apk::RUN.into(),
            args: Vec::new(),
            network: true,
            lan: false,
            folders: Vec::new(),
            microphone: false,
            apk: ApkFacts {
                version_code: 1,
                android: AndroidDecisions {
                    declared: declared.iter().map(|w| (*w).to_owned()).collect(),
                    ..AndroidDecisions::default()
                },
                ..ApkFacts::default()
            },
        }
    }

    const NOTES: &str = "android.permission.POST_NOTIFICATIONS";
    const CAMERA: &str = "android.permission.CAMERA";
    const LOCATION: &str = "android.permission.ACCESS_FINE_LOCATION";

    #[test]
    fn lines_are_read_strictly() {
        assert_eq!(
            parse("query android.permission.CAMERA"),
            Some(Line::Query(CAMERA.into()))
        );
        assert_eq!(
            parse(&format!("ask {NOTES}")),
            Some(Line::Ask(NOTES.into()))
        );
        assert_eq!(
            parse("notify 7 d985d8b1d8add8a8d8a7 4f6e650a74776f"),
            Some(Line::Notify {
                number: 7,
                title: "مرحبا".into(),
                text: "One two".into()
            })
        );
        assert_eq!(
            parse("notify 7 - -").map(|l| matches!(l, Line::Notify { .. })),
            Some(true)
        );
        assert_eq!(parse("cancel 7"), Some(Line::Cancel(7)));
        assert_eq!(parse("ended"), Some(Line::Ended { memory: false }));
        assert_eq!(parse("ended memory"), Some(Line::Ended { memory: true }));
        assert_eq!(parse("ended early"), None);
        assert_eq!(parse("ended memory now"), None);
        for bad in [
            "",
            "ask",
            "ask a/b",
            "ask android.permission.CAMERA extra",
            "notify x 00 00",
            "notify 1 zz 00",
            "notify 1 ff 00",
            "notify 1 0 00",
            "grant android.permission.CAMERA",
            "query android.permission.CAMERA\u{7}",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
        assert_eq!(
            parse(&format!("query {}", "a".repeat(MAX_ANDROID_LINE))),
            None
        );
        let (title, text) = ("61".repeat(100), "61".repeat(330));
        let Some(Line::Notify { title, text, .. }) = parse(&format!("notify 1 {title} {text}"))
        else {
            panic!("long texts are cut, not refused");
        };
        assert_eq!(
            (title.chars().count(), text.chars().count()),
            (MAX_TITLE, MAX_TEXT)
        );
    }

    #[test]
    fn the_data_lines_are_read_strictly() {
        assert_eq!(parse("location"), Some(Line::Location));
        assert_eq!(parse("camera"), Some(Line::Camera));
        assert_eq!(parse("cameras"), Some(Line::Cameras));
        assert_eq!(parse("contacts 0"), Some(Line::Contacts(0)));
        assert_eq!(parse("contacts 120"), Some(Line::Contacts(120)));
        for bad in [
            "location 1",
            "contacts",
            "contacts -1",
            "contacts +1",
            "contacts 1234567",
            "contacts 0 0",
            "camera 0",
            "camera full",
            "cameras 1",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn nothing_is_granted_that_was_not_declared_decided_or_available() {
        let mut a = app(&["notifications", "location"]);
        // nothing decided: a query never asks, an ask goes to the person
        assert_eq!(verdict(&a, false, NOTES, false), Verdict::Denied);
        assert_eq!(
            verdict(&a, false, NOTES, true),
            Verdict::AskPerson("notifications")
        );
        assert_eq!(
            verdict(&a, true, NOTES, false),
            Verdict::Granted,
            "this time only"
        );
        a.apk.android.set("notifications", true);
        assert_eq!(verdict(&a, false, NOTES, true), Verdict::Granted);
        a.apk.android.set("notifications", false);
        assert_eq!(
            verdict(&a, false, NOTES, true),
            Verdict::Denied,
            "not asked again"
        );
        assert_eq!(
            verdict(&a, true, NOTES, true),
            Verdict::Denied,
            "a refusal ends 'once'"
        );
        // the position is not reachable by Android apps on this version: never for show
        a.apk.android.set("location", true);
        assert_eq!(verdict(&a, false, LOCATION, true), Verdict::Unavailable);
        assert_eq!(verdict(&a, true, LOCATION, false), Verdict::Denied);
        // not declared in the manifest, never granted here, unknown
        let quiet = app(&[]);
        assert_eq!(verdict(&quiet, true, NOTES, true), Verdict::Denied);
        assert_eq!(
            verdict(&a, true, "android.permission.READ_SMS", true),
            Verdict::Denied
        );
        assert_eq!(
            verdict(&a, true, "android.permission.INVENTED", true),
            Verdict::Denied
        );
    }

    #[test]
    fn the_declared_words_come_from_the_manifest() {
        let asked = [
            "android.permission.INTERNET".to_owned(),
            NOTES.to_owned(),
            "android.permission.ACCESS_FINE_LOCATION".to_owned(),
            "android.permission.ACCESS_COARSE_LOCATION".to_owned(),
            "android.permission.READ_SMS".to_owned(),
        ];
        assert_eq!(declared(&asked), vec!["location", "notifications"]);
        assert!(dialog_permission("notifications").is_some());
        assert_eq!(dialog_permission("contacts"), Some(Permission::Contacts));
        // no provider, no question: the dialog is never opened for these
        assert!(dialog_permission("sms").is_none());
    }
}
