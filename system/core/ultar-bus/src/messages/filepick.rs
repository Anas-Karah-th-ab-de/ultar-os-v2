//! Contract of choosing a file or a folder in the Files window ("system picker",
//! `docs/archiv/integration/file-picker.md`): no app asks the person to type a path.
//!
//! An app that needs a place starts Files with a request in the URI
//! ([`request_uri`], `launcher.start`): Files opens as a picker – the person
//! walks to the place and confirms or cancels. Files then says what was chosen
//! once on the topic [`Picked`] and closes that window. The requester knows its
//! answer by the ticket it made up ([`is_ticket`]); it must ignore every other.
//!
//! The answer names the place twice: as the `files://` URI apps open, and as
//! the path the device's services see ([`Choice::path`]) – that is what a
//! setting stores. Only Files may publish the topic (bus policy), so a path in
//! an answer is a place the person really chose in their areas or on a drive.

use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// Fewest bytes of a ticket.
pub const MIN_TICKET: usize = 16;
/// Most bytes of a ticket.
pub const MAX_TICKET: usize = 32;
/// Most files one choice of several takes ([`Purpose::Several`]).
pub const MAX_SEVERAL: usize = 64;

/// What the person is asked to choose.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Purpose {
    /// One file.
    File,
    /// One folder.
    Folder,
    /// A place and a name for a new file ("Save as"): the request's URI names the folder to
    /// start in and, as its last part, the name to suggest; the answer names a file that does
    /// not exist yet in a folder the person chose.
    Save,
    /// One existing file the requester will change ("open" in an app that saves into the
    /// same file). The person chooses exactly as for [`Purpose::File`].
    Edit,
    /// One or more existing files, each as for [`Purpose::Edit`]. Files answers once for every
    /// chosen file (at most [`MAX_SEVERAL`]) and then without a choice, which ends the request.
    /// Only an app from another system asks for it, over its files channel
    /// ([`crate::cellfiles`]): the answer to `launcher.pick` carries one file.
    Several,
}

impl Purpose {
    /// Stable lower-case word (the request URI, i18n keys).
    pub const fn word(self) -> &'static str {
        match self {
            Purpose::File => "file",
            Purpose::Folder => "folder",
            Purpose::Save => "save",
            Purpose::Edit => "edit",
            Purpose::Several => "several",
        }
    }

    /// The purpose a word names.
    pub fn parse(word: &str) -> Option<Purpose> {
        match word {
            "file" => Some(Purpose::File),
            "folder" => Some(Purpose::Folder),
            "save" => Some(Purpose::Save),
            "edit" => Some(Purpose::Edit),
            "several" => Some(Purpose::Several),
            _ => None,
        }
    }
}

/// The chosen place.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Choice {
    /// Its `files://` URI (what apps open).
    pub uri: String,
    /// Its path as the device's services see it (below the person's areas or a
    /// mounted drive).
    pub path: String,
    /// Its shown name (data).
    pub name: String,
}

/// `files.picked` – the end of one request: the choice, or `None` when the
/// person cancelled or closed the window (for [`Purpose::Several`]: that was all).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Picked {
    /// The requester's ticket.
    pub ticket: String,
    /// What was chosen.
    pub choice: Option<Choice>,
    /// "Save as" onto a file that is there: the person said "Replace" in the Files window.
    /// Without it an existing file is never handed over for saving. (Version 2)
    pub replace: bool,
}

impl Message for Picked {
    const VERSION: u16 = 2;
}

impl Topic for Picked {
    const TOPIC: &'static str = "files.picked";
}

