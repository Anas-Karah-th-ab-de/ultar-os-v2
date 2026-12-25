//! Where the windows stand, for the shell alone (right [`Rights::SHELL`](super::Rights::SHELL)):
//! which place each window has ([`PlacesRequest::Ask`], answered by [`Event::Places`]), and where
//! the window of an app goes ([`PlacesRequest::Put`]) – so that what a person keeps as "your
//! usual" opens as they left it (OFFEN-PLAN 5.3b). A place is told as a part of the work area
//! (in ten-thousandths): on another screen or at another scale it is the same part of it.

use super::shell::{ALL_WORKSPACES, MAX_WORKSPACES};
use super::types::MAX_APP_ID;
use super::Event;
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`PlacesRequest::Ask`].
pub const ASK_OPCODE: u16 = 84;
/// Opcode of [`PlacesRequest::Put`].
pub const PUT_OPCODE: u16 = 85;
/// Opcode of [`Event::Places`].
pub const EVENT_OPCODE: u16 = 58;
/// Most places in one message (the rest is left out).
pub const MAX_PLACES: usize = 64;
/// Most displays a place can name.
pub const MAX_PLACE_DISPLAYS: u8 = 16;
/// The whole width or height of the work area, in the unit of [`Spot::Free`].
pub const WHOLE: i16 = 10_000;
/// Farthest a free window may reach out of the work area, in the unit of [`Spot::Free`].
const FAR: i16 = 3 * WHOLE;

/// A half or a quarter of the work area (physical sides: left is left in every language).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dock {
    /// Left half.
    Left, // physical
    /// Right half.
    Right, // physical
    /// Top left quarter.
    TopLeft, // physical
    /// Top right quarter.
    TopRight, // physical
    /// Bottom left quarter.
    BottomLeft, // physical
    /// Bottom right quarter.
    BottomRight, // physical
}

impl Dock {
    /// Every one, by its number on the wire.
    pub const ALL: [Dock; 6] = [
        Dock::Left,        // physical
        Dock::Right,       // physical
        Dock::TopLeft,     // physical
        Dock::TopRight,    // physical
        Dock::BottomLeft,  // physical
        Dock::BottomRight, // physical
    ];
}

/// Which part of the work area a window has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spot {
    /// All of it (maximised, or over the whole screen).
    Full,
    /// Docked to a half or a quarter.
    Docked(Dock),
    /// Free: its frame in parts of the work area ([`WHOLE`]), from the top left corner.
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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WindowPlace {
    /// Application id of its client (as in [`ShellWindow`](super::ShellWindow)).
    pub app_id: String,
    /// The part of the work area.
    pub spot: Spot,
    /// The display: 0 is the main one, then the others in their order.
    pub display: u8,
    /// Its workspace, or [`ALL_WORKSPACES`].
    pub workspace: u8,
}

/// What the shell wants to know or do about places.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacesRequest {
    /// Tell where the windows stand; one place per window, bottom to top.
    Ask,
    /// The window of each of these apps goes there: the one in front now, or the next one the
    /// app opens (for a minute).
    Put(Vec<WindowPlace>),
}

impl PlacesRequest {
    /// Opcode on the wire.
    pub fn opcode(&self) -> u16 {
        match self {
            PlacesRequest::Ask => ASK_OPCODE,
            PlacesRequest::Put(_) => PUT_OPCODE,
        }
    }

    pub(super) fn encode(&self, w: &mut Writer) {
        if let PlacesRequest::Put(places) = self {
            encode_places(places, w);
        }
    }

    pub(super) fn decode(opcode: u16, r: &mut Reader<'_>) -> Result<PlacesRequest, WireError> {
        match opcode {
            ASK_OPCODE => Ok(PlacesRequest::Ask),
            PUT_OPCODE => Ok(PlacesRequest::Put(decode_places(r)?)),
            _ => Err(WireError::BadValue),
        }
    }
}

/// Encodes the body of [`Event::Places`] and of [`PlacesRequest::Put`].
pub(super) fn encode_places(places: &[WindowPlace], w: &mut Writer) {
    let n = places.len().min(MAX_PLACES);
    w.u8(n as u8);
    for place in &places[..n] {
        w.str(&place.app_id, MAX_APP_ID);
        w.u8(place.display).u8(place.workspace);
        match place.spot {
            Spot::Full => {
                w.u8(0);
            }
            Spot::Docked(dock) => {
                let number = Dock::ALL.iter().position(|d| *d == dock).unwrap_or(0);
                w.u8(1).u8(number as u8);
            }
            Spot::Free { x, y, w: width, h } => {
                w.u8(2);
                for part in [x, y, width, h] {
                    w.i32(part.into());
                }
            }
        }
    }
}

