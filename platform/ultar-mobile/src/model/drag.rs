//! Moving an app by dragging it (OFFEN-PLAN 11.15): an app of the grid, the favourites row or
//! an open folder is dragged with the finger and dropped
//!
//! * on another app of the grid: it takes that place (the others move up or down one place);
//! * on a folder: it goes into the folder (at its end);
//! * on an app of the favourites row: it takes that place in the row (an app from the grid
//!   only while the row has room);
//! * on the free part of the favourites row: it becomes the last favourite (while there is
//!   room);
//! * on another app of the same open folder: it takes that place in the folder.
//!
//! Anything else changes nothing. The menu of the long press does the same steps one by one
//! (`super::home::menu`).

use super::home::{Entry, MAX_DOCK, MAX_IN_FOLDER};
use super::Mobile;

/// Where a dragged app was dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropOn {
    /// The cell of this app (grid, favourites row or open folder).
    App(String),
    /// The cell of this folder.
    Folder(u32),
    /// The free part of the favourites row.
    Dock,
}

/// Moves the element at `from` to `to` (it ends at index `to`; the others close up).
fn move_to<T>(list: &mut Vec<T>, from: usize, to: usize) {
    if from < list.len() {
        let item = list.remove(from);
        list.insert(to.min(list.len()), item);
    }
}

impl Mobile {
    /// `app` was dragged and dropped `on` something; `true` when the arrangement changed.
    pub fn drop_app(&mut self, app: &str, on: &DropOn) -> bool {
        if self.app(app).is_none() {
            return false;
        }
        let changed = match on {
            DropOn::App(other) if other == app => false,
            DropOn::App(other) if self.launcher.dock.iter().any(|d| d == other) => {
                self.onto_dock(app, Some(other))
            }
            DropOn::App(other) => match self.launcher.layout.folder_of(other) {
                Some(id) => self.within_folder(app, other, id),
                None => self.onto_grid(app, other),
            },
            DropOn::Folder(id) => {
                let l = &mut self.launcher;
                let room = l.layout.folder(*id).is_some_and(|f| {
                    f.apps.len() < MAX_IN_FOLDER && !f.apps.iter().any(|a| a == app)
                });
                if room {
                    l.dock.retain(|d| d != app);
                    l.layout.into_folder(app, *id)
                } else {
                    false
                }
            }
            DropOn::Dock => self.onto_dock(app, None),
        };
        if changed {
            self.launcher.dirty = true;
        }
        changed
    }

    /// `app` takes the place of `other` on the grid (out of the favourites row or a folder).
    fn onto_grid(&mut self, app: &str, other: &str) -> bool {
        let l = &mut self.launcher;
        l.dock.retain(|d| d != app);
        if l.layout.folder_of(app).is_some() {
            l.layout.take_out(app);
            l.layout.drop_empty();
        }
        l.layout.settle(&l.apps, &l.dock);
        let order = &mut l.layout.order;
        let at = |o: &[Entry], id: &str| o.iter().position(|e| e == &Entry::App(id.into()));
        match (at(order, app), at(order, other)) {
            (Some(from), Some(to)) => {
                move_to(order, from, to);
                true
            }
            _ => false,
        }
    }

    /// `app` into the favourites row: at the place of `other`, or at its end.
    fn onto_dock(&mut self, app: &str, other: Option<&str>) -> bool {
        let l = &mut self.launcher;
        let from = l.dock.iter().position(|d| d == app);
        if from.is_none() && l.dock.len() >= MAX_DOCK {
            return false;
        }
        let to = other.and_then(|o| l.dock.iter().position(|d| d == o));
        match from {
            Some(from) => {
                let to = to.unwrap_or(l.dock.len() - 1);
                if from == to {
                    return false;
                }
                move_to(&mut l.dock, from, to);
            }
            None => {
                l.layout.take_out(app);
                l.layout.drop_empty();
                let to = to.unwrap_or(l.dock.len());
                l.dock.insert(to.min(l.dock.len()), app.to_owned());
            }
        }
        true
    }

