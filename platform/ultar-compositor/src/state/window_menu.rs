//! The compositor's part of the window menu (board *WindowMenu*, DESKTOP-SPEC §5.2, OFFEN-PLAN
//! 11.14). Alt+Space and the secondary button on a title bar ask the shell for it; the menu itself
//! and most of what it does are the shell's. Here: a window that stays above the others, and one
//! that is moved or resized without a held button – by the arrow keys and the pointer, until
//! Enter or a click; Escape puts it back.

use super::input::PointerGrab;
use super::{State, SurfaceKey};
use crate::decor::TITLEBAR;
use crate::geom::Rect;
use crate::wm::Snap;
use ultar_hal::KeyState;
use ultar_surface::proto::{Event, OutputId, WindowState};

/// Linux key codes while a window is held.
mod code {
    pub const ESC: u16 = 1;
    pub const ENTER: u16 = 28;
    pub const SPACE: u16 = 57;
    pub const KP_ENTER: u16 = 96;
    pub const UP: u16 = 103;
    pub const LEFT: u16 = 105; // physical: key code
    pub const RIGHT: u16 = 106; // physical: key code
    pub const DOWN: u16 = 108;
}

/// Points an arrow key moves a window or its edges.
const STEP: i32 = ultar_ui::tokens::size::SCROLL_LINE as i32;

/// A window that is moved or resized without a held button.
#[derive(Debug, Clone, Copy)]
pub struct Hold {
    key: SurfaceKey,
    /// Where it was, and how it was docked.
    before: (Rect, Option<Snap>),
}

impl State {
    /// Asks the shell for the menu of a window; `at`: where, else at the start of its title
    /// bar. `false`: there is none (no such window, the phone, no shell).
    pub(super) fn ask_window_menu(&mut self, key: SurfaceKey, at: Option<(f64, f64)>) -> bool {
        let shells = self.clients_with_shell();
        let window = self.window_index(key).map(|i| &self.windows[i]);
        let phone = self.session.shell.phone.on;
        let Some(w) = window.filter(|w| !w.secure && !phone && !shells.is_empty()) else {
            return false;
        };
        let start = if self.rtl() {
            w.frame.max_x()
        } else {
            w.frame.x
        };
        let (x, y) = match at {
            Some((x, y)) => (x as i32, y as i32),
            None => (start, w.frame.y + TITLEBAR),
        };
        let event = Event::WindowMenu { window: w.id, x, y };
        for shell in shells {
            self.send(shell, event.clone());
        }
        true
    }

    /// Where a window that is raised goes: below those that stay on top.
    pub(super) fn stack_end(&self, on_top: bool) -> usize {
        let first = self.windows.iter().position(|w| w.place.on_top);
        first.filter(|_| !on_top).unwrap_or(self.windows.len())
    }

    /// The window is the uppermost of its kind.
    pub(super) fn is_raised(&self, key: SurfaceKey) -> bool {
        self.window_index(key).is_some_and(|i| {
            let end = self.stack_end(self.windows[i].place.on_top);
            i + 1 == end
        })
    }

    /// Keeps a window above the others, or no longer.
    pub(super) fn toggle_on_top(&mut self, i: usize) {
        let key = self.windows[i].key;
        self.windows[i].place.on_top = !self.windows[i].place.on_top;
        self.raise_window(key);
    }

    /// `Move` and `Resize` of the window menu. A maximised window fills its screen: nothing.
    pub(super) fn hold_window(&mut self, i: usize, resize: bool) {
        let w = &self.windows[i];
        if w.state != WindowState::Normal || self.session.shell.phone.on {
            return;
        }
        let (key, id) = (w.key, w.id);
        let before = (w.frame, w.snap);
        self.bring_forward(id);
        if resize {
            // the end and the bottom edge
            let end = if self.rtl() { 4 } else { 8 }; // physical: edge bits
            self.pointer.grab = Some(self.resize_grab(key, end | 2));
        } else {
            self.begin_move(key);
        }
        self.session.hold = Some(Hold { key, before });
    }

    /// A key while a window is held; `true`: it is used.
    pub(super) fn hold_key(&mut self, key: u16, state: KeyState) -> bool {
        let Some(hold) = self.session.hold else {
            return false;
        };
        if self.window_index(hold.key).is_none() || self.pointer.grab.is_none() {
            self.session.hold = None; // it went meanwhile
            return false;
        }
        if state == KeyState::Released {
            return true;
        }
        match key {
            code::ENTER | code::KP_ENTER | code::SPACE => self.end_hold(true),
            code::ESC => self.end_hold(false),
            code::LEFT => self.step_hold(-1, 0), // physical
            code::RIGHT => self.step_hold(1, 0), // physical
            code::UP => self.step_hold(0, -1),
            code::DOWN => self.step_hold(0, 1),
            _ => {}
        }
        true
    }

    /// One step of an arrow key: as if the pointer had gone that way.
    fn step_hold(&mut self, dx: i32, dy: i32) {
        let (dx, dy) = (f64::from(dx * STEP), f64::from(dy * STEP));
        match self.pointer.grab {
            Some(PointerGrab::Move { key, offset }) => {
                let offset = (offset.0 - dx, offset.1 - dy);
                self.pointer.grab = Some(PointerGrab::Move { key, offset });
                self.drag_window(key, offset);
                // (the keys never dock it where the pointer happens to be)
                if let Some(r) = self.pointer.snap_preview.take() {
                    self.damage_logical(r);
                }
            }
            Some(PointerGrab::Resize {
                key,
                edges,
                start,
                frame,
            }) => {
                let start = (start.0 - dx, start.1 - dy);
                self.pointer.grab = Some(PointerGrab::Resize {
                    key,
                    edges,
                    start,
                    frame,
                });
                self.drag_resize(key, edges, start, frame);
            }
            _ => {}
        }
    }

    /// Lets go of the held window: where it is now, or (`keep` false) as it was.
    pub(super) fn end_hold(&mut self, keep: bool) {
        let Some(hold) = self.session.hold.take() else {
            return;
        };
        let grab = self.pointer.grab.take();
        if keep {
            if matches!(grab, Some(PointerGrab::Move { .. })) {
                self.finish_move(hold.key);
            }
        } else {
            if let Some(r) = self.pointer.snap_preview.take() {
                self.damage_logical(r);
            }
            let (frame, snap) = hold.before;
            match self.window_index(hold.key) {
                Some(i) if snap.is_some() => self.set_window_state(i, WindowState::Normal, snap),
                Some(i) => self.put_frame(i, frame),
                None => {}
            }
        }
        self.update_hover();
    }

    /// Puts a window at `frame`; its app draws a new size when it differs.
    fn put_frame(&mut self, i: usize, frame: Rect) {
        let area = self.windows[i].painted_area();
        self.damage_logical(area);
        let w = &mut self.windows[i];
        let resized = w.pending.is_some() || (w.frame.w, w.frame.h) != (frame.w, frame.h);
        (w.frame.x, w.frame.y) = (frame.x, frame.y);
        w.back.frame = frame;
        if resized {
            self.configure_window(i, frame);
        }
        let area = self.windows[i].painted_area();
        self.damage_logical(area);
    }

    /// `WindowToOutput`: another display, the same place and state there.
    pub(super) fn window_to_output(&mut self, id: u32, output: OutputId) {
        let Some(i) = (self.windows.iter()).position(|w| w.id == id && !w.secure) else {
            return;
        };
        self.move_window_to(i, output);
    }
}
