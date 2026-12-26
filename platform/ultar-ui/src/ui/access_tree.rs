//! Building the accessibility tree: one node per announced widget, plus nodes for the parts
//! a screen reader must reach one by one (radio options, tabs, open select options, the
//! button of a search or password field, table headers and rows, tree items, toasts).

use super::access::{CELL_PARTS, MENU_LEVEL_PARTS, MENU_PARTS, TOAST_PARTS};
use super::access_describe::{describe_widget, tone_of};
use super::{A11yNode, A11yState, NodeId, Role, Ui};
use crate::geom::Rect;
use crate::widgets::{Label, Table, TableCursor, TablePart, ToastPart, Widget, MAX_TABLE_COLUMNS};

impl Ui {
    /// The nearest ancestor that has an accessibility node of its own.
    fn announced_parent(&self, id: NodeId) -> Option<NodeId> {
        let mut current = self.parent(id);
        while let Some(node) = current {
            if self.widget(node).and_then(describe_widget).is_some() {
                return Some(node);
            }
            current = self.parent(node);
        }
        None
    }

    /// The accessibility node of one UI node; `None` for pure layout containers and
    /// unnamed (decorative) icons.
    pub fn a11y_node(&self, id: NodeId) -> Option<A11yNode> {
        let node = self.slot(id)?;
        let (role, name, value) = describe_widget(&node.widget)?;
        let visual = self.visual(id);
        let mut out = A11yNode::new(id, role, self.rect(id)?);
        out.name = self.layers.names.get(&id).cloned().or(name);
        out.value = value;
        out.error = node.error.clone();
        out.description = node.tooltip.clone().or_else(|| tone_of(&node.widget));
        out.focusable = self.interactive(id) && !visual.disabled;
        out.parent = self.announced_parent(id);
        out.labelled_by = self
            .parent(id)
            .filter(|p| matches!(self.widget(*p), Some(w) if w.hosts_one_child()));
        out.state = A11yState {
            disabled: visual.disabled,
            focused: self.input.focus == Some(id),
            pressed: visual.pressed
                || matches!(&node.widget, Widget::Button(b) if b.toggled == Some(true)),
            busy: node.loading || matches!(&node.widget, Widget::Progress(p) if p.value.is_none()),
            invalid: node.error.is_some(),
            checked: match &node.widget {
                Widget::Switch(w) => Some(w.on),
                Widget::Checkbox(w) => Some(w.checked),
                Widget::Brick(w) => w.checked(),
                _ => None,
            },
            mixed: matches!(&node.widget, Widget::Checkbox(w) if w.mixed),
            expanded: if matches!(node.widget, Widget::Select(_)) {
                Some(self.is_open(id))
            } else {
                self.drop_down_owner(id).then_some(true)
            },
            selected: match &node.widget {
                Widget::ListItem(w) => Some(w.selected),
                Widget::Button(w) => match w.variant {
                    crate::widgets::ButtonVariant::Tab(shown) => Some(shown),
                    _ => None,
                },
                _ => None,
            },
            level: None,
        };
        if let Widget::Slider(w) = &node.widget {
            out.range = Some((w.min, w.max, w.step));
        }
        if let (Some(list), Widget::ListItem(_)) = (self.parent(id), &node.widget) {
            let count = self.children(list).len();
            let at = self.children(list).iter().position(|c| *c == id);
            out.position = at.map(|a| (a + 1, count));
        }
        Some(out)
    }

    /// A part node of `owner` (its state follows the owner's disabled state).
    fn part(&self, owner: &A11yNode, part: usize, role: Role, rect: Rect) -> A11yNode {
        let mut node = A11yNode::new(owner.id, role, rect);
        node.part = Some(part);
        node.parent = Some(owner.id);
        node.state.disabled = owner.state.disabled;
        node
    }

