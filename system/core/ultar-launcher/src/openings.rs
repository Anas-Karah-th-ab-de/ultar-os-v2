//! An address for an app that runs already (OFFEN-PLAN 6.13 (b)).
//!
//! A fresh app gets the address it shall open as data when it starts (`ULTAR_OPEN_URI`). One that
//! runs had no way to hear of it: `launcher.start` answered "cannot open" and nothing happened –
//! "Wi-Fi settings" in the quick settings, or a pairing code the camera read, while Settings was
//! open. An app whose manifest says `[open] running = true` is told now: the launcher keeps the
//! address, says on `launcher.opening` only *which* app has one waiting, and hands it to that app
//! alone (`launcher.take_opening`, by the caller's identity). It waits [`LIFE`] and is given once; a
//! newer one takes the place of an older one.

use crate::appid::AppId;
use crate::launcher::{lock, Launcher};
use crate::open::Opening;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{FileUsed, OpeningWaits, TakeOpening, TakeOpeningReply};
use ultar_bus::{BusError, IncomingRequest};

/// How long an address waits for its app: a person who asked longer ago no longer expects it.
pub const LIFE: Duration = Duration::from_secs(30);

/// The addresses that wait, by app.
#[derive(Default)]
pub(crate) struct Waiting(Mutex<BTreeMap<AppId, (TakeOpeningReply, Instant)>>);

impl Waiting {
    /// Forgets every address: the person who asked for them left.
    pub(crate) fn clear(&self) {
        lock(&self.0).clear();
    }

    fn put(&self, id: AppId, opening: TakeOpeningReply, now: Instant) {
        lock(&self.0).insert(id, (opening, now));
    }

    /// The address for `id`, once and while it is not too old.
    fn take(&self, id: &AppId, now: Instant) -> Option<TakeOpeningReply> {
        let (opening, since) = lock(&self.0).remove(id)?;
        (now.saturating_duration_since(since) <= LIFE).then_some(opening)
    }
}

impl Launcher {
    /// Keeps `opening` for the running app `id` and tells it, when it takes addresses while it
    /// runs; `false`: it does not. One that is asked for another window but keeps to one process
    /// (the browser: its profile belongs to one) hears its first scheme with nothing behind it,
    /// `https:` – it opens a new place in the window it has.
    pub(crate) fn hand_to_running(&self, id: &AppId, opening: &Opening) -> bool {
        let open = lock(&self.core).manifest(id).map(|m| m.open);
        let Ok(open) = open else {
            return false;
        };
        let anew = open.schemes.first().filter(|_| opening.new_window);
        let anew = anew.map(|scheme| format!("{scheme}:"));
        let Some(uri) = opening.uri.clone().or(anew).filter(|_| open.running) else {
            return false;
        };
        let waiting = TakeOpeningReply {
            uri: Some(uri),
            activation_token: opening.token,
        };
        self.openings.put(id.clone(), waiting, Instant::now());
        if let Some(bus) = lock(&self.bus).clone() {
            let _ = bus.publish_unconfirmed(&OpeningWaits {
                app: id.to_string(),
            });
        }
        true
    }

    /// Says which files apps got (`launcher.file_used`, for the shell's "Recent"). Only for an
    /// app that opens files by its manifest; Files itself shows places, it opens nothing. A file
    /// the app shows out of an area of its own counts where it may write.
    pub(crate) fn say_used(&self) {
        for used in self.handover.take_used() {
            let app = used.caller.strip_prefix("app.").unwrap_or_default();
            if app == crate::service::PICKER_APP || !self.opens_files(app) {
                continue;
            }
            let looks = |area: &String| !self.writable_places(&used.caller).contains(area);
            if used.own.as_ref().is_some_and(looks) {
                continue;
            }
            if let Some(bus) = lock(&self.bus).clone() {
                let _ = bus.publish_unconfirmed(&FileUsed {
                    app: app.to_owned(),
                    uri: used.uri,
                    name: used.name,
                    gone: used.gone,
                });
            }
        }
    }

    /// `launcher.take_opening`: what waits for the app with the bus identity `caller`.
    pub fn take_opening(&self, caller: &str) -> TakeOpeningReply {
        let id = caller
            .strip_prefix("app.")
            .and_then(|id| AppId::new(id).ok());
        id.and_then(|id| self.openings.take(&id, Instant::now()))
            .unwrap_or_default()
    }
}

/// Answers `take_opening`.
pub(crate) fn answer(request: IncomingRequest, launcher: &Launcher) -> Result<(), BusError> {
    let caller = request.caller().to_owned();
    request.respond::<TakeOpening>(|_| Ok(launcher.take_opening(&caller)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_given_once_to_its_app_and_not_too_late() {
        let id = |text: &str| AppId::new(text).unwrap();
        let address = |uri: &str| TakeOpeningReply {
            uri: Some(uri.to_owned()),
            activation_token: Some(7),
        };
        let (waiting, now) = (Waiting::default(), Instant::now());
        waiting.put(id("settings"), address("settings://wifi"), now);
        waiting.put(id("settings"), address("settings://sound"), now);
        assert_eq!(waiting.take(&id("files"), now), None);
        let sound = Some(address("settings://sound"));
        assert_eq!(waiting.take(&id("settings"), now + LIFE), sound);
        assert_eq!(waiting.take(&id("settings"), now), None, "once");
        waiting.put(id("settings"), address("settings://wifi"), now);
        let late = now + LIFE + Duration::from_millis(1);
        assert_eq!(waiting.take(&id("settings"), late), None);
    }
}
