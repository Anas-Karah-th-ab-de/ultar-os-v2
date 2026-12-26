//! The shell's own service on the bus. `shell.wallpaper` (`wallpaper.rs`); `shell.places`,
//! `shell.arrange` (OFFEN-PLAN 5.3b): the helper keeps with "your usual" where the windows of
//! the apps stand, and has them put there again. The compositor knows and does it
//! (`proto::places`); this passes on, in the launcher's names of the apps, and tells no title
//! and no document. `shell.sign`: the sign for a window the person asked for
//! ([`ultar_shell_host::sign`]). Who may ask is the bus's rule.

use super::DesktopApp;
use crate::app::AppError;
use crate::ports::bus::{launcher_id, shell_id};
use std::time::Duration;
use ultar_bus::messages::shell_places::{
    AppPlace, Arrange, ArrangeReply, Places, PlacesReply, Spot, MAX_PLACES,
};
use ultar_bus::messages::shell_wallpaper::{Wallpaper, WallpaperRoom};
use ultar_bus::{Client, ErrorCode, IncomingRequest};
use ultar_shell_host::sign::Signs;
use ultar_surface::proto::{self, Dock, PlacesRequest, Request, WindowPlace};

/// Each docked place under both of its names (physical sides).
const DOCKS: [(Dock, Spot); 6] = [
    (Dock::Left, Spot::Left),               // physical
    (Dock::Right, Spot::Right),             // physical
    (Dock::TopLeft, Spot::TopLeft),         // physical
    (Dock::TopRight, Spot::TopRight),       // physical
    (Dock::BottomLeft, Spot::BottomLeft),   // physical
    (Dock::BottomRight, Spot::BottomRight), // physical
];

/// What somebody asked the shell for.
enum Asked {
    /// Where the windows stand.
    Places,
    /// Windows to put somewhere (`None`: a place that is none is among them).
    Put(IncomingRequest, Option<Vec<WindowPlace>>),
    /// How large a background may be.
    Room(IncomingRequest),
    /// A background for the person in front.
    Wallpaper(IncomingRequest, Wallpaper),
}

/// The service (with the sign of the person's own wish, `shell.sign`), and who waits for the
/// compositor's answer about the places.
#[derive(Default)]
pub struct Door {
    signs: Signs,
    waiting: Vec<IncomingRequest>,
}

fn told(place: WindowPlace) -> Option<AppPlace> {
    let spot = match place.spot {
        proto::Spot::Full => Spot::Full,
        proto::Spot::Docked(dock) => DOCKS.iter().find(|(d, _)| *d == dock)?.1,
        proto::Spot::Free { x, y, w, h } => Spot::Free { x, y, w, h },
    };
    Some(AppPlace {
        app: launcher_id(&place.app_id).to_owned(),
        spot,
        display: place.display,
        workspace: place.workspace,
    })
}

fn wanted(place: &AppPlace) -> Option<WindowPlace> {
    let spot = match place.spot {
        Spot::Full => proto::Spot::Full,
        Spot::Free { x, y, w, h } => proto::Spot::Free { x, y, w, h },
        docked => proto::Spot::Docked(DOCKS.iter().find(|(_, spot)| *spot == docked)?.0),
    };
    Some(WindowPlace {
        app_id: shell_id(&place.app),
        spot,
        display: place.display,
        workspace: place.workspace,
    })
}

impl Door {
    /// Offers the service.
    pub fn open(client: &Client) -> Door {
        Door {
            signs: Signs::offer(client),
            waiting: Vec::new(),
        }
    }

    /// How long the loop may rest before it looks at the bus, if it would rest `wait`.
    pub fn rest(&self, wait: Duration) -> Duration {
        self.signs.rest(wait)
    }

    /// Takes what was asked: what is to be done about it.
    fn take(&mut self, asked: Vec<IncomingRequest>) -> Vec<Asked> {
        let mut out = Vec::new();
        for request in asked {
            if request.decode::<Places>().is_ok() {
                if self.waiting.is_empty() {
                    out.push(Asked::Places);
                }
                self.waiting.push(request);
            } else if request.decode::<WallpaperRoom>().is_ok() {
                out.push(Asked::Room(request));
            } else if let Ok(size) = request.decode::<Wallpaper>() {
                out.push(Asked::Wallpaper(request, size));
            } else if let Ok(arrange) = request.decode::<Arrange>() {
                let fits = arrange.windows.len() <= MAX_PLACES;
                let ok = fits && arrange.windows.iter().all(AppPlace::is_valid);
                let places = arrange.windows.iter().filter_map(wanted).collect();
                out.push(Asked::Put(request, ok.then_some(places)));
            } else {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
        out
    }

    /// The compositor's answer, for everybody who waits.
    pub fn answer(&mut self, places: Vec<WindowPlace>) {
        let reply = PlacesReply {
            windows: places.into_iter().filter_map(told).collect(),
        };
        for request in self.waiting.drain(..) {
            let _ = request.reply(&reply);
        }
    }
}

impl DesktopApp {
    /// Does what the shell was asked for.
    pub(super) fn serve(&mut self) -> Result<(), AppError> {
        let Some(door) = self.link.as_mut().map(|link| &mut link.door) else {
            return self.finish_wallpaper();
        };
        if let Some(sender) = self.shell.d.notes.take_pressed() {
            door.signs.pressed(sender);
        }
        let asked = door.signs.serve(&mut self.host);
        for request in door.take(asked) {
            match request {
                // (not sent: the caller's own time runs out, as with a compositor that is gone)
                Asked::Places => {
                    let ask = Request::Places(PlacesRequest::Ask);
                    let _ = self.host.client.send(&ask);
                }
                // the compositor has them before the caller hears of it, who starts the apps next
                Asked::Put(request, places) => {
                    let put = places.map(|p| Request::Places(PlacesRequest::Put(p)));
                    let ok = put.is_some_and(|put| self.host.client.send(&put).is_ok());
                    let _ = request.reply(&ArrangeReply { ok });
                }
                Asked::Room(request) => self.say_wallpaper_room(request),
                Asked::Wallpaper(request, size) => self.take_wallpaper(request, size),
            }
        }
        self.finish_wallpaper()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_keeps_its_meaning_on_the_way_to_the_bus_and_back() {
        let free = proto::Spot::Free {
            x: -5,
            y: 10,
            w: 5_000,
            h: 9_999,
        };
        let docked = Dock::ALL.map(proto::Spot::Docked);
        for spot in docked.into_iter().chain([proto::Spot::Full, free]) {
            for app in ["org.ultar.files", "foreign.apk-chat"] {
                let place = WindowPlace {
                    app_id: app.to_owned(),
                    spot,
                    display: 1,
                    workspace: 2,
                };
                let on_the_bus = told(place.clone()).unwrap();
                assert!(on_the_bus.is_valid());
                assert_eq!(wanted(&on_the_bus), Some(place));
            }
        }
    }
}
