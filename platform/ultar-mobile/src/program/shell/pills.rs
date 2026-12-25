//! The small surfaces above every app, one under the other below the status bar: the pill "another
//! device sees this screen" (`view/watched.rs`), there exactly as long as the mesh says somebody
//! watches, and the strip while signing out, a restart or switching off waits for the apps
//! (`view/leaving.rs`).

use super::{ProgramError, ShellProgram};
use crate::click::Click;
use crate::program::shown::Shown;
use crate::view::{metrics, Part};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{Role, SurfaceId};
use ultar_ui::geom::{Rect, Size};
use ultar_ui::tokens::Space;

/// Distance from the status bar and between the two.
const GAP: Space = Space::S4;
/// What each of them shows, from the top.
const PILLS: [Part; 2] = [Part::Watched, Part::Leaving];

/// The surfaces of [`PILLS`] and where they are.
pub(super) type Pills = [Option<(SurfaceId, (i32, i32))>; PILLS.len()];

impl ShellProgram {
    /// Shows, updates or removes the pills.
    pub(super) fn show_pills(&mut self) -> Result<(), ProgramError> {
        let mut y = metrics::status() + GAP.points();
        for (place, part) in PILLS.into_iter().enumerate() {
            let there = match part {
                Part::Watched => self.model.status.signs.view.watched_by.is_some(),
                _ => crate::app_leave::shown(&self.model).is_some(),
            };
            if there {
                y += self.show_pill(place, part, y)? + GAP.points();
            } else {
                self.close_pill(place)?;
            }
        }
        Ok(())
    }

    /// The pill `part` at the height `y`, in the middle; its own height.
    fn show_pill(&mut self, place: usize, part: Part, y: f32) -> Result<f32, ProgramError> {
        // as wide as what it says, at most the screen
        let (mut ui, built) = self.new_tree(self.screen, part)?;
        ui.set_transparent_background();
        let content = ui.content_size();
        let size = Size::new(content.w.min(self.screen.w), content.h);
        ui.set_size(size)?;
        let ui = Shown::new(ui, &built);
        let x = ((self.screen.w - size.w) / 2.0).round() as i32;
        let at = (x, y as i32);
        let id = match self.s.pills[place] {
            Some((id, before)) if before == at => {
                self.host.replace(id, ui, Some(size));
                id
            }
            _ => {
                self.close_pill(place)?;
                let role = Role::Popup {
                    parent: self.s.status,
                    x: at.0,
                    y: at.1,
                };
                let config = WindowConfig::with_role(role, "", true);
                self.host.open(&config, ui, Some(size))?
            }
        };
        self.s.pills[place] = Some((id, at));
        self.built.insert(id, built);
        Ok(size.h)
    }

    fn close_pill(&mut self, place: usize) -> Result<(), ProgramError> {
        if let Some((id, _)) = self.s.pills[place].take() {
            self.host.close(id)?;
            self.built.remove(&id);
        }
        Ok(())
    }

    /// Where the node of `click` is on the screen, when it is on one of the pills (tests).
    pub(super) fn locate_pill(&self, click: &Click) -> Option<Rect> {
        self.s.pills.iter().flatten().find_map(|(id, (x, y))| {
            let node = self.built.get(id)?.node(click)?;
            let r = self.host.view(*id)?.rect(node)?;
            Some(Rect::new(r.x + *x as f32, r.y + *y as f32, r.w, r.h))
        })
    }
}
