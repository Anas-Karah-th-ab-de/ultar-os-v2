//! Windows and displays that come and go (`display.remember_window_positions`,
//! `WindowRules::remember_displays`). A window goes along with the display it stands on. One
//! that is gone – unplugged, switched off, a mirror of the main one – leaves its windows to the
//! main display; when it comes again, they go back to where they stood on it, docked or over
//! the whole screen as before. A window the person moved meanwhile stays.

use super::{State, Window};
use crate::decor::TITLEBAR;
use crate::geom::Rect;
use crate::output::DisplayMode;
use crate::wm::{self, Snap};
use ultar_surface::proto::{OutputId, OutputIdentity, WindowState};

/// A display that comes again gets its mode, its scale and its place in the moments after: so
/// long its windows are put back anew with each of them (milliseconds).
const SETTLES_MS: u64 = 10_000;

/// What a display says about itself, and its connector.
type Name = (OutputIdentity, String);

/// The displays there were, and the windows of those that are gone.
#[derive(Debug, Default)]
pub struct Homes {
    stood: Vec<Stood>,
    away: Vec<Away>,
}

/// A display after the last change.
#[derive(Clone, Debug)]
pub(super) struct Stood {
    id: OutputId,
    name: Name,
    area: Rect,
}

/// A window whose display is gone, or came back a moment ago.
#[derive(Debug)]
struct Away {
    window: u32,
    from: Name,
    /// Where it stood, from the corner of that display, and how.
    frame: Rect,
    how: (WindowState, Option<Snap>),
    /// How it stands since: otherwise, the person moved it.
    since: Standing,
    /// The display it is back on, and until when that one may still change.
    back: Option<(OutputId, u64)>,
}

/// The corner of a free window, the display, and how the window stands there.
type Standing = (
    Option<(i32, i32)>,
    Option<OutputId>,
    WindowState,
    Option<Snap>,
);

/// The display most of `frame` is on.
fn display_of<'a>(displays: &'a [Stood], frame: &Rect) -> Option<&'a Stood> {
    let on = |d: &&Stood| d.area.intersect(frame).map_or(0, |r| r.area());
    displays.iter().max_by_key(on).filter(|d| on(d) > 0)
}

fn standing(w: &Window, displays: &[Stood]) -> Standing {
    let (frame, state) = w.stands();
    let free = state == WindowState::Normal && w.snap.is_none();
    let display = display_of(displays, &frame).map(|d| d.id);
    (free.then_some((frame.x, frame.y)), display, state, w.snap)
}

fn moved(r: Rect, by: (i32, i32)) -> Rect {
    Rect::new(r.x + by.0, r.y + by.1, r.w, r.h)
}

impl State {
    /// The displays windows stand on. Mirrors show the main one.
    fn standing_displays(&self) -> Vec<Stood> {
        let main = self.layout.primary().map(|o| o.id);
        let mirrors = self.layout.mode() == DisplayMode::Mirror;
        let own = self.layout.enabled();
        let own = own.filter(|o| !mirrors || Some(o.id) == main);
        own.map(|o| {
            let says = self.layout.details.get(&o.id).map(|d| d.identity.clone());
            Stood {
                id: o.id,
                name: (says.unwrap_or_default(), o.name.clone()),
                area: o.logical_rect(),
            }
        })
        .collect()
    }

    /// Notes the displays there are, before the first change.
    pub(crate) fn note_displays(&mut self) {
        self.session.manage.homes.stood = self.standing_displays();
    }