    /// The parts of a widget that are announced one by one.
    fn parts_of(&self, owner: &A11yNode, out: &mut Vec<A11yNode>) {
        let id = owner.id;
        let (Some(rect), Some(widget)) = (self.rect(id), self.widget(id)) else {
            return;
        };
        // While a menu is open its highlighted command is where the keyboard is.
        let focused = owner.state.focused && self.layers.menu.is_none();
        let direction = self.env.direction;
        match widget {
            Widget::RadioGroup(group) => {
                let count = group.options.len();
                for (i, option) in group.options.iter().enumerate() {
                    let row = group.row(rect, i, self.mode, direction);
                    let mut node = self.part(owner, i, Role::Radio, row);
                    node.name = Some(option.clone());
                    node.state.disabled = group.is_unavailable(i);
                    // all that stands on a card is said: what a choice does belongs to choosing
                    node.value = group.badge_of(i).map(|badge| badge.label.clone());
                    node.description = group.second_line(i).cloned();
                    node.state.checked = Some(group.selected == Some(i));
                    node.state.focused = focused && group.current() == i;
                    node.position = Some((i + 1, count));
                    out.push(node);
                }
            }
            Widget::Arrangement(canvas) => self.arrangement_parts(owner, canvas, focused, out),
            Widget::Tabs(tabs) => {
                let count = tabs.tabs.len();
                for (i, label) in tabs.tabs.iter().enumerate() {
                    let mut node = self.part(owner, i, Role::Tab, tabs.tab(rect, i, direction));
                    node.name = Some(label.clone());
                    node.state.selected = Some(tabs.selected == i);
                    node.state.focused = focused && tabs.selected == i;
                    node.position = Some((i + 1, count));
                    out.push(node);
                }
            }
            Widget::Select(_) => self.option_parts(owner, out),
            Widget::TextField(field) => {
                if let (Some(part), Some(button)) = (
                    field.end_button(),
                    field.end_button_rect(field.field(rect, self.mode), direction),
                ) {
                    let mut node = self.part(owner, part, Role::Button, button);
                    node.name = Some(match (part, &field.end_action) {
                        (2, Some((_, name))) => name.clone(),
                        (0, _) => Label::key("ui.search.clear"),
                        _ => Label::key("ui.password.show"),
                    });
                    node.state.pressed = field.is_revealed();
                    // The show-password button is a Tab stop of its own (Space shows).
                    node.focusable = field.is_password();
                    node.state.focused = owner.state.focused && field.eye_focused;
                    out.push(node);
                }
            }
            Widget::Table(_) => self.table_parts(owner, rect, out),
            Widget::Tree(_) => self.tree_parts(owner, rect, out),
            Widget::PixelArea(picture) => self.picture_parts(owner, rect, picture, out),
            _ => {}
        }
    }

    /// The lines of text an application drew into a picture: a cell of a grid says its
    /// address as well, the line with the caret has the focus while the picture has it.
    fn picture_parts(
        &self,
        owner: &A11yNode,
        rect: Rect,
        picture: &crate::widgets::PixelArea,
        out: &mut Vec<A11yNode>,
    ) {
        let Some(text) = &picture.text else {
            return;
        };
        let count = text.lines.len();
        for (i, line) in text.lines.iter().enumerate() {
            let at = line.rect.offset(rect.x, rect.y);
            let cell = !line.note.is_empty();
            let role = if cell { Role::Cell } else { Role::Text };
            let mut node = self.part(owner, i, role, at);
            node.name = Some(Label::data(&line.text));
            node.description = cell.then(|| Label::data(&line.note));
            node.state.focused =
                owner.state.focused && text.caret.is_some_and(|(at, _, _)| at == i);
            node.position = Some((i + 1, count));
            out.push(node);
        }
    }

    /// The items of an arrangement canvas, announced as radio options.
    fn arrangement_parts(
        &self,
        owner: &A11yNode,
        canvas: &crate::widgets::Arrangement,
        focused: bool,
        out: &mut Vec<A11yNode>,
    ) {
        let (Some(rect), count) = (self.rect(owner.id), canvas.items.len()) else {
            return;
        };
        for (i, item) in canvas.items.iter().enumerate() {
            let at = canvas.item_rect(rect, i).unwrap_or_default();
            let mut node = self.part(owner, i, Role::Radio, at);
            node.name = Some(item.name.clone());
            node.state.checked = Some(canvas.selected == Some(i));
            node.state.focused = focused && canvas.current() == i;
            node.position = Some((i + 1, count));
            out.push(node);
        }
    }

