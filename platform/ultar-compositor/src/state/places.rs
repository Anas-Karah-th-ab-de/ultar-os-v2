//! The places of the windows (`proto::places`, OFFEN-PLAN 5.3b): the shell learns where each
//! window stands, and puts the windows of apps where the person kept them. A place whose app
//! has no window yet waits for its next one – for a minute; the window then opens there, not
//! first in the middle. While the session is locked nothing is told and nothing moves, a system
//! dialog or a choice of a file has no place, and on the phone every window fills the screen
//! anyway.

use super::{ClientId, State, SurfaceKey, Window};
use crate::decor::TITLEBAR;
use crate::geom::Rect;
use crate::wm::{self, Snap};
use ultar_surface::proto::{
    Dock, ErrorCode, Event, OutputId, PlacesRequest, Rights, Spot, WindowPlace, WindowState,
    ALL_WORKSPACES, MAX_PLACES, MAX_PLACE_DISPLAYS, MAX_WORKSPACES, WHOLE,
};

/// How long a place waits for a window of its app (milliseconds).
const WAIT_MS: u64 = 60_000;

/// A place that waits for a window of its app.
#[derive(Debug)]
pub(super) struct Expected {
    /// Who asked for it: it goes with them (each person has a shell of their own).
    pub(super) by: ClientId,
    place: WindowPlace,
    until: u64,
}

/// Each docked place under both of its names (physical sides).
const DOCKS: [(Dock, Snap); 6] = [
    (Dock::Left, Snap::Left),               // physical
    (Dock::Right, Snap::Right),             // physical
    (Dock::TopLeft, Snap::TopLeft),         // physical
    (Dock::TopRight, Snap::TopRight),       // physical
    (Dock::BottomLeft, Snap::BottomLeft),   // physical
    (Dock::BottomRight, Snap::BottomRight), // physical
];

/// `length` as a part of `whole` ([`WHOLE`]), rounded.
fn part(length: i32, whole: i32) -> i16 {
    let (length, whole) = (i64::from(length), i64::from(whole.max(1)));
    let scaled = (length * i64::from(WHOLE) * 2 + whole).div_euclid(whole * 2);
    scaled.clamp(-3 * i64::from(WHOLE), 3 * i64::from(WHOLE)) as i16
}

/// The length that is `part` of `whole`, rounded.
fn length(part: i16, whole: i32) -> i32 {
    let unit = i64::from(WHOLE);
    let scaled = i64::from(part) * i64::from(whole) * 2 + unit;
    scaled.div_euclid(unit * 2) as i32
}

/// `frame` as a free place in `work`.
fn spot_in(frame: Rect, work: Rect) -> Spot {
    Spot::Free {
        x: part(frame.x - work.x, work.w),
        y: part(frame.y - work.y, work.h),
        w: part(frame.w, work.w).max(1),
        h: part(frame.h, work.h).max(1),
    }
}

impl State {
    /// What the shell asks or wants about places.
    pub(super) fn places_request(
        &mut self,
        client: ClientId,
        request: PlacesRequest,
    ) -> Result<(), ErrorCode> {
        self.require(client, Rights::SHELL)?;
        // (the lock may be newer than what the shell knows: it is not cut off for asking)
        let open = !self.locked();
        match request {
            PlacesRequest::Ask => {
                let places = if open { self.places() } else { Vec::new() };
                self.send(client, Event::Places(places));
            }
            PlacesRequest::Put(places) if open => {
                places.into_iter().for_each(|p| self.put(client, p));
            }
            PlacesRequest::Put(_) => {}
        }
        Ok(())
    }

    /// The displays as a place counts them: the main one, then the others in their order.
    fn displays(&self) -> Vec<OutputId> {
        let main = self.layout.primary().map(|o| o.id);
        let others = self.layout.enabled().map(|o| o.id);
        let others = others.filter(|id| Some(*id) != main);
        main.into_iter().chain(others).collect()
    }

    /// A window of an app that has a place of its own.
    fn has_place(w: &Window) -> bool {
        !w.secure && w.picker.is_none()
    }

    /// Where the windows stand, bottom to top; a minimised one where it comes back to.
    pub fn places(&self) -> Vec<WindowPlace> {
        let displays = self.displays();
        let place = |w: &Window| {
            let state = match w.state {
                WindowState::Minimized => w.back.state,
                state => state,
            };
            let frame = w.pending.map_or(w.frame, |(_, frame)| frame);
            let output = self.window_output(frame)?;
            let docked = w
                .snap
                .and_then(|s| DOCKS.iter().find(|(_, snap)| *snap == s));
            let spot = match (state, docked) {
                (WindowState::Normal, Some((dock, _))) => Spot::Docked(*dock),
                (WindowState::Normal, None) => spot_in(frame, self.work_area(output)),
                _ => Spot::Full,
            };
            let named = (0..MAX_PLACE_DISPLAYS).zip(&displays);
            let (display, _) = named.into_iter().find(|(_, id)| **id == output)?;
            Some(WindowPlace {
                app_id: self.clients.get(&w.key.client)?.app_id.clone(),
                spot,
                display,
                workspace: w.place.workspace,
            })
        };
        let shown = self
            .windows
            .iter()
            .filter(|w| w.mapped && Self::has_place(w));
        shown.filter_map(place).take(MAX_PLACES).collect()
    }

    /// Puts the window of an app that is in front there, or remembers the place for its next.
    fn put(&mut self, by: ClientId, place: WindowPlace) {
        let of_app = |w: &Window| {
            let client = self.clients.get(&w.key.client);
            w.mapped && Self::has_place(w) && client.is_some_and(|c| c.app_id == place.app_id)
        };
        if let Some(i) = self.windows.iter().rposition(of_app) {
            self.put_window(i, &place);
            return;
        }
        let until = self.now + WAIT_MS;
        let expected = &mut self.session.shell.expected;
        expected.retain(|e| e.place.app_id != place.app_id);
        if expected.len() < MAX_PLACES {
            expected.push(Expected { by, place, until });
        }
    }

