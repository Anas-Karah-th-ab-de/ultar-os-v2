//! The menu of a text field, toolkit-wide (secondary click, long press, menu key): Cut, Copy,
//! Paste and Select all, the same as their keys. When the clipboard holds another device's
//! entry, Paste names that device ("Paste from KM One") and a line under it says what it is:
//! text or picture, its size and how long ago it came (board *MeshClipboard*, OFFEN-PLAN 6.10).
//! The window learns the entry's origin from the compositor and sets it with
//! [`Ui::set_paste_from`]; every app built on the toolkit shows it without code of its own.
//! A menu set on the field with [`Ui::set_context_menu`] goes first.

use super::{NodeId, Ui};
use crate::event::{Action, Key, Modifiers};
use crate::icon::IconId;
use crate::widgets::{Label, Menu, MenuItem};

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

/// Ids of the items of a text field's menu (high, so they never meet an app's own ids).
pub mod edit_item {
    /// Cut (Ctrl+X).
    pub const CUT: u32 = u32::MAX - 4;
    /// Copy (Ctrl+C).
    pub const COPY: u32 = u32::MAX - 3;
    /// Paste (Ctrl+V), "Paste from <device>" for another device's entry.
    pub const PASTE: u32 = u32::MAX - 2;
    /// The line about another device's entry (not a command).
    pub const ABOUT: u32 = u32::MAX - 1;
    /// Select all (Ctrl+A).
    pub const ALL: u32 = u32::MAX;
}

/// The line under "Paste from …": what came, how large, how long ago (`tr` resolves the age).
pub fn about_entry(from: &PasteFrom, tr: &ultar_i18n::Translator) -> Label {
    let (key, n) = if from.age_s < 60 {
        ("ui.edit.age.s", from.age_s)
    } else {
        ("ui.edit.age.min", from.age_s / 60)
    };
    let age = Label::key_count(key, "n", n.into())
        .resolve(tr)
        .into_owned();
    if from.image {
        let size = ultar_i18n::units::format_size(u64::from(from.size), tr);
        Label::key_with("ui.edit.about.picture", &[("size", &size), ("age", &age)])
    } else {
        Label::Key {
            key: "ui.edit.about.text".into(),
            args: vec![
                (
                    "size".into(),
                    crate::widgets::LabelArg::Int(from.size.into()),
                ),
                ("age".into(), crate::widgets::LabelArg::Text(age)),
            ],
        }
    }
}

impl Ui {
    /// The clipboard holds another device's entry (`Some`) or not; text fields' menus follow.
    pub fn set_paste_from(&mut self, from: Option<PasteFrom>) {
        self.clipboard.from = from;
    }

    /// Another device's entry on the clipboard, as last set.
    pub fn paste_from(&self) -> Option<&PasteFrom> {
        self.clipboard.from.as_ref()
    }

    /// The menu of the text field `id` as it is now (selection, clipboard); `None` when `id`
    /// is not a text field.
    pub fn edit_menu(&self, id: NodeId) -> Option<Menu> {
        let field = self.text_field(id).ok()?;
        let ctrl = |k: &str| Label::shortcut(&self.tr, &format!("Ctrl+{k}"));
        let mut cut = MenuItem::new(edit_item::CUT, Label::key("ui.edit.cut")).shortcut(ctrl("X"));
        let mut copy =
            MenuItem::new(edit_item::COPY, Label::key("ui.edit.copy")).shortcut(ctrl("C"));
        if field.selected_text().is_none() {
            cut = cut.disabled();
            copy = copy.disabled();
        }
        let mut items = vec![cut, copy];
        match &self.clipboard.from {
            Some(from) => {
                let paste = Label::key_with("ui.edit.paste_from", &[("device", &from.device)]);
                let paste = MenuItem::new(edit_item::PASTE, paste);
                items.push(paste.icon(IconId::Clipboard).shortcut(ctrl("V")));
                let about = about_entry(from, &self.tr);
                items.push(MenuItem::new(edit_item::ABOUT, about).disabled());
            }
            None => {
                let paste = MenuItem::new(edit_item::PASTE, Label::key("ui.edit.paste"));
                items.push(paste.shortcut(ctrl("V")));
            }
        }
        let all = MenuItem::new(edit_item::ALL, Label::key("ui.edit.all"));
        items.push(all.shortcut(ctrl("A")).separated());
        Some(Menu::new(items))
    }

    /// Opens the menu of the text field `id` (no menu of its own); `false` when `id` is not
    /// one or the menu cannot open.
    pub(crate) fn open_edit_menu(
        &mut self,
        id: NodeId,
        pos: Option<crate::geom::Point>,
        out: &mut Vec<Action>,
    ) -> bool {
        let Some(menu) = self.edit_menu(id) else {
            return false;
        };
        self.set_focus(Some(id), self.input.focus_visible);
        let origin = pos.map_or(super::MenuOrigin::Below, super::MenuOrigin::At);
        if self.start_menu(id, origin, menu).is_err() {
            return false;
        }
        if let Some(state) = self.layers.menu.as_mut() {
            state.edit = true;
        }
        out.push(Action {
            node: id,
            kind: crate::event::ActionKind::Opened,
        });
        true
    }

    /// An item of a text field's menu was chosen: the same as its key.
    pub(crate) fn edit_chosen(&mut self, id: NodeId, item: u32, out: &mut Vec<Action>) {
        let letter = match item {
            edit_item::CUT => 'x',
            edit_item::COPY => 'c',
            edit_item::PASTE => 'v',
            edit_item::ALL => 'a',
            _ => return,
        };
        self.set_focus(Some(id), self.input.focus_visible);
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        self.field_key(id, Key::Char(letter), ctrl, out);
    }
}