    /// The options of an open select; the highlighted one has the focus.
    fn option_parts(&self, owner: &A11yNode, out: &mut Vec<A11yNode>) {
        let (Some(popup), Some((_, view))) = (self.input.popup, self.popup_view()) else {
            return;
        };
        let Some(select) = self
            .select(owner.id)
            .ok()
            .filter(|_| popup.select == owner.id)
        else {
            return;
        };
        let count = select.options.len();
        for (i, option) in select.options.iter().enumerate() {
            let rect = view.row(i).unwrap_or_default();
            let mut node = self.part(owner, i, Role::Option, rect);
            node.name = Some(option.clone());
            node.state.disabled = select.is_unavailable(i);
            node.description = select.reason(i).cloned();
            node.state.selected = Some(select.selected == i);
            node.state.focused = popup.highlight == i;
            node.position = Some((i + 1, count));
            out.push(node);
        }
    }

    /// The rows of a table that get nodes: those within one view height of what is shown
    /// (a screen reader moves through them; the position "n of m" tells the full count),
    /// and the selected row wherever it is. A table of 100 000 rows costs only its window.
    fn rows_near_view(&self, id: NodeId, table: &Table, rect: Rect) -> Vec<usize> {
        let count = table.rows.len();
        let row = Table::row_height(self.mode).max(1.0);
        let surface = Rect::new(0.0, 0.0, self.size().w, self.size().h);
        let view = self
            .clip_rect(id)
            .map_or(surface, |c| c.intersect(&surface));
        let margin = view.h.max(row);
        let first_y = rect.y + row; // below the header
        let top = ((view.y - margin - first_y) / row).floor().max(0.0) as usize;
        let bottom = ((view.bottom() + margin - first_y) / row).ceil().max(0.0) as usize;
        let mut rows: Vec<usize> = (top.min(count)..bottom.min(count)).collect();
        for extra in [table.selected, table.anchor].into_iter().flatten() {
            if extra < count && !rows.contains(&extra) {
                rows.push(extra);
            }
        }
        rows.sort_unstable();
        rows
    }

    fn table_parts(&self, owner: &A11yNode, rect: Rect, out: &mut Vec<A11yNode>) {
        let Some(Widget::Table(table)) = self.widget(owner.id) else {
            return;
        };
        let header = table.band(rect, None, self.mode);
        for (c, label) in table.columns.iter().enumerate() {
            let cell = table.cell(header, c, self.env.direction);
            let mut node = self.part(
                owner,
                TablePart::Header(c).encode(),
                Role::ColumnHeader,
                cell,
            );
            node.name = Some(label.clone());
            node.value = table.sort.filter(|(s, _)| *s == c).map(|(_, up)| {
                Label::key(if up {
                    "ui.state.ascending"
                } else {
                    "ui.state.descending"
                })
            });
            node.state.focused = owner.state.focused && table.cursor == TableCursor::Header(c);
            node.position = Some((c + 1, table.columns.len()));
            out.push(node);
        }
        self.check_part(owner, (table, None), header, out);
        let count = table.rows.len();
        let mut joiner = self.tr.t("ui.a11y.joiner").into_owned();
        joiner.push(' ');
        for r in self.rows_near_view(owner.id, table, rect) {
            let Some(cells) = table.rows.get(r) else {
                continue;
            };
            let band = table.band(rect, Some(r), self.mode);
            let mut node = self.part(owner, TablePart::Row(r).encode(), Role::TableRow, band);
            node.name = cells.first().cloned();
            // Every further cell is spoken with the row, in column order.
            let rest: Vec<String> = cells
                .iter()
                .skip(1)
                .map(|c| c.resolve(&self.tr).into_owned())
                .collect();
            node.value = (!rest.is_empty()).then(|| Label::data(&rest.join(&joiner)));
            node.state.selected = Some(table.is_selected(r));
            node.state.focused = owner.state.focused
                && table.cursor == TableCursor::Rows
                && table.selected == Some(r);
            node.position = Some((r + 1, count));
            out.push(node);
            self.check_part(owner, (table, Some(r)), band, out);
            self.cell_parts(owner, (table, r), band, out);
        }
    }