    /// `app` takes the place of `other` in folder `id` (both in it).
    fn within_folder(&mut self, app: &str, other: &str, id: u32) -> bool {
        let Some(f) = self.launcher.layout.folder_mut(id) else {
            return false;
        };
        let from = f.apps.iter().position(|a| a == app);
        let to = f.apps.iter().position(|a| a == other);
        match (from, to) {
            (Some(from), Some(to)) => {
                move_to(&mut f.apps, from, to);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::home::{menu, Item};

    fn unlocked() -> Mobile {
        let mut m = Mobile::default();
        m.unlocked();
        m
    }

    fn grid(m: &Mobile) -> Vec<String> {
        m.grid_items()
            .iter()
            .map(|i| match i {
                Item::App(a) => a.id.trim_start_matches("org.ultar.").to_owned(),
                Item::Folder(f) => format!("folder{}", f.id),
            })
            .collect()
    }

    fn app(n: &str) -> String {
        format!("org.ultar.{n}")
    }

    #[test]
    fn dropped_on_an_app_it_takes_that_place_both_ways() {
        let mut m = unlocked();
        let before = grid(&m);
        let (first, third) = (app(&before[0]), app(&before[2]));
        assert!(m.drop_app(&first, &DropOn::App(third.clone())));
        let after = grid(&m);
        assert_eq!(after[2], before[0], "{after:?}");
        assert_eq!(after[..2], before[1..3]);
        assert!(m.launcher.dirty);
        // and back to the front
        assert!(m.drop_app(&first, &DropOn::App(app(&before[1]))));
        assert_eq!(grid(&m)[..3], before[..3]);
        assert!(
            !m.drop_app(&first, &DropOn::App(first.clone())),
            "on itself"
        );
        assert!(
            !m.drop_app("org.ultar.none", &DropOn::App(first)),
            "unknown app"
        );
    }

    #[test]
    fn into_a_folder_and_from_the_folder_onto_the_grid() {
        let mut m = unlocked();
        let g = grid(&m);
        let (a, b, c) = (app(&g[0]), app(&g[1]), app(&g[3]));
        assert!(m.app_menu(&a, menu::NEW_FOLDER));
        let id = m.launcher.layout.folders[0].id;
        assert!(m.drop_app(&b, &DropOn::Folder(id)));
        assert_eq!(
            m.launcher.layout.folder(id).unwrap().apps,
            vec![a.clone(), b.clone()]
        );
        assert!(!m.drop_app(&b, &DropOn::Folder(id)), "already inside");
        // inside the folder: b before a
        assert!(m.drop_app(&b, &DropOn::App(a.clone())));
        assert_eq!(
            m.launcher.layout.folder(id).unwrap().apps,
            vec![b.clone(), a.clone()]
        );
        // out onto the grid at c's place
        assert!(m.drop_app(&b, &DropOn::App(c.clone())));
        assert_eq!(m.launcher.layout.folder_of(&b), None);
        let g = grid(&m);
        let at = |n: &str| g.iter().position(|x| app(x) == n);
        assert_eq!(at(&b).unwrap() + 1, at(&c).unwrap(), "{g:?}");
        // the last app out: the folder goes
        assert!(m.drop_app(&a, &DropOn::App(c)));
        assert!(m.launcher.layout.folders.is_empty());
    }

    #[test]
    fn the_favourites_row_takes_apps_while_it_has_room_and_reorders() {
        let mut m = unlocked();
        let dock = m.launcher.dock.clone();
        assert_eq!(dock.len(), MAX_DOCK, "the standard row is full");
        let g = grid(&m);
        let a = app(&g[0]);
        assert!(!m.drop_app(&a, &DropOn::Dock), "full");
        assert!(!m.drop_app(&a, &DropOn::App(dock[0].clone())), "full");
        // reorder inside the row
        assert!(m.drop_app(&dock[0], &DropOn::App(dock[2].clone())));
        assert_eq!(m.launcher.dock[2], dock[0]);
        assert!(m.drop_app(&dock[1], &DropOn::Dock));
        assert_eq!(m.launcher.dock.last(), Some(&dock[1]));
        // out of the row onto the grid, then a grid app into the free place
        let out = m.launcher.dock[0].clone();
        assert!(m.drop_app(&out, &DropOn::App(a.clone())));
        assert!(!m.launcher.dock.contains(&out));
        assert!(grid(&m).iter().any(|x| app(x) == out));
        let first = m.launcher.dock[0].clone();
        assert!(m.drop_app(&a, &DropOn::App(first.clone())));
        assert_eq!(m.launcher.dock[0], a);
        assert_eq!(m.launcher.dock[1], first);
        assert!(!grid(&m).iter().any(|x| app(x) == a));
    }

    #[test]
    fn move_to_keeps_every_element() {
        let mut v = vec![1, 2, 3, 4];
        move_to(&mut v, 0, 2);
        assert_eq!(v, vec![2, 3, 1, 4]);
        move_to(&mut v, 3, 0);
        assert_eq!(v, vec![4, 2, 3, 1]);
        move_to(&mut v, 9, 0);
        assert_eq!(v, vec![4, 2, 3, 1]);
    }
}
