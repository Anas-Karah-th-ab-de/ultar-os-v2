//! The bus calls about people, and which other calls touch what lies in place.
//!
//! `person_front`, `person_end` and `person_remove` wait for apps to end and for the disk: each
//! runs on a thread of its own, the launcher keeps answering.

use crate::launcher::{lock, Launcher};
use std::sync::Arc;
use ultar_bus::messages::launcher::{
    PersonEnd, PersonFront, PersonNone, PersonRemove, PersonReply, PersonWanted, ERROR_NOBODY,
};
use ultar_bus::{Client, ErrorCode, IncomingRequest};

/// Whether `method` opens, lists or names what lies in place: never answered while nobody is in
/// front, and never while it changes hands. (`peer_gone` ends shares of everybody, whoever is in
/// front, and keeps out of an exchange itself.)
pub(crate) fn personal(method: &str) -> bool {
    let parts = ["file_", "save_", "place_", "share_", "peer_", "cache_"];
    let part_of = parts.iter().any(|part| method.starts_with(part));
    (part_of && method != "peer_gone")
        || matches!(
            method,
            "pick" | "pick_place" | "pick_ticket" | "take_opening"
        )
}

impl Launcher {
    /// Whether files in place may be opened now; the error for a caller when not.
    pub(crate) fn files_open(&self) -> Result<(), ErrorCode> {
        if lock(&self.core).people.files_open() {
            Ok(())
        } else {
            Err(ErrorCode::Service(ERROR_NOBODY))
        }
    }
}

/// Asks the session service who is in front (the launcher is on the bus again; where people
/// are told apart).
pub(crate) fn ask_who(bus: &Client, launcher: &Launcher) {
    if lock(&launcher.core).people.told_apart() {
        let _ = bus.publish_unconfirmed(&PersonWanted {});
    }
}

/// Answers the calls about people (the caller's right was checked).
pub(crate) fn answer(request: IncomingRequest, launcher: &Arc<Launcher>) {
    let launcher = Arc::clone(launcher);
    let work = move || {
        let reply = |outcome| Ok(PersonReply { outcome });
        let _ = match request.method() {
            "person_front" => {
                request.respond::<PersonFront>(|call| reply(launcher.person_front(&call)))
            }
            "person_end" => request.respond::<PersonEnd>(|_| Ok(launcher.person_end())),
            "person_none" => request.respond::<PersonNone>(|_| reply(launcher.person_none())),
            "person_remove" => {
                request.respond::<PersonRemove>(|call| reply(launcher.person_remove(&call)))
            }
            _ => request.fail(ErrorCode::UnknownMethod),
        };
    };
    // no thread: the request is dropped with the work (answer: no reply), nobody comes in
    let _ = std::thread::Builder::new()
        .name("ultar-launcher-people".into())
        .spawn(work);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whatever_reaches_a_file_in_place_is_personal() {
        for method in [
            "file_send",
            "file_receive",
            "file_offer_arm",
            "save_begin",
            "place_open",
            "share_list",
            "peer_ticket",
            "cache_free",
            "pick",
            "pick_ticket",
        ] {
            assert!(personal(method), "{method}");
        }
        for method in [
            "list",
            "start",
            "stop",
            "install",
            "job_run",
            "person_front",
            "peer_gone",
        ] {
            assert!(!personal(method), "{method}");
        }
    }
}
