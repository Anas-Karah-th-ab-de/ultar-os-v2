//! Reading the selection, the search and the name fields of the tree back into the state (moved unchanged out of `app.rs`).

use super::*;
use ultar_ui::geom::Point;

/// A choice in a dialog that is built again when it changes: it keeps the focus.
pub(super) fn keeps_focus(target: &Target) -> bool {
    use crate::packing::Field::{Format, Part};
    use Target::{ForeignFolder, ForeignInternet, ForeignLan, Pack};
    let sheet = matches!(target, ForeignInternet | ForeignLan | ForeignFolder(_));
    sheet || matches!(target, Pack(Format | Part))
}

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
        // (the click that opened a menu has chosen its item just now)
        if let Some(open) = self.ui.menu_owner() {
            let _ = self.ui.refresh_context_menu(open);
        }
    }

    /// The menu of the folder opened beside the items: it is about none of them.
    pub(super) fn unselect(&mut self) {
        for (node, _) in &self.built.item_nodes {
            let _ = self.ui.set_item_selected(*node, false);
        }
        if let Some(table) = self.built.items {
            let _ = self.ui.set_selected_rows(table, &[]);
        }
        self.read_selection();
    }

    /// "Send to ▸" asked for from the desktop: its targets open as a menu on the item, once
    /// there is one, and again after a new tree while it was open (`menu_open`).
    pub(super) fn show_offer(&mut self, menu_open: bool) -> Result<(), UiError> {
        match self.state.outside.offer {
            Offer::No => return Ok(()),
            Offer::Open if !menu_open => {
                self.state.outside.offer = Offer::No;
                return Ok(());
            }
            _ => {}
        }
        let targets = crate::view::send_entry(&self.state).and_then(|e| e.submenu);
        let of = |name: &String| self.built.node(&Target::Item(name.clone()));
        let node = self.state.selected.first().and_then(of);
        let (Some(menu), Some(node)) = (targets, node.or(self.built.items)) else {
            return Ok(());
        };
        self.ui.layout();
        let r = self.ui.rect(node).unwrap_or_default();
        let at = Point::new(r.x + r.w / 2.0, r.y + r.h.min(96.0) / 2.0);
        self.ui.open_context_menu(node, at, menu)?;
        self.state.outside.offer = Offer::Open;
        Ok(())
    }

    /// "Save as" starts in the name field, on a phone only after a tap (the keyboard would cover
    /// the folder).
    fn start_in_name(&mut self) {
        self.state.outside.naming = false;
        let wide = self.ui.size().w > ultar_ui::tokens::layout::COMPACT_MAX;
        if let Some(field) = self.built.node(&Target::PickName).filter(|_| wide) {
            let _ = self.ui.focus(field);
        }
    }

    /// "Show in folder": the selected item comes into view as soon as the window has its size (the
    /// tree is built once before that).
    pub(super) fn reveal_selected(&mut self) {
        let size = self.ui.size();
        if size.w <= 1.0 || size.h <= 1.0 {
            return;
        }
        if self.state.outside.naming {
            self.start_in_name();
        }
        if !self.state.outside.reveal {
            return;
        }
        self.state.outside.reveal = false;
        let selected = self.state.selected.first();
        let node = selected.and_then(|n| self.built.node(&Target::Item(n.clone())));
        if let Some(node) = node {
            let _ = self.ui.scroll_into_view(node);
        }
    }

    /// The person goes on: a "Send to ▸" menu that did not open yet does not come any more.
    /// The state before their actions ([`fingerprint`]).
    pub(super) fn goes_on(&mut self, actions: &[Action]) -> String {
        if !actions.is_empty() {
            self.state.outside.offer = Offer::No;
        }
        // a notice that ends changes nothing on the page: it is not built anew for it, which would
        // close a menu the person just opened
        let ended = |a: &Action| matches!(a.kind, ActionKind::ToastClosed(_));
        if actions.iter().any(ended) {
            self.state.notice = None;
        }
        fingerprint(&self.state)
    }

    pub(crate) fn read_selection(&mut self) {
        let names = self.selected_in_tree();
        update::select(&mut self.state, names);
    }

    /// The text of the field `target` changed: the search runs, a name or a password is kept
    /// (nothing is rebuilt for it).
    pub(super) fn typed(&mut self, target: &Target, node: ultar_ui::ui::NodeId) -> Vec<Effect> {
        match target {
            Target::Search => return self.searched(node),
            Target::PickName => self.pick_name(node),
            Target::Pack(field) => {
                if let Some(Dialog::Pack(p)) = &mut self.state.dialog {
                    p.typed(*field, self.ui.text(node).unwrap_or_default());
                }
                let _ = self.ui.set_error(node, None);
            }
            _ => {}
        }
        Vec::new()
    }

    /// "Save as": the name typed into the picker's field.
    fn pick_name(&mut self, field: ultar_ui::ui::NodeId) {
        let text = self.ui.text(field).unwrap_or_default().to_owned();
        if let Some(pick) = self.state.outside.pick.as_mut() {
            pick.name = text;
        }
    }

    /// "Save as": a name that cannot be used (taken here, or not a name Files would make) is
    /// said below the field, beside the disabled "Save here"; an empty field says nothing.
    pub(super) fn pick_hint(&mut self) {
        let Some(field) = self.built.node(&Target::PickName) else {
            return;
        };
        let s = &self.state;
        let save =
            |p: &&crate::pick::Pick| p.purpose == ultar_bus::messages::filepick::Purpose::Save;
        let key = match s.outside.pick.as_ref().filter(save) {
            // a folder that cannot be shown says so itself
            _ if s.error.is_some() || s.in_trash() => None,
            Some(p) if !p.name.trim().is_empty() && crate::pick::target(s).is_none() => {
                let name = p.name.trim();
                if crate::fs::check_name(name).is_ok() && s.item(name).is_some() {
                    Some("files.error.exists")
                } else {
                    Some("files.error.bad_name")
                }
            }
            _ => None,
        };
        let error = key.map(Label::key);
        if self.ui.error(field) != error.as_ref() {
            let _ = self.ui.set_error(field, error);
        }
    }

    fn searched(&mut self, field: ultar_ui::ui::NodeId) -> Vec<Effect> {
        let text = self.ui.text(field).unwrap_or_default().to_owned();
        update::search(&mut self.state, &text)
    }

    /// A dialog with the one text field is open (a new name, or an archive's password).
    pub(super) fn asks_text(&self) -> bool {
        let dialog = &self.state.dialog;
        matches!(dialog, Some(Dialog::Rename(_) | Dialog::Password(..)))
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