    /// The displays changed: every window goes along with the one it stands on, and where the
    /// windows of a gone one stood is kept. Returns the displays that came.
    pub(super) fn follow_displays(&mut self) -> Vec<Stood> {
        let now = self.standing_displays();
        let homes = &mut self.session.manage.homes;
        let before = std::mem::replace(&mut homes.stood, now.clone());
        let (windows, time) = (&self.windows, self.now);
        homes.away.retain_mut(|a| {
            let settled = a.back.is_some_and(|(_, until)| until <= time);
            let there = a.back.filter(|(id, _)| now.iter().any(|d| d.id == *id));
            a.back = there;
            let window = windows.iter().find(|w| w.id == a.window);
            !settled && window.is_some_and(|w| standing(w, &before) == a.since)
        });
        for i in 0..self.windows.len() {
            let (frame, _) = self.windows[i].stands();
            let Some(d) = display_of(&before, &frame) else {
                continue;
            };
            match now.iter().find(|n| n.id == d.id).map(|n| n.area) {
                Some(area) => self.go_along(i, (area.x - d.area.x, area.y - d.area.y)),
                None => self.goes_away(i, d, &before),
            }
        }
        let came = |n: &Stood| before.iter().all(|d| d.id != n.id);
        now.into_iter().filter(came).collect()
    }

    fn go_along(&mut self, i: usize, by: (i32, i32)) {
        let w = &mut self.windows[i];
        w.frame = moved(w.frame, by);
        w.back.frame = moved(w.back.frame, by);
        w.pending = w.pending.map(|(serial, r)| (serial, moved(r, by)));
    }

    /// The display `d` of window `i` is gone. (Of two in a row, the first stays its home.)
    fn goes_away(&mut self, i: usize, d: &Stood, before: &[Stood]) {
        let w = &self.windows[i];
        let away = &mut self.session.manage.homes.away;
        let known = away.iter().any(|a| a.window == w.id);
        if !w.mapped || !State::has_place(w) || known {
            return;
        }
        let since = standing(w, before);
        let (frame, state) = w.stands();
        let frame = since.0.map_or(w.back.frame, |_| frame);
        away.push(Away {
            window: w.id,
            from: d.name.clone(),
            frame: moved(frame, (-d.area.x, -d.area.y)),
            how: (state, w.snap),
            since,
            back: None,
        });
    }

    /// Every window has its place among the displays there are now: those whose display `came`
    /// – or came a moment ago and changed since – go back to it.
    pub(super) fn go_home(&mut self, came: &[Stood]) {
        let mut away = std::mem::take(&mut self.session.manage.homes.away);
        if !self.config.rules.remember_displays || self.session.shell.phone.on {
            return;
        }
        for a in &mut away {
            // (a display with a serial number is the same one on another connector)
            let known = |d: &&Stood| d.name.0 == a.from.0 && d.name.0.serial != 0;
            let same = came.iter().find(|d| d.name == a.from);
            let same = same.or_else(|| came.iter().find(known)).map(|d| d.id);
            a.back = same.map(|id| (id, self.now + SETTLES_MS)).or(a.back);
            let Some(i) = self.windows.iter().position(|w| w.id == a.window) else {
                continue;
            };
            let on = a.back.and_then(|(id, _)| self.layout.get(id));
            if let Some(area) = on.map(|o| o.logical_rect()) {
                self.put_home(i, a, area);
            }
            a.since = standing(&self.windows[i], &self.session.manage.homes.stood);
        }
        if away.iter().any(|a| a.back.is_some()) {
            self.apply_workspaces();
        }
        self.session.manage.homes.away = away;
    }

    fn put_home(&mut self, i: usize, a: &Away, area: Rect) {
        let there = self.kept_frame(self.windows[i].key, moved(a.frame, (area.x, area.y)));
        let (state, snap) = a.how;
        if self.windows[i].state == WindowState::Minimized {
            // it is there when the person calls it
            self.move_frame(i, there.x, there.y);
            self.windows[i].back.frame = there;
        } else if state == WindowState::Normal && snap.is_none() {
            self.put_free(i, there);
        } else {
            // a window fills the display its frame is on
            let now = self.windows[i].frame;
            let over = wm::place_new(area, now.w, now.h - TITLEBAR, TITLEBAR, 0);
            self.move_frame(i, over.x, over.y);
            self.windows[i].back.frame = there;
            self.set_window_state(i, state, snap);
        }
    }
}
