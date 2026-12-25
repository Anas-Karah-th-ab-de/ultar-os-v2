//! The free half beside a docked window (`windows.snap_suggest`, OFFEN-PLAN 11.12). The person
//! docks a window to one half of a display – dragged to its edge or with Super and an arrow –, and
//! nothing fills the other half: the shell is told and offers the other windows there. One it
//! names fills the half.

use super::{ClientId, State};
use crate::wm::{self, Snap};
use ultar_surface::proto::{ErrorCode, Event, OutputId, WindowState};

/// The half opposite of `snap` (`None`: it is a quarter).
const fn opposite(snap: Snap) -> Option<Snap> {
    match snap {
        Snap::Left => Some(Snap::Right), // physical: the two halves
        Snap::Right => Some(Snap::Left), // physical: the two halves
        _ => None,
    }
}

impl State {
    /// The half beside window `i`, when it is docked to the other one: which and where.
    fn half_beside(&self, i: usize) -> Option<(Snap, OutputId)> {
        let w = self.windows.get(i)?;
        let docked = w.state == WindowState::Normal && w.mapped && !w.secure;
        let free = w.snap.filter(|_| docked).and_then(opposite)?;
        Some((free, self.window_output(w.frame)?))
    }

    /// The person docked window `i`: the shell is told of the other half when nothing fills it.
    pub(super) fn offer_free_half(&mut self, i: usize) {
        if !self.config.rules.snap_suggest || self.locked() {
            return;
        }
        let Some((free, output)) = self.half_beside(i) else {
            return;
        };
        let (id, area) = (self.windows[i].id, self.work_area(output));
        let filled = self.windows.iter().any(|w| {
            let shown = w.mapped && w.place.shown && w.state == WindowState::Normal;
            shown && w.snap == Some(free) && self.window_output(w.frame) == Some(output)
        });
        if filled {
            return;
        }
        let r = wm::snap_rect(free, area);
        let half = (r.x, r.y, r.w.max(0) as u32, r.h.max(0) as u32);
        for shell in self.clients_with_shell() {
            self.send(shell, Event::FreeHalf { window: id, half });
        }
    }

    /// `WindowBeside`: the window fills the half beside another one, comes back when it was
    /// minimised, and has the keys. A window that went, or is not docked any more: nothing.
    pub(super) fn window_beside(
        &mut self,
        client: ClientId,
        (window, beside): (u32, u32),
    ) -> Result<(), ErrorCode> {
        self.shell_only(client)?;
        let at = |id: u32| self.windows.iter().position(|w| w.id == id && !w.secure);
        let (Some(i), Some(other)) = (at(window), at(beside)) else {
            return Ok(());
        };
        let Some((free, output)) = self.half_beside(other).filter(|_| i != other) else {
            return Ok(());
        };
        let key = self.windows[i].key;
        self.bring_forward(window);
        // (raised, it has another place in the list)
        if let Some(i) = self.window_index(key) {
            if self.window_output(self.windows[i].frame) != Some(output) {
                self.move_window_to(i, output);
            }
            self.set_window_state(i, WindowState::Normal, Some(free));
        }
        Ok(())
    }
}
