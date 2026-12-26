//! The sheet between the bars: the quick settings, the recent apps, the search, the helper's page
//! and the other pages over the home screen. While it is open it has the keyboard, the real one
//! and the one on the screen: an app behind it gets no key. Its tree is built again for every
//! change of the model; what the person is doing in it goes on – a list stays where they scrolled
//! it, the helper's field keeps the keyboard.

use super::shell::ShellProgram;
use super::shown::Shown;
use super::ProgramError;
use crate::model::Screen;
use crate::view::{self, metrics, Built, Part};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{Request, Role, SurfaceId};
use ultar_ui::geom::Size;
use ultar_ui::tokens::InputMode;
use ultar_ui::ui::{Ui, UiError};

/// The open sheet.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sheet {
    /// Its surface.
    pub(super) id: SurfaceId,
    /// What it shows.
    screen: Screen,
    /// How many requests the helper's page lists: a new one stands at its end.
    asked: usize,
}

/// The pages shown as a sheet over the home screen.
fn is_sheet(screen: Screen) -> bool {
    !matches!(screen, Screen::Lock | Screen::Home)
}

impl ShellProgram {
    /// An empty tree for fingers, as the person wants it to look.
    pub(super) fn empty_tree(&self, size: Size) -> Result<Ui, UiError> {
        match &self.link {
            Some(link) => link.look().tree(self.env, size, &self.tr),
            None => Ui::new(self.env, InputMode::Touch, size, self.tr.clone()),
        }
    }

    /// A new tree of `part` of the screen.
    pub(super) fn new_tree(&self, size: Size, part: Part) -> Result<(Ui, Built), ProgramError> {
        let mut ui = self.empty_tree(size)?;
        let built = view::build(&mut ui, &self.model, part)?;
        if let Some(field) = built.search {
            ui.focus(field)?;
        }
        Ok((ui, built))
    }

    /// Opens the sheet of the page shown, builds it again, or closes it.
    pub(super) fn show_sheet(&mut self) -> Result<(), ProgramError> {
        let screen = self.model.screen;
        if !is_sheet(screen) {
            if let Some(sheet) = self.s.sheet.take() {
                self.host.close(sheet.id)?;
                self.built.remove(&sheet.id);
                self.keyboard_to(SurfaceId(0))?;
            }
            return Ok(());
        }
        let height = self.screen.h - metrics::status() - metrics::nav();
        let size = Size::new(self.screen.w, height.max(1.0));
        let (ui, built) = self.new_tree(size, Part::Body)?;
        let mut ui = Shown::new(ui, &built);
        let asked = self.model.status.helper.talk.len();
        if let Some(before) = self.s.sheet.filter(|sheet| sheet.screen == screen) {
            if let Some(old) = self.host.view(before.id) {
                ui.go_on(old, before.asked != asked);
            }
        }
        let id = match self.s.sheet {
            Some(sheet) => {
                self.host.replace(sheet.id, ui, Some(size));
                sheet.id
            }
            None => {
                let role = Role::Popup {
                    parent: self.s.status,
                    x: 0,
                    y: metrics::status() as i32,
                };
                let config = WindowConfig::with_role(role, "", false);
                let id = self.host.open(&config, ui, Some(size))?;
                self.keyboard_to(id)?;
                id
            }
        };
        self.s.sheet = Some(Sheet { id, screen, asked });
        self.built.insert(id, built);
        Ok(())
    }

    /// The keyboard goes to `surface` of the shell; 0: back to the app in front.
    fn keyboard_to(&mut self, surface: SurfaceId) -> Result<(), ProgramError> {
        Ok(self.host.client.send(&Request::ShellFocus { surface })?)
    }
}
