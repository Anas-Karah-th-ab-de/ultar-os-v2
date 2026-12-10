//! Reading the selection, the search and the name fields of the tree back into the state (moved unchanged out of `app.rs`).

use super::*;

impl App {
    /// The names the tree shows as selected: the marked tiles (grid) or the marked rows of
    /// the table (list), in the order shown.
    pub(super) fn selected_in_tree(&self) -> Vec<String> {
        if !self.built.item_nodes.is_empty() {
            return self
                .built
                .item_nodes
                .iter()
                .filter(|(n, _)| self.ui.is_item_selected(*n).unwrap_or(false))
                .map(|(_, name)| name.clone())
                .collect();
        }
        match self.built.items {
            Some(t) => self
                .ui
                .selected_rows(t)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|r| self.built.rows.get(r).cloned())
                .collect(),
            None => Vec::new(),
        }
    }

    /// `true` when the tree shows exactly the selection of the state (as sets; names the
    /// tree does not show, such as those hidden by a search, do not count). A difference
    /// that a rebuild cannot remove would otherwise rebuild the tree on every key.
    pub(super) fn tree_shows_selection(&self) -> bool {
        let shown: std::collections::BTreeSet<&String> = self
            .built
            .item_nodes
            .iter()
            .map(|(_, n)| n)
            .chain(self.built.rows.iter())
            .collect();
        let want: std::collections::BTreeSet<String> = self
            .state
            .selected
            .iter()
            .filter(|n| shown.contains(n))
            .cloned()
            .collect();
        let tree: std::collections::BTreeSet<String> =
            self.selected_in_tree().into_iter().collect();
        want == tree
    }

    /// The context menus of the items follow the selection, which changes without a new
    /// tree: what a menu offers is always what the selection allows now.
    pub(super) fn sync_menus(&mut self) {
        if self.mode != Mode::Window || self.built.menus_for == self.state.selected {
            return;
        }
        let menu = crate::view::item_menu(&self.state);
        let nodes = self.built.item_nodes.iter().map(|(n, _)| *n);
        // the table carries one menu for all its rows
        let table = self.built.item_nodes.is_empty().then_some(self.built.items);
        for node in nodes.chain(table.flatten()) {
            let _ = self.ui.set_context_menu(node, Some(menu.clone()));
        }
        self.built.menus_for = self.state.selected.clone();
    }

    pub(crate) fn read_selection(&mut self) {
        let names = self.selected_in_tree();
        update::select(&mut self.state, names);
    }

    /// "Save as": the name typed into the picker's field (kept, nothing is rebuilt).
    pub(super) fn pick_name(&mut self, field: ultar_ui::ui::NodeId) {
        let text = self.ui.text(field).unwrap_or_default().to_owned();
        if let Some(pick) = self.state.outside.pick.as_mut() {
            pick.name = text;
        }
    }

    pub(super) fn searched(&mut self, field: ultar_ui::ui::NodeId) -> Vec<Effect> {
        let text = self.ui.text(field).unwrap_or_default().to_owned();
        update::search(&mut self.state, &text)
    }

    /// A dialog with the one text field is open (a new name, or an archive's password).
    pub(super) fn asks_text(&self) -> bool {
        let dialog = &self.state.dialog;
        matches!(dialog, Some(Dialog::Rename(_) | Dialog::Password(_)))
    }

    pub(super) fn confirm_rename(&mut self) -> Vec<Effect> {
        let Some(field) = self.built.rename else {
            return Vec::new();
        };
        let text = self.ui.text(field).unwrap_or_default().to_owned();
        let effects = update::rename(&mut self.state, &text);
        if effects.is_empty() && self.state.dialog.is_some() {
            let _ = self
                .ui
                .set_error(field, Some(Label::key("files.error.bad_name")));
        }
        effects
    }
}
