//! A shell panel hidden in place (`Request::SetPanelHidden`, the setting `bar.autohide`),
//! and windows that follow the work area.
//!
//! A hidden panel keeps its surface and its place but is not drawn and reserves no room:
//! the work area grows to the screen edge. Its popups (sheets, menus, banners) are hidden
//! with it and take no input, and the keyboard is taken back from them – nothing invisible
//! may hold the pointer or the keys; only the helper's figure stays (`helper_sign.rs`,
//! OFFEN-PLAN 5.4). Only a line [`HIDDEN_EDGE`] thick at the panel's screen
//! edge still takes the pointer, at the panel's place in the stack (below system dialogs,
//! the lock screen and everything else above panels), so the usual `PointerEnter` tells the
//! shell to show the panel again.
//!
//! Whenever the work area of a display changes (a panel is hidden, shown, gets its
//! first content or goes, the keyboard on the screen comes or goes), maximised and snapped
//! windows are asked to fill the new area – once per change, never per frame. A system dialog
//! goes above the keyboard: nobody types a PIN into a field they cannot see.

use super::{ClientId, State, SurfaceKey};
use crate::geom::Rect;
use crate::wm;
use ultar_surface::proto::{ErrorCode, Rights, Role, SurfaceId, WindowState};

/// Thickness of the line a hidden panel keeps at its screen edge (logical points).
pub const HIDDEN_EDGE: i32 = 1;

/// Hidden panels and the work area windows were last laid out for.
#[derive(Debug, Default)]
pub struct PanelHide {
    /// The hidden panels (only existing panel surfaces of shell clients).
    panels: Vec<SurfaceKey>,
    /// The displays' work areas at the last layout.
    work: Vec<Rect>,
}

impl State {
    /// True for a hidden panel.
    pub fn panel_hidden(&self, key: SurfaceKey) -> bool {
        self.session.shell.hide.panels.contains(&key)
    }

    /// True for a hidden panel and for the popups attached to one.
    pub(super) fn hidden_with_panel(&self, key: SurfaceKey) -> bool {
        self.session.shell.figure != Some(key) && self.of_hidden_panel(key)
    }

    /// True for the helper's figure while the panel it is attached to is hidden.
    pub(super) fn figure_alone(&self, key: SurfaceKey) -> bool {
        self.session.shell.figure == Some(key) && self.of_hidden_panel(key)
    }

    fn of_hidden_panel(&self, key: SurfaceKey) -> bool {
        if self.session.shell.hide.panels.is_empty() {
            return false;
        }
        let parent = match self.surface(key).map(|s| s.role) {
            Some(Role::Popup { parent, .. }) => SurfaceKey {
                client: key.client,
                surface: parent,
            },
            _ => key,
        };
        self.panel_hidden(parent)
    }

    /// The line at the screen edge a hidden panel takes the pointer on (`None`: not hidden).
    pub(super) fn hidden_edge(&self, key: SurfaceKey) -> Option<Rect> {
        if !self.panel_hidden(key) {
            return None;
        }
        let Role::Panel { edge, .. } = self.surface(key)?.role else {
            return None;
        };
        let screen = self.layer_output(key)?.logical_rect();
        Some(super::layers::panel_strip(
            screen,
            edge,
            HIDDEN_EDGE,
            self.rtl(),
        ))
    }

    /// `SetPanelHidden`: only a shell client, and only for a panel of its own.
    pub(super) fn set_panel_hidden(
        &mut self,
        client: ClientId,
        surface: SurfaceId,
        hidden: bool,
    ) -> Result<(), ErrorCode> {
        let c = self.clients.get(&client).ok_or(ErrorCode::UnknownObject)?;
        if !c.rights.contains(Rights::SHELL) {
            return Err(ErrorCode::Permission);
        }
        let is_panel =
            (c.surfaces.get(&surface)).is_some_and(|s| matches!(s.role, Role::Panel { .. }));
        if !is_panel {
            return Err(ErrorCode::UnknownObject);
        }
        let key = SurfaceKey { client, surface };
        if self.panel_hidden(key) == hidden {
            return Ok(());
        }
        if hidden {
            self.session.shell.hide.panels.push(key);
            if (self.session.shell.focus).is_some_and(|f| self.hidden_with_panel(f)) {
                self.drop_shell_focus();
            }
        } else {
            self.session.shell.hide.panels.retain(|k| *k != key);
        }
        self.damage_panel(key);
        self.sync_work_area();
        if self.pointer.grab.is_none() {
            self.update_hover();
        }
        Ok(())
    }

    /// Repaints where a panel and its popups are.
    fn damage_panel(&mut self, key: SurfaceKey) {
        let family: Vec<Rect> = (self.layers.iter())
            .filter(|&&k| {
                k == key
                    || matches!(self.surface(k).map(|s| s.role),
                        Some(Role::Popup { parent, .. })
                            if k.client == key.client && parent == key.surface)
            })
            .filter_map(|&k| self.layer_rect(k))
            .collect();
        for rect in family {
            self.damage_logical(rect);
        }
    }

    /// True for the layers windows keep clear of: panels and the keyboard on the screen.
    pub(super) fn takes_room(&self, key: SurfaceKey) -> bool {
        let role = self.surface(key).map(|s| s.role);
        matches!(role, Some(Role::Panel { .. } | Role::InputPanel))
    }

    /// A panel surface went, or the keyboard on the screen.
    pub(super) fn panel_gone(&mut self, key: SurfaceKey) {
        self.session.shell.hide.panels.retain(|k| *k != key);
        self.sync_work_area();
    }

    /// Lays the windows out again if the work areas are not those they were last laid out
    /// for. Called when a panel changes, never per frame.
    pub(super) fn sync_work_area(&mut self) {
        let work: Vec<Rect> = (self.layout.enabled())
            .map(|o| self.work_area(o.id))
            .collect();
        if work.is_empty() || self.session.shell.hide.work == work {
            return;
        }
        self.session.shell.hide.work = work;
        self.fit_windows_to_work_area();
    }

    /// Asks every maximised and snapped window whose place is not the one its work area
    /// gives it to take that (a configure, as when it was maximised or snapped). Minimised
    /// windows are placed when they come back.
    fn fit_windows_to_work_area(&mut self) {
        for i in 0..self.windows.len() {
            let w = &self.windows[i];
            if w.secure {
                self.fit_dialog(i);
                continue;
            }
            let (state, snap) = (w.state, w.snap);
            let asked = w.pending.map_or(w.frame, |(_, frame)| frame);
            let Some(output) = self.window_output(asked) else {
                continue;
            };
            let target = match (state, snap) {
                (WindowState::Maximized, _) => self.maximized_area(i, output),
                (WindowState::Normal, Some(s)) => wm::snap_rect(s, self.work_area(output)),
                _ => continue,
            };
            if target != asked {
                self.configure_window(i, target);
            }
        }
    }

    /// A system dialog in a new work area: on the phone it covers it again, elsewhere it goes up
    /// as far as the keyboard on the screen reaches over it.
    fn fit_dialog(&mut self, i: usize) {
        let w = &self.windows[i];
        let asked = w.pending.map_or(w.frame, |(_, frame)| frame);
        let Some(output) = self.window_output(asked) else {
            return;
        };
        let work = self.work_area(output);
        if self.session.shell.phone.on {
            if super::windows::in_ring(work) != asked {
                self.configure_window(i, super::windows::in_ring(work));
            }
        } else if asked.max_y() > work.max_y() {
            self.move_frame(i, asked.x, (work.max_y() - asked.h).max(work.y));
        }
    }
}
