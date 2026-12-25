//! An open menu and the selected icon name what they are for by its place in a list: a drive, an
//! app of the bar, an icon of the desktop. Those lists change by themselves – a stick is pulled
//! out, an app ends, a download lands on the desktop –, and "Eject", "Quit" and "Move to trash"
//! must still mean what the menu was opened for.

use super::Shell;
use crate::model::places::DeskItem;
use crate::model::Open;

impl Shell {
    /// Changes the state by `change`. An open menu and the selected icon follow the drive, the
    /// app or the file they stand for to its new place; a menu whose thing is gone closes.
    pub fn following<R>(&mut self, change: impl FnOnce(&mut Shell) -> R) -> R {
        let (open, selected) = (self.d.open, self.d.places.selected);
        let (menu, icon) = (self.menu_name(open), selected.map(|i| self.icon_name(i)));
        let out = change(self);
        if self.d.open == open && self.menu_name(open) != menu {
            self.d.open = menu
                .and_then(|name| self.menu_of(open, &name))
                .unwrap_or(Open::None);
            if let Some(anchor) = self.anchor.as_mut().filter(|a| a.0 == open) {
                anchor.0 = self.d.open;
            }
        }
        if let (Some(item), Some(name)) = (selected, icon) {
            if self.d.places.selected == selected && self.icon_name(item) != name {
                self.d.places.selected = name.and_then(|name| self.icon_of(item, &name));
            }
        }
        out
    }

    /// What `open` is the menu of, by a name that stays when the list changes (`None`: of nothing
    /// that has a place in a list).
    fn menu_name(&self, open: Open) -> Option<String> {
        match open {
            Open::TileMenu(i) => self.d.bar_apps().get(i).map(|t| t.app.id.clone()),
            Open::DriveMenu(i) => self.icon_name(DeskItem::Drive(i)),
            Open::ItemMenu(item, ..) => self.icon_name(item),
            _ => None,
        }
    }

    /// The menu like `open` of what is called `name`.
    fn menu_of(&self, open: Open, name: &str) -> Option<Open> {
        match open {
            Open::TileMenu(_) => {
                let tiles = self.d.bar_apps();
                let at = tiles.iter().position(|t| t.app.id == name);
                at.map(Open::TileMenu)
            }
            Open::DriveMenu(i) => match self.icon_of(DeskItem::Drive(i), name)? {
                DeskItem::Drive(i) => Some(Open::DriveMenu(i)),
                _ => None,
            },
            Open::ItemMenu(item, x, y) => {
                let item = self.icon_of(item, name)?;
                Some(Open::ItemMenu(item, x, y))
            }
            _ => None,
        }
    }

    fn icon_name(&self, item: DeskItem) -> Option<String> {
        let places = &self.d.places;
        match item {
            DeskItem::Home => None,
            DeskItem::Drive(i) => {
                let drives = self.d.svc.drives.as_ref()?;
                drives.get(i).map(|d| d.id.clone())
            }
            DeskItem::Shortcut(i) => places.shortcuts.get(i).map(|c| c.app.clone()),
            DeskItem::File(i) => places.files.get(i).map(|f| f.name.clone()),
        }
    }

    /// The icon of the same kind as `item` that is called `name`.
    fn icon_of(&self, item: DeskItem, name: &str) -> Option<DeskItem> {
        let places = &self.d.places;
        match item {
            DeskItem::Home => Some(item),
            DeskItem::Drive(_) => {
                let at = self.d.svc.drives.iter().flatten();
                at.map(|d| &d.id)
                    .position(|id| id == name)
                    .map(DeskItem::Drive)
            }
            DeskItem::Shortcut(_) => {
                let at = places.shortcuts.iter().position(|c| c.app == name);
                at.map(DeskItem::Shortcut)
            }
            DeskItem::File(_) => {
                let at = places.files.iter().position(|f| f.name == name);
                at.map(DeskItem::File)
            }
        }
    }
}

#[cfg(test)]
#[path = "follow_tests.rs"]
mod tests;
