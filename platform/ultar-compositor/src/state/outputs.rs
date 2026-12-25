//! Reacting to output changes: tell clients, move windows back onto a
//! display (`homes.rs`), resize maximised/snapped windows and layers.

use super::State;
use crate::decor::TITLEBAR;
use crate::geom::Rect;
use crate::wm;
use ultar_surface::proto::{Event, WindowState};

impl State {
    /// Call after the output layout changed (hot-plug, mode, scale).
    pub fn outputs_changed(&mut self) {
        let infos: Vec<_> = self.layout.enabled().map(|o| o.info()).collect();
        let ids: Vec<_> = self.clients.keys().copied().collect();
        for client in ids {
            for info in &infos {
                self.send(client, Event::Output(info.clone()));
            }
        }
        let came = self.follow_displays();
        for i in 0..self.windows.len() {
            self.refit(i);
        }
        self.go_home(&came);
        let layers = self.layers.clone();
        for key in layers {
            self.configure_layer(key);
        }
        self.damage_all();
        self.broadcast_output_details();
        let (px, py) = (self.pointer.x.floor() as i32, self.pointer.y.floor() as i32);
        if !self
            .layout
            .enabled()
            .any(|o| o.logical_rect().contains(px, py))
        {
            // The display under the pointer is gone: to the primary's middle.
            if let Some(r) = self.layout.primary().map(|o| o.logical_rect()) {
                self.pointer_to(f64::from(r.x + r.w / 2), f64::from(r.y + r.h / 2));
            }
        }
    }

    /// Window `i` after the displays changed: as it stands, on its display; when that one is
    /// gone, on the main one.
    fn refit(&mut self, i: usize) {
        let bounds = self.layout.bounds();
        let main = self.layout.primary().map_or(bounds, |o| o.logical_rect());
        let on_main = |r: Rect| wm::place_new(main, r.w, r.h - TITLEBAR, TITLEBAR, 0);
        let on_screen = |r: Rect| {
            let mut displays = self.layout.enabled();
            displays.any(|o| o.logical_rect().intersect(&r).is_some())
        };
        let w = &self.windows[i];
        let (state, snap, frame, back) = (w.state, w.snap, w.frame, w.back.frame);
        let docked = state == WindowState::Normal && snap.is_some();
        if docked || matches!(state, WindowState::Maximized | WindowState::Fullscreen) {
            // (what it returns to has to be on a display, too)
            let back = if on_screen(back) { back } else { on_main(back) };
            self.windows[i].back.frame = back;
            self.set_window_state(i, state, snap);
        } else if on_screen(frame) {
            self.windows[i].frame = wm::constrain(frame, bounds, TITLEBAR);
        } else {
            let target = on_main(frame);
            self.windows[i].frame = target;
            self.windows[i].back.frame = target;
            self.configure_window(i, target);
        }
    }
}
