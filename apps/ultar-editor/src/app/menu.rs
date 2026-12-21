//! The menu of the text (secondary click, menu key; board *MeshClipboard*, OFFEN-PLAN 6.10):
//! Cut, Copy, Paste and Select all. When the clipboard holds another device's entry, Paste
//! names that device ("Paste from KM One") and a line under it says what it is: text or
//! picture, its size and how long ago it came (the compositor knows it from the device mesh).

use super::Editor;
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::icon::IconId;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Label, Menu, MenuItem};

/// Another device's entry on the clipboard, as the window learns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasteFrom {
    /// The paired device's name (data).
    pub device: String,
    /// A picture (else text).
    pub image: bool,
    /// Characters of a text, bytes of a picture.
    pub size: u32,
    /// Seconds since it came.
    pub age_s: u32,
}

/// Ids of the menu's items.
pub mod item {
    /// Cut (Ctrl+X).
    pub const CUT: u32 = 1;
    /// Copy (Ctrl+C).
    pub const COPY: u32 = 2;
    /// Paste (Ctrl+V), "Paste from <device>" for another device's entry.
    pub const PASTE: u32 = 3;
    /// The line about another device's entry (not a command).
    pub const ABOUT: u32 = 4;
    /// Select all (Ctrl+A).
    pub const ALL: u32 = 5;
}

/// The age as the line says it: seconds under a minute, then minutes.
fn age(tr: &ultar_i18n::Translator, s: u32) -> String {
    let (key, n) = if s < 60 {
        ("editor.menu.age.s", s)
    } else {
        ("editor.menu.age.min", s / 60)
    };
    Label::key_with(key, &[("n", &n.to_string())])
        .resolve(tr)
        .into_owned()
}

impl Editor {
    /// The clipboard holds another device's entry (`Some`) or not; the menu follows.
    pub fn set_paste_from(&mut self, from: Option<PasteFrom>) -> Result<(), UiError> {
        if self.paste_from != from {
            self.paste_from = from;
            self.set_menu()?;
        }
        Ok(())
    }

    /// The menu of the text as it is now (selection, clipboard).
    pub fn text_menu(&self) -> Menu {
        let tr = self.ui.translator();
        let ctrl = |k: &str| Label::data(&format!("Ctrl+{k}"));
        let selected = self.doc.selection().is_some();
        let mut cut = MenuItem::new(item::CUT, Label::key("editor.menu.cut")).shortcut(ctrl("X"));
        let mut copy =
            MenuItem::new(item::COPY, Label::key("editor.menu.copy")).shortcut(ctrl("C"));
        if !selected {
            cut = cut.disabled();
            copy = copy.disabled();
        }
        let mut items = vec![cut, copy];
        match &self.paste_from {
            Some(from) => {
                let paste = Label::key_with("editor.menu.paste_from", &[("device", &from.device)]);
                items.push(
                    MenuItem::new(item::PASTE, paste)
                        .icon(IconId::Clipboard)
                        .shortcut(ctrl("V")),
                );
                let key = if from.image {
                    "editor.menu.about.picture"
                } else {
                    "editor.menu.about.text"
                };
                let size = if from.image {
                    ultar_i18n::units::format_size(u64::from(from.size), tr)
                } else {
                    from.size.to_string()
                };
                let age = age(tr, from.age_s);
                let about = Label::key_with(key, &[("size", &size), ("age", &age)]);
                items.push(MenuItem::new(item::ABOUT, about).disabled());
            }
            None => items.push(
                MenuItem::new(item::PASTE, Label::key("editor.menu.paste")).shortcut(ctrl("V")),
            ),
        }
        items.push(
            MenuItem::new(item::ALL, Label::key("editor.menu.all"))
                .shortcut(ctrl("A"))
                .separated(),
        );
        Menu::new(items)
    }

    /// Gives the text its menu (after every change of the selection or the clipboard).
    pub(super) fn set_menu(&mut self) -> Result<(), UiError> {
        let Some(text) = self.nodes.text else {
            return Ok(());
        };
        let menu = self.text_menu();
        self.ui.set_context_menu(text, Some(menu))
    }

    /// An item of the menu was chosen: the same as its key.
    pub(super) fn menu_chosen(&mut self, id: u32) -> Result<(), UiError> {
        let letter = match id {
            item::CUT => 'x',
            item::COPY => 'c',
            item::PASTE => 'v',
            item::ALL => 'a',
            _ => return Ok(()),
        };
        let modifiers = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        self.key(Event::Key {
            key: Key::Char(letter),
            modifiers,
        })
    }
}
