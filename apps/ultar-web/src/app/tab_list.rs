//! What the list of all tabs does (`chrome::tab_list`), opened with the button beside the tabs
//! that have room.

use super::{AppError, Browser, Overlay};
use crate::chrome::tab_list::{self, TabList};
use crate::chrome::Act;
use crate::engine::WebEngine;
use ultar_ui::event::{Action, ActionKind};

impl<E: WebEngine> Browser<E> {
    /// Opens the list of all tabs (`browser.tabs`).
    pub fn open_tabs(&mut self) -> Result<(), AppError> {
        self.close_overlay()?;
        let view = self.view();
        let list = tab_list::open(&mut self.ui, &view)?;
        self.overlay = Overlay::Tabs(list);
        Ok(())
    }

    /// An action inside the list; `false` when it was not one.
    pub(super) fn tabs_action(&mut self, p: &TabList, a: &Action) -> Result<bool, AppError> {
        let row = p.rows.iter().position(|(tab, _)| *tab == a.node);
        let gone = p.rows.iter().position(|(_, close)| *close == a.node);
        match (a.kind, row, gone) {
            (ActionKind::Activated, Some(tab), _) => {
                self.close_overlay()?;
                self.select_tab(tab)?;
            }
            (ActionKind::Activated, _, Some(tab)) | (ActionKind::MiddleClicked, Some(tab), _) => {
                self.close_overlay()?;
                self.close_tab(tab)?;
                // (as long as the strip has no room for all of them)
                if self.chrome.node(Act::AllTabs).is_some() && !self.closed {
                    self.open_tabs()?;
                }
            }
            (ActionKind::Activated, ..) if a.node == p.close => self.close_overlay()?,
            _ => return Ok(false),
        }
        Ok(true)
    }
}
