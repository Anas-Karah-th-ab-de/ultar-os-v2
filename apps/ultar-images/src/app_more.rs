//! "More": the commands that have no button in the bar (part of [`crate::app::ImagesApp`]).
//! Only what can be done now is in the menu.

use crate::app::{Command, ImagesApp};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Label, Menu, MenuItem};

/// The commands of the menu with their keys, in its order.
const MORE: [(Command, &str); 7] = [
    (Command::Open, "Ctrl+O"),
    (Command::Undo, "Ctrl+Z"),
    (Command::Cut, "C"),
    (Command::Save, "Ctrl+S"),
    (Command::Show, "F5"),
    (Command::Background, ""),
    (Command::Print, "Ctrl+P"),
];

impl ImagesApp {
    /// The commands of the menu that can do something now.
    pub fn more(&self) -> Vec<Command> {
        let all = MORE.iter().map(|m| m.0);
        all.filter(|c| self.enabled(*c)).collect()
    }

    /// Opens the menu under its button.
    pub(crate) fn open_more(&mut self) -> Result<(), UiError> {
        let Some(button) = self.button(Command::More) else {
            return Ok(());
        };
        let items = MORE.iter().zip(1..).filter(|(m, _)| self.enabled(m.0));
        let items = items.map(|((command, keys), id)| {
            let item = MenuItem::new(id, Label::key(command.key()));
            match *keys {
                "" => item,
                keys => item.shortcut(Label::shortcut(self.ui.translator(), keys)),
            }
        });
        let menu = Menu::new(items.collect());
        self.ui.open_menu(button, menu)
    }

    /// An item of the menu was chosen; `false`: the action is not the menu's.
    pub(crate) fn more_action(&mut self, action: &Action) -> Result<bool, UiError> {
        let ActionKind::MenuChosen(id) = action.kind else {
            return Ok(false);
        };
        if self.button(Command::More) != Some(action.node) {
            return Ok(false);
        }
        if let Some((command, _)) = (id as usize).checked_sub(1).and_then(|i| MORE.get(i)) {
            self.command(*command)?;
        }
        Ok(true)
    }
}
