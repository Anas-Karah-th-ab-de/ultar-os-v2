//! Contract of the file that another device sent and that now lies in the inbox
//! (`mesh.received`): the shell tells the person ("beelink sent report.pdf") and offers to
//! open the file again, which the mesh does once by itself when it arrives. Where such files
//! go is the person's choice (`mesh.inbox`, `mesh.set_inbox`; Settings › Mesh): a folder of
//! their areas, the downloads until one is chosen.

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// The person's areas a received file may go to: never the trash, never a drive.
pub const INBOX_AREAS: [&str; 7] = [
    "home",
    "documents",
    "downloads",
    "media-pictures",
    "media-music",
    "media-videos",
    "desktop",
];

/// Longest place of the folder for received files, in bytes.
pub const MAX_INBOX: usize = 1024;

/// Deepest folder below an area.
pub const MAX_INBOX_DEPTH: usize = 16;

/// `mesh.inbox` – where received files go now.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Inbox;

/// Reply to [`Inbox`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct InboxPlace {
    /// The folder as `files://<area>/<folder>/…` ([`inbox_ok`]); empty: the downloads.
    pub place: String,
}

/// `mesh.set_inbox` – received files go to this folder from now on (empty: the downloads).
/// Refused (`Done { ok: false }`) when the place is not one of the person's folders
/// ([`inbox_ok`]). A mesh that keeps received files in a folder of its own (not through the
/// launcher) offers neither this call nor [`Inbox`] (`UnknownMethod`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SetInbox {
    /// The folder, as in [`InboxPlace::place`].
    pub place: String,
}

impl Message for Inbox {
    const VERSION: u16 = 1;
}

impl Message for InboxPlace {
    const VERSION: u16 = 1;
}

impl Message for SetInbox {
    const VERSION: u16 = 1;
}

impl Call for Inbox {
    const SERVICE: &'static str = super::mesh::SERVICE;
    const METHOD: &'static str = "inbox";
    type Reply = InboxPlace;
}

impl Call for SetInbox {
    const SERVICE: &'static str = super::mesh::SERVICE;
    const METHOD: &'static str = "set_inbox";
    type Reply = super::mesh::Done;
}

/// One part of a place, percent-decoded (`None`: a broken escape or not UTF-8).
fn decoded(part: &str) -> Option<String> {
    let raw = part.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = std::str::from_utf8(raw.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The area and the folders `place` names (`files://<area>/<folder>/…`, the last `/` may be
/// left out), decoded; `None` for anything that is not a folder of the person's areas: another
/// scheme, the trash, a drive, `.` or `..`, a hidden name, an encoded `/`, a control character,
/// too long or too deep. The empty place (the downloads) names nothing.
pub fn inbox_folders(place: &str) -> Option<(String, Vec<String>)> {
    if place.len() > MAX_INBOX || place.chars().any(char::is_control) {
        return None;
    }
    let rest = place.strip_prefix("files://")?;
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let mut parts = Vec::new();
    for raw in rest.split('/') {
        let part = decoded(raw)?;
        let plain = !part.is_empty() && !part.starts_with('.') && part.len() <= 255;
        let odd = part.contains(['/', '\\']) || part.chars().any(char::is_control);
        if !plain || odd || parts.len() > MAX_INBOX_DEPTH {
            return None;
        }
        parts.push(part);
    }
    let mut parts = parts.into_iter();
    let area = parts.next().filter(|a| INBOX_AREAS.contains(&a.as_str()))?;
    Some((area, parts.collect()))
}

/// Whether `place` can be the folder for received files: empty (the downloads) or one of
/// the person's folders ([`inbox_folders`]).
pub fn inbox_ok(place: &str) -> bool {
    place.is_empty() || inbox_folders(place).is_some()
}

/// `mesh.received` – a file arrived from a paired device (the person accepted it).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileReceived {
    /// The offer it came with (see [`crate::messages::mesh::HandoffProgress`]).
    pub offer: u64,
    /// Name of the device that sent it.
    pub from_name: String,
    /// The file's name.
    pub title: String,
    /// Where it lies (`file://` and an absolute path in the inbox).
    pub uri: String,
}

impl Message for FileReceived {
    const VERSION: u16 = 1;
}

impl Topic for FileReceived {
    const TOPIC: &'static str = "mesh.received";
    const RETAINED: bool = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_of_the_persons_areas_takes_received_files() {
        for good in [
            "",
            "files://documents/",
            "files://downloads",
            "files://documents/Verbund/",
            "files://media-pictures/Urlaub%202026/",
            "files://desktop/%D9%85%D9%84%D9%81%D8%A7%D8%AA/",
        ] {
            assert!(inbox_ok(good), "{good}");
        }
        assert_eq!(
            inbox_folders("files://documents/Projekte/A%20B"),
            Some(("documents".into(), vec!["Projekte".into(), "A B".into()]))
        );
        let deep = format!("files://documents/{}", "a/".repeat(MAX_INBOX_DEPTH + 1));
        let long = format!("files://documents/{}", "a".repeat(MAX_INBOX));
        for bad in [
            "files://trash/",
            "files://removable/stick/",
            "files://etc/",
            "file:///data/ultar/areas/documents/",
            "/data/ultar/areas/documents",
            "files://documents/../../etc/",
            "files://documents/%2E%2E/",
            "files://documents/a%2Fb/",
            "files://documents/.hidden/",
            "files://documents//x/",
            "files://documents/a%0Ab/",
            "files://documents/a%zz/",
            "files://",
            deep.as_str(),
            long.as_str(),
        ] {
            assert!(!inbox_ok(bad), "{bad}");
        }
        assert_eq!(Inbox::METHOD, "inbox");
        assert_eq!(SetInbox::METHOD, "set_inbox");
        assert_eq!(SetInbox::SERVICE, "mesh");
    }
}
