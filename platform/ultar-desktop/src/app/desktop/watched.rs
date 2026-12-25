//! The surface of the pill "somebody watches" (remote view): a popup of the bar above every
//! window, rebuilt only when what it says changed; its button ends the view.

use super::{screen, DesktopApp};
use crate::app::AppError;
use crate::model::services::Call;
use crate::shell::{Effect, Outcome};
use crate::view::{watched, Look, Target};
use ultar_bus::messages::mesh_view::ViewState;
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{Role, SurfaceId};
use ultar_ui::event::ActionKind;

/// What the pill was built for: the view, the look, the screen.
type Key = (ViewState, Look, (u32, u32));

/// The pill's surface.
#[derive(Debug, Default)]
pub(super) struct WatchedSurface {
    /// The surface, its offset and what it shows.
    pub(super) surface: Option<(SurfaceId, (i32, i32), Key)>,
}

impl DesktopApp {
    /// Shows, updates or removes the pill.
    pub(super) fn sync_watched(&mut self) -> Result<(), AppError> {
        let size = screen(&self.host);
        let state = self.shell.d.svc.signs.view.clone();
        let key: Key = (state, self.look, (size.w as u32, size.h as u32));
        let watched = key.0.watched_by.is_some();
        let old = self.banners.watched.surface.take();
        if let Some((id, offset, was)) = old.as_ref() {
            if watched && *was == key {
                self.banners.watched.surface = Some((*id, *offset, key));
                return Ok(());
            }
        }
        let built = watched::build(&self.shell.d, self.look, size, &self.shell.tr)?;
        let Some((view, mut place)) = built else {
            if let Some((id, _, _)) = old {
                self.host.close(id)?;
            }
            return Ok(());
        };
        // the popup's parent is the bar; with a top bar its offsets count from there
        place.offset.1 += self.banner_shift();
        if let Some((id, offset, _)) = old {
            if offset == place.offset {
                self.host.replace(id, view, Some(place.surface));
                self.banners.watched.surface = Some((id, offset, key));
                return Ok(());
            }
            self.host.close(id)?;
        }
        let role = Role::Popup {
            parent: self.bar,
            x: place.offset.0,
            y: place.offset.1,
        };
        let config = WindowConfig::with_role(role, "", true);
        let id = self.host.open(&config, view, Some(place.surface))?;
        self.banners.watched.surface = Some((id, place.offset, key));
        Ok(())
    }
}

/// "Stop" of the pill: the view ends for both devices.
pub(super) fn on_watched(target: &Target, kind: &ActionKind) -> Option<Outcome> {
    let stop = *target == Target::WatchedStop && *kind == ActionKind::Activated;
    stop.then(|| Outcome::effect(Effect::Service(Call::ViewStop)))
}
