//! Where the windows of the open apps stand (`shell.places`) and putting them there again
//! (`shell.arrange`): what the helper keeps beside the apps of "your usual" (OFFEN-PLAN 5.3b).
//! The desktop shell answers; the phone has no such service (every window fills its screen).
//! Told is the app, the part of the screen and the workspace – no title, no document – and only
//! the helper may ask (bus policy). A place is a part of the work area, so it fits another
//! screen as well.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Service name of the shell.
pub const SERVICE: &str = "shell";
/// Most places in one message.
pub const MAX_PLACES: usize = 64;
/// The whole width or height of the work area in [`Spot::Free`].
pub const WHOLE: i16 = 10_000;
/// Farthest a free window reaches out of the work area.
const FAR: i16 = 3 * WHOLE;
/// Displays and workspaces a place can name.
const MAX_DISPLAYS: u8 = 16;
const MAX_WORKSPACES: u8 = 8;
/// The workspace of a window that is shown on every one.
pub const EVERY_WORKSPACE: u8 = u8::MAX;

/// Which part of the work area a window has (left and right are the sides of the screen, in
/// every language).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    /// All of it.
    Full,
    /// Its left half.
    Left, // physical
    /// Its right half.
    Right, // physical
    /// Its top left quarter.
    TopLeft, // physical
    /// Its top right quarter.
    TopRight, // physical
    /// Its bottom left quarter.
    BottomLeft, // physical
    /// Its bottom right quarter.
    BottomRight, // physical
    /// Free: the frame in parts of the work area ([`WHOLE`]).
    Free {
        /// From the left edge (negative: it hangs out).
        x: i16, // physical
        /// From the top.
        y: i16,
        /// Width.
        w: i16,
        /// Height.
        h: i16,
    },
}

/// Where a window of an app stands.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AppPlace {
    /// The launcher's id of the app.
    pub app: String,
    /// The part of the work area.
    pub spot: Spot,
    /// The display: 0 is the main one, then the others in their order.
    pub display: u8,
    /// Its workspace from 0, or [`EVERY_WORKSPACE`].
    pub workspace: u8,
}

impl AppPlace {
    /// Whether this can be a place at all (the app's id is the caller's to check).
    pub fn is_valid(&self) -> bool {
        let free = match self.spot {
            Spot::Free { x, y, w, h } => {
                let at = -FAR..=FAR;
                at.contains(&x)
                    && at.contains(&y)
                    && (1..=FAR).contains(&w)
                    && (1..=FAR).contains(&h)
            }
            _ => true,
        };
        let workspace = self.workspace < MAX_WORKSPACES || self.workspace == EVERY_WORKSPACE;
        free && workspace && self.display < MAX_DISPLAYS
    }
}

/// `shell.places` – where the windows stand now.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Places {}

/// Answer to [`Places`]: one place per window, bottom to top.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PlacesReply {
    /// The places, at most [`MAX_PLACES`].
    pub windows: Vec<AppPlace>,
}

/// `shell.arrange` – the window of each of these apps goes there: the one in front now, or the
/// next one the app opens (for a minute). It starts and closes nothing.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Arrange {
    /// One place per app, at most [`MAX_PLACES`].
    pub windows: Vec<AppPlace>,
}

/// Answer to [`Arrange`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ArrangeReply {
    /// The compositor was told (`false`: a place is none, nothing was done).
    pub ok: bool,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(Places, PlacesReply, Arrange, ArrangeReply);

impl Call for Places {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "places";
    type Reply = PlacesReply;
}

impl Call for Arrange {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "arrange";
    type Reply = ArrangeReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    fn free(x: i16, w: i16) -> AppPlace {
        AppPlace {
            app: "files".into(),
            spot: Spot::Free {
                x,
                y: 0,
                w,
                h: WHOLE,
            },
            display: 1,
            workspace: EVERY_WORKSPACE,
        }
    }

    #[test]
    fn places_round_trip() {
        let mut windows = vec![free(-300, 5_000)];
        let mut docked = free(0, 1);
        docked.spot = Spot::TopRight; // physical
        windows.push(docked);
        assert!(windows.iter().all(AppPlace::is_valid));
        let reply = PlacesReply {
            windows: windows.clone(),
        };
        assert_eq!(
            decode::<PlacesReply>(&encode(&reply).unwrap()).unwrap(),
            reply
        );
        let ask = Arrange { windows };
        assert_eq!(decode::<Arrange>(&encode(&ask).unwrap()).unwrap(), ask);
        assert_eq!((Places::SERVICE, Places::METHOD), ("shell", "places"));
        assert_eq!((Arrange::SERVICE, Arrange::METHOD), ("shell", "arrange"));
    }

    #[test]
    fn what_is_no_place_is_refused() {
        assert!(!free(FAR + 1, 1).is_valid());
        assert!(!free(0, 0).is_valid());
        let mut place = free(0, 1);
        place.display = MAX_DISPLAYS;
        assert!(!place.is_valid());
        let mut place = free(0, 1);
        place.workspace = MAX_WORKSPACES;
        assert!(!place.is_valid());
    }
}
