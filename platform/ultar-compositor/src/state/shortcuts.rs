//! The compositor's own shortcuts (DESKTOP-SPEC §5.4, as on Windows), none of them while the
//! session is locked: Super+arrows snap the focused window, Super+Shift+Left/Right move it
//! to the next display, Super+Ctrl+Left/Right (and Super+PageUp/PageDown) show the
//! neighbouring workspace, Super+Ctrl+D adds one, Super+Ctrl+F4 closes the shown one,
//! Alt+F4 closes the window, Alt+Space opens its menu, Alt+Tab and Alt+Shift+Tab walk the windows, Print asks the shell
//! for a screenshot. A key used here never reaches an app; every other Super+key is the
//! shell's (`shell.rs`).

use super::State;
use crate::decor::TITLEBAR;
use crate::geom::Rect;
use crate::wm::{self, Arrow};
use ultar_surface::proto::{Modifiers, OutputId, WindowState};

/// Linux key codes of the shortcuts. The arrow keys are physical keys: what they mean in a
/// right-to-left session is decided where they are used.
mod code {
    pub const TAB: u16 = 15;
    pub const D: u16 = 32;
    pub const SPACE: u16 = 57;
    pub const F4: u16 = 62;
    pub const PRINT: u16 = 99;
    pub const UP: u16 = 103;
    pub const PAGE_UP: u16 = 104;
    pub const LEFT: u16 = 105; // physical: key code
    pub const RIGHT: u16 = 106; // physical: key code
    pub const DOWN: u16 = 108;
    pub const PAGE_DOWN: u16 = 109;
}

impl State {
    /// A pressed key with the modifiers in effect (sticky keys included). True if the key
    /// was used.
    pub(super) fn shortcut(&mut self, code: u16, m: Modifiers) -> bool {
        if self.locked() {
            return false;
        }
        if m.has(Modifiers::SUPER) && self.super_shortcut(code, m) {
            return true;
        }
        if m.has(Modifiers::ALT) && code == code::F4 {
            if let Some(k) = self.focus.filter(|k| self.window_index(*k).is_some()) {
                self.request_close(k);
            }
            return true;
        }
        let menu = m.has(Modifiers::ALT) && !m.has(Modifiers::CTRL) && code == code::SPACE;
        if let Some(key) = self.focus.filter(|_| menu) {
            // (no shell, no menu: then the key is the app's)
            return self.ask_window_menu(key, None);
        }
        if m.has(Modifiers::ALT) && code == code::TAB {
            self.cycle_windows(m.has(Modifiers::SHIFT));
            return true;
        }
        // The shell takes the screenshot (its own service call); no app sees the key.
        code == code::PRINT && self.shell_shortcut(code)
    }

    /// The shortcuts with Super that the compositor keeps for itself.
    fn super_shortcut(&mut self, code: u16, m: Modifiers) -> bool {
        let (ctrl, shift) = (m.has(Modifiers::CTRL), m.has(Modifiers::SHIFT));
        // Towards the end of the row of workspaces (the overview lays it out by the language).
        let pressed_right = code == code::RIGHT; // physical: arrow key
        let forward = pressed_right != self.rtl(); // physical: mirrored by the language
        match code {
            code::LEFT | code::RIGHT if ctrl => self.step_workspace(forward), // physical: keys
            code::PAGE_UP | code::PAGE_DOWN => self.step_workspace(code == code::PAGE_DOWN),
            code::D if ctrl => {
                // One past the last adds a workspace; at the limit nothing happens.
                let _ = self.show_workspace(self.workspaces().count);
            }
            code::F4 if ctrl => self.close_workspace(),
            // The displays stand side by side on the desk, whatever the language.
            code::LEFT | code::RIGHT if shift => self.move_to_display(pressed_right), // physical
            _ => return self.snap_by_arrow(code),
        }
        true
    }