    /// The checkbox at the start of row `row` (named by its first cell) or of the header.
    fn check_part(
        &self,
        owner: &A11yNode,
        (table, row): (&Table, Option<usize>),
        band: Rect,
        out: &mut Vec<A11yNode>,
    ) {
        let Some(rect) = table.check(band, self.env.direction) else {
            return;
        };
        let part = row.map_or(TablePart::All, TablePart::Check);
        let mut node = self.part(owner, part.encode(), Role::Checkbox, rect);
        let (on, some) = row.map_or(table.all_marked(), |r| (table.is_selected(r), false));
        node.state.checked = Some(on);
        node.state.mixed = some;
        let first = row.and_then(|r| table.rows.get(r)?.first().cloned());
        node.name = Some(first.unwrap_or(Label::key("ui.edit.all")));
        out.push(node);
    }

    /// The cells of row `r`: one node each, named by its column header (`labelled_by`).
    fn cell_parts(
        &self,
        owner: &A11yNode,
        (table, r): (&Table, usize),
        band: Rect,
        out: &mut Vec<A11yNode>,
    ) {
        let Some(cells) = table.rows.get(r) else {
            return;
        };
        let columns = table.columns.len();
        for (c, cell) in cells.iter().enumerate().take(columns) {
            let rect = table.cell(band, c, self.env.direction);
            let mut node = self.part(
                owner,
                CELL_PARTS + r * MAX_TABLE_COLUMNS + c,
                Role::Cell,
                rect,
            );
            node.parent = Some(owner.id);
            node.name = Some(cell.clone());
            node.labelled_by = Some(owner.id);
            node.labelled_by_part = Some(TablePart::Header(c).encode());
            node.position = Some((c + 1, columns));
            out.push(node);
        }
    }

    fn tree_parts(&self, owner: &A11yNode, rect: Rect, out: &mut Vec<A11yNode>) {
        let Some(Widget::Tree(tree)) = self.widget(owner.id) else {
            return;
        };
        for (slot, index) in tree.visible().into_iter().enumerate() {
            let Some(item) = tree.items.get(index) else {
                continue;
            };
            let mut node = self.part(
                owner,
                index,
                Role::TreeItem,
                tree.row(rect, slot, self.mode),
            );
            node.name = Some(item.label.clone());
            node.state.level = Some(usize::from(item.depth) + 1);
            node.state.expanded = tree.has_children(index).then_some(item.expanded);
            node.state.selected = Some(tree.selected == Some(index));
            node.state.focused = owner.state.focused && tree.selected == Some(index);
            node.position = tree.position(index);
            out.push(node);
        }
    }

    /// The nodes of the open menu: one per level and one per command of each level. They
    /// carry the id of the menu's owner; the highlighted command is the focused one.
    fn menu_nodes(&self) -> Vec<A11yNode> {
        let Some(state) = self.layers.menu.as_ref() else {
            return Vec::new();
        };
        let mut nodes = Vec::new();
        for (depth, panel) in state.panels.iter().enumerate() {
            let Some(level) = state.menu.level(&state.path[..depth.min(state.path.len())]) else {
                continue;
            };
            let base = MENU_PARTS + depth * MENU_LEVEL_PARTS;
            let mut menu = A11yNode::new(state.owner, Role::Menu, panel.rect);
            menu.part = Some(base);
            menu.parent = Some(state.owner);
            nodes.push(menu);
            let deepest = depth == state.path.len();
            let count = level.items.len();
            for (index, item) in level.items.iter().enumerate() {
                let Some(row) = panel.row(index) else {
                    continue;
                };
                let mut node = A11yNode::new(state.owner, Role::MenuItem, row);
                node.part = Some(base + 1 + index);
                node.parent = Some(state.owner);
                node.name = Some(item.label.clone());
                node.value = item.shortcut.clone();
                node.focusable = !item.disabled;
                node.state.disabled = item.disabled;
                node.state.focused = deepest && state.highlight == Some(index);
                node.state.checked = item.checked;
                let open = state.path.get(depth) == Some(&index);
                node.state.expanded = item.submenu.as_ref().map(|_| open);
                node.position = Some((index + 1, count));
                if !item.row.is_empty() {
                    // a row of buttons: a named group, each button a command of its own
                    node.role = Role::Group;
                    node.focusable = false;
                    node.state.focused = false;
                }
                nodes.push(node);
                let lit = deepest && state.highlight == Some(index);
                self.menu_row_nodes(state, (panel, base, index), item, lit, &mut nodes);
            }
        }
        nodes
    }

