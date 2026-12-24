//! The surface of the pill "another device sees this screen" (`view/watched.rs`): a popup of
//! the status bar above every app, there exactly as long as the mesh says somebody watches.

use super::{ProgramError, ShellProgram};
use crate::click::Click;
use crate::program::shown::Shown;
use crate::view::{metrics, Part};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::Role;
use ultar_ui::geom::{Rect, Size};
use ultar_ui::tokens::Space;

/// Distance from the status bar.
const GAP: Space = Space::S4;

impl ShellProgram {
    /// Shows, updates or removes the pill.
    pub(super) fn show_watched(&mut self) -> Result<(), ProgramError> {
        if self.model.status.signs.view.watched_by.is_none() {
            if let Some((id, _)) = self.s.watched.take() {
                self.host.close(id)?;
                self.built.remove(&id);
            }
            return Ok(());
        }
        // as wide as what it says, at most the screen
        let (mut ui, built) = self.new_tree(self.screen, Part::Watched)?;
        ui.set_transparent_background();
        let content = ui.content_size();
        let size = Size::new(content.w.min(self.screen.w), content.h);
        ui.set_size(size)?;
        let ui = Shown::new(ui, &built);
        let x = ((self.screen.w - size.w) / 2.0).round() as i32;
        let id = match self.s.watched {
            Some((id, at)) if at == x => {
                self.host.replace(id, ui, Some(size));
                id
            }
            old => {
                if let Some((id, _)) = old {
                    self.host.close(id)?;
                    self.built.remove(&id);
                }
                let role = Role::Popup {
                    parent: self.s.status,
                    x,
                    y: (metrics::status() + GAP.points()) as i32,
                };
                let config = WindowConfig::with_role(role, "", true);
                self.host.open(&config, ui, Some(size))?
            }
        };
        self.s.watched = Some((id, x));
        self.built.insert(id, built);
        Ok(())
    }

    /// Where the node of `click` is on the screen, when it is on the pill (tests).
    pub(super) fn locate_watched(&self, click: &Click) -> Option<Rect> {
        let (id, x) = self.s.watched?;
        let node = self.built.get(&id)?.node(click)?;
        let r = self.host.view(id)?.rect(node)?;
        let y = metrics::status() + GAP.points();
        Some(Rect::new(r.x + x as f32, r.y + y, r.w, r.h))
    }
}
