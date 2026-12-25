//! The helper's figure surface (HL-1): a popup of the bar above every window, rebuilt only
//! when how it looks or where it is changed; a click opens the helper's sheet, a drag moves
//! the figure (it goes where the pointer was let go).

use super::{screen, DesktopApp};
use crate::app::AppError;
use crate::model::figure::{self, Panels};
use crate::shell::{bar_panel, second_panel, Outcome};
use crate::view::figure as view;
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{Edge, HelperSign, Request, Role, SurfaceId};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::FigureMood;

/// What the figure's surface was built for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FigureKey {
    mood: FigureMood,
    at: (i32, i32),
    look: crate::view::Look,
    size: (u32, u32),
}

/// The figure's surface.
#[derive(Debug, Default)]
pub(super) struct FigureSurface {
    /// The surface, its offset and what it shows.
    pub(super) surface: Option<(SurfaceId, (i32, i32), FigureKey)>,
}

impl DesktopApp {
    /// What the panels take at the top and at the bottom.
    fn panels(&self) -> Panels {
        let (edge, thickness) = bar_panel(self.shell.shape);
        let dock = second_panel(self.shell.shape, self.shell.d.prefs.dock_size)
            .filter(|(e, _, _)| *e == Edge::Bottom)
            .map_or(0.0, |(_, t, _)| t);
        if edge == Edge::Top {
            Panels {
                top: thickness,
                bottom: dock,
            }
        } else {
            Panels {
                top: 0.0,
                bottom: thickness,
            }
        }
    }

    /// Where the figure is now (top-left, screen points).
    fn figure_place(&self) -> (f32, f32) {
        let rtl = self.look.lang.direction().is_rtl();
        let at = self.shell.d.overview.helper.figure_at;
        figure::place(at, screen(&self.host), self.panels(), rtl)
    }

    /// Shows, updates or removes the figure.
    pub(super) fn sync_figure(&mut self) -> Result<(), AppError> {
        let at = self.figure_place();
        let size = screen(&self.host);
        let key = FigureKey {
            mood: figure::mood(&self.shell.d),
            at: (at.0 as i32, at.1 as i32),
            look: self.look,
            size: (size.w as u32, size.h as u32),
        };
        let shown = figure::shown(&self.shell.d);
        match (shown, self.banners.figure.surface) {
            (false, Some((id, _, _))) => {
                self.banners.figure.surface = None;
                self.host.close(id)?;
                return Ok(());
            }
            (false, None) => return Ok(()),
            (true, Some((_, _, was))) if was == key => return Ok(()),
            _ => {}
        }
        let Some((view, mut place)) =
            view::build(&self.shell.d, at, self.look, size, &self.shell.tr)?
        else {
            return Ok(());
        };
        // the popup's parent is the bar; with a top bar its offsets count from there
        place.offset.1 += self.banner_shift();
        match self.banners.figure.surface {
            Some((id, offset, _)) if offset == place.offset => {
                self.host.replace(id, view, Some(place.surface));
                self.banners.figure.surface = Some((id, offset, key));
            }
            old => {
                if let Some((id, _, _)) = old {
                    self.host.close(id)?;
                }
                let role = Role::Popup {
                    parent: self.bar,
                    x: place.offset.0,
                    y: place.offset.1,
                };
                let id = self.host.open(
                    &WindowConfig::with_role(role, "", true),
                    view,
                    Some(place.surface),
                )?;
                self.banners.figure.surface = Some((id, place.offset, key));
                // it stays when the bar it is attached to hides itself (OFFEN-PLAN 5.4)
                let figure = Request::HelperSign(HelperSign::Figure(id));
                self.host.client.send(&figure)?;
            }
        }
        Ok(())
    }

    /// The figure's surface.
    pub(super) fn is_figure(&self, id: SurfaceId) -> bool {
        self.banners.figure.surface.is_some_and(|(f, _, _)| f == id)
    }

    /// A click on the figure opens or closes the helper's sheet; a drag moves it.
    pub(super) fn on_figure(&mut self, kind: &ActionKind) -> Outcome {
        match kind {
            ActionKind::Activated => self.shell.toggle_helper(),
            ActionKind::DragEnded { delta, .. } => {
                let to = figure::moved(
                    self.figure_place(),
                    (delta.x, delta.y),
                    screen(&self.host),
                    self.panels(),
                );
                let to = (to.0 as i32, to.1 as i32);
                self.shell.d.overview.helper.figure_at = Some(to);
                // kept beside the shell: it is there again after a restart
                figure::save(to, self.history_dir.as_deref(), &self.shell.user);
                Outcome::none()
            }
            _ => Outcome::none(),
        }
    }
}
