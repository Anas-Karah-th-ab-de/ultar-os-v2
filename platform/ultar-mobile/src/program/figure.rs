//! The helper over everything on the phone (OFFEN-PLAN 5.4): its figure (board
//! CompactHelperFigure), a popup above the home screen and the apps – a tap opens the helper's
//! page, a drag moves the figure and it stays there –, and the glow of the screen's edges while
//! the helper listens or works (board HelperGlow), which the compositor draws. The figure is
//! built again only when how it looks or where it is changed.

use super::shell::ShellProgram;
use super::shown::Shown;
use super::ProgramError;
use crate::model::helper::{figure_file, figure_place, figure_shown, save_figure};
use crate::view::helper::{figure, Around};
use crate::view::metrics;
use ultar_shell_host::helper::{moved, Panels};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{HelperSign, Request, Role, SurfaceId};
use ultar_ui::geom::Point;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::InputMode;
use ultar_ui::ui::Ui;
use ultar_ui::widgets::FigureMood;

/// The figure's surface and what it was built for.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Shape {
    pub(super) id: SurfaceId,
    mood: FigureMood,
    around: Around,
    env: PaintEnv,
}

/// What the bars take at the top and at the bottom.
fn bars() -> Panels {
    Panels {
        top: metrics::status(),
        bottom: metrics::nav(),
    }
}

impl ShellProgram {
    /// The glow and the figure as the helper is now.
    pub(super) fn show_helper(&mut self) -> Result<(), ProgramError> {
        let helper = &mut self.model.status.helper;
        let busy = helper.talk.busy();
        if let Some(glow) = helper.glow.change(busy, self.model.now_ms) {
            let sign = Request::HelperSign(HelperSign::Glow(glow));
            if self.host.client.send(&sign).is_err() {
                helper.glow.not_told();
            }
        }
        if figure_shown(&self.model) {
            self.show_figure()
        } else if let Some(gone) = self.s.figure.take() {
            self.built.remove(&gone.id);
            Ok(self.host.close(gone.id)?)
        } else {
            Ok(())
        }
    }

    /// Where the figure is now (top-left corner, screen points).
    fn figure_at(&self) -> (f32, f32) {
        let rtl = self.env.direction == ultar_i18n::Direction::Rtl;
        let dock = metrics::nav() + metrics::cell();
        figure_place(&self.model, self.screen, bars(), dock, rtl)
    }

    fn show_figure(&mut self) -> Result<(), ProgramError> {
        let helper = &self.model.status.helper;
        let mood = helper.talk.mood(helper.incognito);
        let around = Around::of(self.figure_at(), self.screen);
        let env = self.env;
        let was = self.s.figure.as_ref();
        if was.is_some_and(|s| (s.mood, s.around, s.env) == (mood, around, env)) {
            return Ok(());
        }
        let mut ui = Ui::new(env, InputMode::Touch, around.surface, self.tr.clone())?;
        let built = figure(&mut ui, mood, &around)?;
        let shown = Shown::new(ui, &built);
        let size = Some(around.surface);
        let id = match self.s.figure.take() {
            Some(was) if was.around == around => {
                self.host.replace(was.id, shown, size);
                was.id
            }
            old => {
                if let Some(old) = old {
                    self.built.remove(&old.id);
                    self.host.close(old.id)?;
                }
                let role = Role::Popup {
                    parent: self.s.status,
                    x: around.at.0,
                    y: around.at.1,
                };
                let config = WindowConfig::with_role(role, "", true);
                self.host.open(&config, shown, size)?
            }
        };
        self.built.insert(id, built);
        self.s.figure = Some(Shape {
            id,
            mood,
            around,
            env,
        });
        Ok(())
    }

    /// The person dragged the figure by `delta`: it stays there, also after a restart.
    pub(super) fn move_figure(&mut self, delta: Point) {
        let to = moved(self.figure_at(), (delta.x, delta.y), self.screen, bars());
        let to = (to.0 as i32, to.1 as i32);
        self.model.status.helper.figure.at = Some(to);
        if let Some(file) = figure_file(self.home_file.as_deref()) {
            save_figure(&file, to);
        }
    }

    /// The figure's surface and the middle of the figure on the screen (tests).
    pub fn locate_figure(&self) -> Option<(SurfaceId, Point)> {
        let shape = self.s.figure.as_ref()?;
        Some((shape.id, shape.around.middle()))
    }
}