    /// The buttons of the row of item `index` ([`crate::widgets::MenuItem::row`]): after
    /// the items of the level, `MAX_MENU_ITEMS + 1 + index * MAX_ROW_PARTS + button`.
    fn menu_row_nodes(
        &self,
        state: &super::layers::MenuState,
        (panel, base, index): (&crate::widgets::MenuPanel, usize, usize),
        item: &crate::widgets::MenuItem,
        lit: bool,
        nodes: &mut Vec<A11yNode>,
    ) {
        use crate::widgets::{MAX_MENU_ITEMS, MAX_ROW_PARTS};
        let direction = self.env.direction;
        for (part, button) in item.row.iter().enumerate() {
            let Some(rect) = panel.part_rect(index, part, direction) else {
                continue;
            };
            let mut node = A11yNode::new(state.owner, Role::MenuItem, rect);
            node.part = Some(base + 1 + MAX_MENU_ITEMS + index * MAX_ROW_PARTS + part);
            node.parent = Some(state.owner);
            node.name = Some(button.label.clone());
            let off = button.disabled || item.disabled;
            node.focusable = !off;
            node.state.disabled = off;
            node.state.focused = lit && state.part == Some(part);
            node.position = Some((part + 1, item.row.len()));
            nodes.push(node);
        }
    }

    /// The visible toasts, as polite status messages.
    /// Each toast: a status node with its message and tone, then its action and close
    /// buttons (see [`TOAST_PARTS`]) so a screen reader reaches them.
    fn toast_nodes(&mut self) -> Vec<A11yNode> {
        let root = self.root();
        let views = self.toast_views();
        let focus = self.layers.toast_input.focus;
        let mut nodes = Vec::with_capacity(3 * views.len());
        for (i, view) in views {
            let Some(shown) = self.layers.toasts.get(i) else {
                continue;
            };
            let mut node = A11yNode::new(root, Role::Status, view.rect);
            node.part = Some(TOAST_PARTS + 3 * i);
            node.name = Some(shown.toast.message.clone());
            node.description = shown.toast.tone.name_key().map(Label::key);
            nodes.push(node);
            let buttons = [
                (view.action, shown.toast.action.clone()),
                (Some(view.close), Some(Label::key("ui.toast.close"))),
            ];
            for (k, (rect, name)) in buttons.into_iter().enumerate() {
                if let (Some(rect), Some(name)) = (rect, name) {
                    let mut button = A11yNode::new(root, Role::Button, rect);
                    button.part = Some(TOAST_PARTS + 3 * i + 1 + k);
                    button.name = Some(name);
                    let part = [ToastPart::Action, ToastPart::Close][k];
                    button.state.focused = focus == Some((shown.toast.id, part));
                    button.focusable = shown.toast.action.is_some();
                    nodes.push(button);
                }
            }
        }
        nodes
    }

    /// All accessibility nodes in logical (reading) order: the tree (only the topmost
    /// dialog while one is open – nothing behind it can be reached) with the parts after
    /// their widget, then the open menu, then toasts.
    pub fn a11y_tree(&mut self) -> Vec<A11yNode> {
        self.layout();
        let mut nodes = Vec::with_capacity(self.reachable().len());
        for id in self.reachable() {
            if let Some(mut node) = self.a11y_node(*id) {
                if matches!(self.widget(*id), Some(Widget::TextField(f)) if f.eye_focused) {
                    // The keyboard is on the show-password button, not on the text.
                    let mut parts = Vec::new();
                    self.parts_of(&node, &mut parts);
                    node.state.focused = false;
                    nodes.push(node);
                    nodes.extend(parts);
                    continue;
                }
                let mut parts = Vec::new();
                self.parts_of(&node, &mut parts);
                nodes.push(node);
                nodes.extend(parts);
            }
        }
        nodes.extend(self.menu_nodes());
        nodes.extend(self.toast_nodes());
        nodes
    }
}