fn part(r: &mut Reader<'_>, least: i16) -> Result<i16, WireError> {
    let value = i16::try_from(r.i32()?).map_err(|_| WireError::BadValue)?;
    if (least..=FAR).contains(&value) {
        Ok(value)
    } else {
        Err(WireError::BadValue)
    }
}

fn decode_spot(r: &mut Reader<'_>) -> Result<Spot, WireError> {
    Ok(match r.u8()? {
        0 => Spot::Full,
        1 => {
            let dock = Dock::ALL.get(usize::from(r.u8()?));
            Spot::Docked(*dock.ok_or(WireError::BadValue)?)
        }
        2 => Spot::Free {
            x: part(r, -FAR)?,
            y: part(r, -FAR)?,
            w: part(r, 1)?,
            h: part(r, 1)?,
        },
        _ => return Err(WireError::BadValue),
    })
}

fn decode_places(r: &mut Reader<'_>) -> Result<Vec<WindowPlace>, WireError> {
    let n = usize::from(r.u8()?);
    if n > MAX_PLACES {
        return Err(WireError::TooLong);
    }
    (0..n)
        .map(|_| {
            let app_id = r.str(MAX_APP_ID)?;
            let (display, workspace) = (r.u8()?, r.u8()?);
            let known = usize::from(workspace) < MAX_WORKSPACES || workspace == ALL_WORKSPACES;
            if display >= MAX_PLACE_DISPLAYS || !known {
                return Err(WireError::BadValue);
            }
            Ok(WindowPlace {
                app_id,
                spot: decode_spot(r)?,
                display,
                workspace,
            })
        })
        .collect()
}

/// Decodes [`Event::Places`].
pub(super) fn decode_event(r: &mut Reader<'_>) -> Result<Event, WireError> {
    Ok(Event::Places(decode_places(r)?))
}

#[cfg(test)]
mod tests {
    use super::super::Request;
    use super::*;

    fn places() -> Vec<WindowPlace> {
        let free = Spot::Free {
            x: -1200,
            y: 0,
            w: 6000,
            h: WHOLE,
        };
        let spots = [Spot::Full, free].into_iter();
        let spots = spots.chain(Dock::ALL.map(Spot::Docked));
        let place = |(i, spot)| WindowPlace {
            app_id: format!("org.ultar.a{i}"),
            spot,
            display: i as u8,
            workspace: if i == 0 { ALL_WORKSPACES } else { i as u8 - 1 },
        };
        spots.enumerate().map(place).collect()
    }

    #[test]
    fn places_travel_both_ways() {
        for request in [PlacesRequest::Ask, PlacesRequest::Put(places())] {
            let request = Request::Places(request);
            let frame = request.encode().unwrap();
            let body = &frame[crate::wire::HEADER..];
            assert_eq!(Request::decode(request.opcode(), body).unwrap(), request);
        }
        let event = Event::Places(places());
        assert_eq!(event.opcode(), EVENT_OPCODE);
        let frame = event.encode().unwrap();
        let body = &frame[crate::wire::HEADER..];
        assert_eq!(Event::decode(EVENT_OPCODE, body).unwrap(), event);
        assert!(Event::decode(EVENT_OPCODE, &body[..body.len() - 1]).is_err());
    }

    #[test]
    fn a_place_outside_of_everything_is_refused() {
        let sent = |place: WindowPlace| {
            let request = Request::Places(PlacesRequest::Put(vec![place]));
            let frame = request.encode().unwrap();
            Request::decode(PUT_OPCODE, &frame[crate::wire::HEADER..])
        };
        let good = places().remove(1);
        assert!(sent(good.clone()).is_ok());
        let mut far = good.clone();
        far.display = MAX_PLACE_DISPLAYS;
        assert!(sent(far).is_err());
        let mut none = good.clone();
        none.workspace = MAX_WORKSPACES as u8;
        assert!(sent(none).is_err());
        for (x, w) in [(FAR + 1, 100), (0, 0), (0, FAR + 1)] {
            let mut odd = good.clone();
            odd.spot = Spot::Free { x, y: 0, w, h: 100 };
            assert!(sent(odd).is_err(), "{x} {w}");
        }
    }
}