/// Whether `text` is a ticket: 16–32 lower-case hex digits.
pub fn is_ticket(text: &str) -> bool {
    (MIN_TICKET..=MAX_TICKET).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The URI that starts Files as a picker at `start` (a `files://` place without
/// a query). `None` when the start or the ticket is not usable.
pub fn request_uri(start: &str, purpose: Purpose, ticket: &str) -> Option<String> {
    if !start.starts_with("files://") || start.contains('?') || !is_ticket(ticket) {
        return None;
    }
    Some(format!("{start}?pick={}&ticket={ticket}", purpose.word()))
}

/// Splits a picker request off a `files://` URI: the place and the request.
/// Anything that is not exactly a request leaves the URI as it is.
pub fn split_request(uri: &str) -> (&str, Option<(Purpose, &str)>) {
    let Some((base, query)) = uri.rsplit_once("?pick=") else {
        return (uri, None);
    };
    if !base.starts_with("files://") {
        return (uri, None);
    }
    let request = query.split_once("&ticket=").and_then(|(word, ticket)| {
        Some((Purpose::parse(word)?, ticket)).filter(|(_, t)| is_ticket(t))
    });
    match request {
        Some(request) => (base, Some(request)),
        None => (uri, None),
    }
}

/// `uri` (a picker request) with the id of the app that asks. Only the launcher adds it: it
/// drops whatever a requester wrote there itself.
pub fn with_asker(uri: &str, app: &str) -> String {
    format!("{uri}&for={app}")
}

/// Splits the asking app's id off a picker request ([`with_asker`]).
pub fn split_asker(uri: &str) -> (&str, Option<&str>) {
    let id_ok = |id: &str| {
        !id.is_empty()
            && id.len() <= 128
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-_".contains(&b))
    };
    match uri.rsplit_once("&for=") {
        Some((request, app)) if split_request(request).1.is_some() => {
            (request, Some(app).filter(|id| id_ok(id)))
        }
        _ => (uri, None),
    }
}

/// `uri` (a picker request with its asker) with the only places the window offers: names of
/// areas (`documents`, `media-pictures`) and `removable` for the drives. Only the launcher
/// adds it, for an app that can use no other place ([`crate::messages::launcher::Pick`]).
pub fn with_places(uri: &str, places: &[String]) -> String {
    format!("{uri}&in={}", places.join(","))
}

/// Splits the offered places off a picker request ([`with_places`]).
pub fn split_places(uri: &str) -> (&str, Option<Vec<&str>>) {
    let name_ok =
        |n: &&str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
    match uri.rsplit_once("&in=") {
        Some((request, list)) if split_asker(request).1.is_some() => {
            (request, Some(list.split(',').filter(name_ok).collect()))
        }
        _ => (uri, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    const TICKET: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn answers_round_trip() {
        for choice in [
            None,
            Some(Choice {
                uri: "files://documents/عقود".into(),
                path: "/data/ultar/areas/documents/عقود".into(),
                name: "عقود".into(),
            }),
        ] {
            let picked = Picked {
                ticket: TICKET.into(),
                choice,
                replace: true,
            };
            assert_eq!(decode::<Picked>(&encode(&picked).unwrap()).unwrap(), picked);
        }
    }

    #[test]
    fn requests_round_trip_through_the_uri() {
        for purpose in [
            Purpose::File,
            Purpose::Folder,
            Purpose::Save,
            Purpose::Edit,
            Purpose::Several,
        ] {
            let uri = request_uri("files://documents/a%20b/", purpose, TICKET).unwrap();
            assert_eq!(
                split_request(&uri),
                ("files://documents/a%20b/", Some((purpose, TICKET)))
            );
            assert_eq!(Purpose::parse(purpose.word()), Some(purpose));
        }
    }

    #[test]
    fn the_asking_app_is_split_off_a_request_only() {
        let uri = request_uri("files://home/", Purpose::Edit, TICKET).unwrap();
        let full = with_asker(&uri, "org.example.notes-2");
        assert_eq!(
            split_asker(&full),
            (uri.as_str(), Some("org.example.notes-2"))
        );
        assert_eq!(split_asker(&uri), (uri.as_str(), None));
        // an id that is none is dropped, a file name that looks like one stays
        assert_eq!(split_asker(&with_asker(&uri, "A B")), (uri.as_str(), None));
        let name = "files://documents/a&for=b";
        assert_eq!(split_asker(name), (name, None));
    }

    #[test]
    fn the_offered_places_follow_the_asking_app_only() {
        let uri = request_uri("files://home/", Purpose::Save, TICKET).unwrap();
        let asked = with_asker(&uri, "office-suite");
        let places = ["documents".to_owned(), "media-pictures".to_owned()];
        let full = with_places(&asked, &places);
        assert_eq!(
            split_places(&full),
            (asked.as_str(), Some(vec!["documents", "media-pictures"]))
        );
        assert_eq!(split_places(&asked), (asked.as_str(), None));
        // without the launcher's word who asks it is no list, and odd names are none
        let own = with_places(&uri, &places);
        assert_eq!(split_places(&own), (own.as_str(), None));
        let odd = with_places(&asked, &["../x".to_owned(), "Trash".to_owned()]);
        assert_eq!(split_places(&odd), (asked.as_str(), Some(Vec::new())));
        assert_eq!(
            split_places("files://home/a&in=b"),
            ("files://home/a&in=b", None)
        );
    }

    #[test]
    fn odd_requests_are_no_requests() {
        assert_eq!(request_uri("trash:///", Purpose::File, TICKET), None);
        assert_eq!(request_uri("files://home/?x", Purpose::File, TICKET), None);
        assert_eq!(request_uri("files://home/", Purpose::File, "short"), None);
        for uri in [
            "files://home/",
            "files://home/?pick=folder",
            "files://home/?pick=folder&ticket=ABCDEF0123456789",
            "files://home/?pick=folder&ticket=0123",
            "files://home/?pick=drive&ticket=0123456789abcdef",
            "trash:///?pick=folder&ticket=0123456789abcdef",
            "files://home/?pick=folder&ticket=0123456789abcdef&more=1",
        ] {
            assert_eq!(split_request(uri), (uri, None), "{uri}");
        }
        assert!(!is_ticket(&"a".repeat(MAX_TICKET + 1)));
    }
}
