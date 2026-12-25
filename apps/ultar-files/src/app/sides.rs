//! The second side of the window and the quick look by Space (see [`crate::panes`]).

use super::pages::shown_items;
use super::{list_trash, App};
use crate::action::{Command, Effect, Target};
use crate::fs::AreaId;
use crate::update;
use ultar_ui::event::{Action, ActionKind, Key};

impl App {
    /// Lists the folder of the other side again (its items are shown beside the front).
    pub(super) fn reload_other(&mut self) {
        let Some(d) = self.state.sides.other.as_mut() else {
            return;
        };
        let p = &mut d.pane;
        let listed = if p.folder.area == AreaId::Trash {
            list_trash(&self.fs)
        } else {
            let hidden = self.state.sides.over.hidden;
            let all = self.fs.list(&p.folder);
            all.map(|v| shown_items(v, hidden, &mut Vec::new()))
        };
        match listed {
            Ok(items) => {
                p.items = items;
                p.error = None;
            }
            Err(e) => {
                p.items.clear();
                p.error = Some(e);
            }
        }
        let names: std::collections::HashSet<&str> =
            p.items.iter().map(|i| i.entry.name.as_str()).collect();
        p.selected.retain(|n| names.contains(n.as_str()));
        p.search.hits = None;
        p.search.query.clear();
    }

    /// Undo (the toast's button).
    pub(super) fn undo(&mut self) -> Vec<Effect> {
        update::command(&mut self.state, Command::Undo)
    }

    /// A row of a table: in front it is opened (Enter, double click); on the other side it is
    /// chosen (that side comes to the front with it) or opened.
    pub(super) fn row_action(&mut self, target: &Target, kind: &ActionKind) -> Vec<Effect> {
        let row = match kind {
            ActionKind::Selected(row) | ActionKind::RowActivated(row) => Some(*row),
            // a double click: the row its first click chose
            _ => self.only_row().filter(|_| *target == Target::Items),
        };
        let Some(row) = row else {
            return Vec::new();
        };
        let open = !matches!(kind, ActionKind::Selected(_));
        let rows = match target {
            Target::OtherSide => &self.built.other_rows,
            _ if open => &self.built.rows,
            _ => return Vec::new(),
        };
        let Some(name) = rows.get(row).cloned() else {
            return Vec::new();
        };
        match target {
            Target::OtherSide => crate::panes::other_item(&mut self.state, &name, open),
            _ => update::open_item(&mut self.state, &name),
        }
    }

    /// The one marked row of the table in front.
    fn only_row(&self) -> Option<usize> {
        let rows = self.ui.selected_rows(self.built.items?).ok()?;
        match rows.as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }

    /// `true` when the actions came from a plain Space on the items (a look, not opening).
    pub(super) fn is_space_on_items(&self, actions: &[Action], key_input: bool) -> bool {
        let space = matches!(self.ui.last_key(), Some((Key::Space, m)) if !m.command() && !m.shift);
        key_input
            && space
            && self.state.dialog.is_none()
            && actions.iter().any(|a| {
                Some(a.node) == self.built.items
                    || matches!(self.built.targets.get(&a.node), Some(Target::Item(_)))
            })
    }

    /// Space on an item: it is selected and looked at; the actions of the item are not run
    /// (they would open it).
    pub(super) fn space_glance(&mut self, actions: Vec<Action>) -> Vec<Effect> {
        for a in &actions {
            match (self.built.targets.get(&a.node), &a.kind) {
                (Some(Target::Item(name)), ActionKind::Activated) => {
                    self.state.selected = vec![name.clone()];
                }
                (_, ActionKind::SelectionChanged | ActionKind::Selected(_))
                    if Some(a.node) == self.built.items =>
                {
                    self.read_selection()
                }
                _ => {}
            }
        }
        update::command(&mut self.state, Command::Glance)
    }
}