    /// A new window: it opens at the place that waits for its app, if there is one – there at
    /// once, its app hears of no other size.
    pub(super) fn put_expected(&mut self, key: SurfaceKey) -> bool {
        let now = self.now;
        self.session.shell.expected.retain(|e| e.until > now);
        if self.session.shell.phone.on {
            return false;
        }
        let Some((i, usual)) = self.first_frame(key) else {
            return false;
        };
        let app = self.clients.get(&key.client).map(|c| c.app_id.clone());
        let expected = &mut self.session.shell.expected;
        let waits = |e: &Expected| Some(&e.place.app_id) == app.as_ref();
        let at = expected.iter().position(waits);
        let Some(at) = at.filter(|_| Self::has_place(&self.windows[i])) else {
            return false;
        };
        let place = expected.remove(at).place;
        // (where it goes when the person takes it out of a docked place)
        self.windows[i].frame = usual;
        self.windows[i].back.frame = usual;
        self.put_window(i, &place);
        true
    }

    /// Moves window `i` to `place`; a display that is gone is the main one.
    fn put_window(&mut self, i: usize, place: &WindowPlace) {
        let displays = self.displays();
        let wanted = displays.get(usize::from(place.display));
        let wanted = wanted.or(displays.first()).copied();
        let Some(output) = wanted.filter(|_| !self.session.shell.phone.on) else {
            return;
        };
        let work = self.work_area(output);
        self.put_on_workspace(i, place.workspace);
        self.unminimize(i);
        let (state, snap) = match place.spot {
            Spot::Free { x, y, w, h } => {
                let (x, y) = (work.x + length(x, work.w), work.y + length(y, work.h));
                let wish = Rect::new(x, y, length(w, work.w), length(h, work.h));
                self.put_free(i, wish);
                return;
            }
            Spot::Docked(dock) => {
                let snap = DOCKS
                    .iter()
                    .find(|(d, _)| *d == dock)
                    .map(|(_, snap)| *snap);
                (WindowState::Normal, snap)
            }
            Spot::Full => (WindowState::Maximized, None),
        };
        // a window fills the display its frame is on: over there first
        let frame = self.windows[i].frame;
        if self.window_output(frame) != Some(output) {
            let there = wm::place_new(work, frame.w, frame.h - TITLEBAR, TITLEBAR, 0);
            self.move_frame(i, there.x, there.y);
        }
        self.set_window_state(i, state, snap);
    }

    /// Workspace `index` for window `i`, with the workspaces it needs before it.
    fn put_on_workspace(&mut self, i: usize, index: u8) {
        let known = usize::from(index) < MAX_WORKSPACES || index == ALL_WORKSPACES;
        if !known || self.windows[i].place.workspace == index {
            return;
        }
        if index != ALL_WORKSPACES {
            let ws = &mut self.session.shell.workspaces;
            ws.count = ws.count.max(index.saturating_add(1));
        }
        self.windows[i].place.workspace = index;
        self.apply_workspaces();
    }

    /// A free window: at once where it goes, as large as its app draws it.
    fn put_free(&mut self, i: usize, wish: Rect) {
        let key = self.windows[i].key;
        if !self.windows[i].mapped {
            self.windows[i].place.wish = Some(wish);
            self.place_unmapped(key);
            return;
        }
        let frame = self.kept_frame(key, wish);
        if self.windows[i].floating() {
            self.move_frame(i, frame.x, frame.y);
            self.windows[i].back.frame = frame;
            self.configure_window(i, frame);
        } else {
            self.windows[i].back.frame = frame;
            self.set_window_state(i, WindowState::Normal, None);
        }
    }

    /// The frame a window gets for the kept one `wish`: not smaller or larger than its app
    /// allows, and with its title bar in reach on the screens there are now.
    pub(super) fn kept_frame(&self, key: SurfaceKey, wish: Rect) -> Rect {
        let limits = self.surface(key).map(|s| s.limits).unwrap_or_default();
        let window = self.window_index(key).map(|i| &self.windows[i]);
        let title = if window.is_some_and(Window::decorated) {
            TITLEBAR
        } else {
            0
        };
        let work = self.window_output(wish).map_or(wish, |o| self.work_area(o));
        let (w, h) = wm::clamp_size(wish.w, wish.h - title, limits.min, limits.max, work);
        let frame = Rect::new(wish.x, wish.y, w, h + title);
        wm::constrain(frame, self.layout.bounds(), TITLEBAR)
    }

    /// The window stands at (`x`, `y`) from now on, in the size it has.
    pub(super) fn move_frame(&mut self, i: usize, x: i32, y: i32) {
        let before = self.windows[i].painted_area();
        let w = &mut self.windows[i];
        (w.frame.x, w.frame.y) = (x, y);
        if let Some((serial, target)) = w.pending {
            w.pending = Some((serial, Rect::new(x, y, target.w, target.h)));
        }
        let after = w.painted_area();
        if self.windows[i].mapped {
            self.damage_logical(before);
            self.damage_logical(after);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_place_is_the_same_point_for_point_on_the_same_screen() {
        for whole in [360, 799, 1280, 1921, 3840, 7680] {
            for at in [-whole / 3, 0, 1, 37, whole / 2, whole - 1, whole] {
                assert_eq!(length(part(at, whole), whole), at, "{at} of {whole}");
            }
        }
        assert_eq!((part(0, 0), part(5, 0)), (0, 3 * WHOLE));
    }
}