    /// Super+arrow: walks the focused window through the snap layouts.
    fn snap_by_arrow(&mut self, code: u16) -> bool {
        let arrow = match code {
            code::UP => Arrow::Up,
            code::DOWN => Arrow::Down,
            code::LEFT => Arrow::Left,   // physical
            code::RIGHT => Arrow::Right, // physical
            _ => return false,
        };
        let Some(i) = self.focus.and_then(|k| self.window_index(k)) else {
            return false;
        };
        let (state, snap) = wm::keyboard_snap(self.windows[i].state, self.windows[i].snap, arrow);
        self.set_window_state(i, state, snap);
        self.offer_free_half(i);
        true
    }

    /// The workspace after or before the shown one; none there: nothing.
    fn step_workspace(&mut self, forward: bool) {
        let ws = self.workspaces();
        let next = if forward {
            ws.current.checked_add(1).filter(|n| *n < ws.count)
        } else {
            ws.current.checked_sub(1)
        };
        if let Some(index) = next {
            let _ = self.show_workspace(index);
        }
    }

    /// Super+Shift+Left/Right: the focused window goes to the display on that side (around
    /// the ends, as on Windows) and keeps its place and its state there. `next`: the display
    /// after this one in the row ordered by position on the desk, else the one before.
    fn move_to_display(&mut self, next: bool) {
        let Some(i) = self.focus.and_then(|k| self.window_index(k)) else {
            return;
        };
        let frame = self.windows[i].frame;
        let mut displays: Vec<(Rect, _)> = self
            .layout
            .enabled()
            .map(|o| (o.logical_rect(), o.id))
            .collect();
        displays.sort_by_key(|(r, _)| (r.x, r.y)); // physical
        displays.dedup_by_key(|(r, _)| *r);
        let here = self.window_output(frame);
        let Some(at) = displays.iter().position(|(_, id)| Some(*id) == here) else {
            return;
        };
        let step = if next { 1 } else { displays.len() - 1 };
        let (_, target) = displays[(at + step) % displays.len()];
        self.move_window_to(i, target);
    }

    /// Window `i` goes to the display `target` and keeps its place and its state there.
    pub(super) fn move_window_to(&mut self, i: usize, target: OutputId) {
        let (frame, state, snap) = {
            let w = &self.windows[i];
            (w.frame, w.state, w.snap)
        };
        let at = |id| {
            let output = self.layout.enabled().find(|o| Some(o.id) == id)?;
            Some(output.logical_rect())
        };
        let places = (at(self.window_output(frame)), at(Some(target)));
        let (Some(from), Some(to)) = places else {
            return;
        };
        if from == to {
            return;
        }
        let work = self.work_area(target);
        let moved = |r: Rect| {
            wm::constrain(
                Rect::new(r.x - from.x + to.x, r.y - from.y + to.y, r.w, r.h),
                work,
                TITLEBAR,
            )
        };
        let area = self.windows[i].painted_area();
        self.damage_logical(area);
        let w = &mut self.windows[i];
        w.frame = moved(frame);
        w.back.frame = moved(w.back.frame);
        let area = w.painted_area();
        self.damage_logical(area);
        if state == WindowState::Normal && snap.is_none() {
            let frame = self.windows[i].frame;
            self.windows[i].back.frame = frame;
            self.configure_window(i, frame);
        } else {
            // Maximised, full screen or snapped: the same on the new display.
            self.set_window_state(i, state, snap);
        }
    }

    /// Alt+Tab: brings the window below the top one forward; Alt+Shift+Tab (`back`) the
    /// one at the bottom, which walks the windows the other way round. A minimised one is
    /// restored, the workspace of one that is not shown comes with it
    /// (`windows.switch_current_workspace_only` keeps to the shown one).
    fn cycle_windows(&mut self, back: bool) {
        let focus = self.focus;
        let all = !self.config.rules.cycle_here;
        let other = |w: &super::Window| Some(w.key) != focus && w.mapped && (all || w.place.shown);
        let found = if back {
            self.windows.iter().position(other)
        } else {
            self.windows.iter().rposition(other)
        };
        let Some(index) = found else {
            return;
        };
        let key = self.windows[index].key;
        self.reveal_window(index);
        self.unminimize(index);
        self.user_focus(key);
    }
}
