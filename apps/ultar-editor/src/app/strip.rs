//! The strip of tabs above the tool bar (board *EditorTabs*): a tab per document with its name,
//! a dot while it is unsaved, and a button that closes it; "New tab"; and – when the strip has
//! no room for all – "All tabs", the list of every document. The tab that is shown is always in
//! sight.

use super::*;
use ultar_ui::icon::IconId;
use ultar_ui::text::plain_name;
use ultar_ui::widgets::{BarEdge, Card, IconButton, Menu, MenuItem};

/// Longest name on a tab in characters.
const MAX_NAME: usize = 24;

/// The parts of the strip.
#[derive(Default)]
pub(super) struct StripNodes {
    /// Number of the tab, its name, its close button.
    tabs: Vec<(usize, NodeId, NodeId)>,
    new: Option<NodeId>,
    all: Option<NodeId>,
}

/// The tabs that have room: `widths` of all, the one that is `shown`, the `first` one shown
/// before, `gap` between two. The shown one is always among them.
fn in_sight(widths: &[f32], shown: usize, first: usize, (room, gap): (f32, f32)) -> (usize, usize) {
    let fits = |from: usize, to: usize| {
        let gaps = gap * (to - from).saturating_sub(1) as f32;
        widths[from..to].iter().sum::<f32>() + gaps <= room
    };
    let mut from = first.min(shown);
    while from < shown && !fits(from, shown + 1) {
        from += 1;
    }
    let mut to = shown + 1;
    while to < widths.len() && fits(from, to + 1) {
        to += 1;
    }
    while from > 0 && fits(from - 1, to) {
        from -= 1;
    }
    (from, to)
}

/// `name` no longer than a tab.
fn short(name: &str) -> String {
    if name.chars().count() <= MAX_NAME {
        return name.to_owned();
    }
    let cut: String = name.chars().take(MAX_NAME - 1).collect();
    format!("{cut}…")
}

impl Editor {
    /// A document's name as the window shows it (everything in it is seen), with a dot while it
    /// is unsaved.
    pub(super) fn marked(&self, name: Option<String>, dirty: bool) -> String {
        let name = match &name {
            Some(name) => plain_name(name),
            None => self.ui.translator().t("editor.untitled"),
        };
        let dot = if dirty { "• " } else { "" };
        format!("{dot}{name}")
    }

    /// The label of tab `i` and what a screen reader says for it.
    fn tab_label(&self, i: usize) -> (Label, Option<Label>) {
        let (name, dirty) = self.tab_state(i);
        let full = self.marked(name.clone(), false);
        let said = dirty.then(|| Label::key_with("editor.tab.unsaved", &[("name", &full)]));
        let shown = self.marked(Some(short(&full)), dirty);
        (Label::data(&shown), said)
    }

    /// The strip, first in the window.
    pub(super) fn build_strip(&mut self) -> Result<(), UiError> {
        let padding = Padding::all(Space::S8);
        // wrapping: every tab keeps its natural width while it is measured
        let flex = Flex::row()
            .wrap()
            .gap(Space::S4)
            .padding(padding)
            .cross(CrossAlign::Center);
        let root = self.ui.root();
        let card = Card::region(ColorRole::Raised, BarEdge::Bottom).flex(flex);
        let strip = self.ui.add(root, card)?;
        let mut chips = Vec::new();
        for i in 0..self.tabs().0 {
            chips.push(self.build_tab(strip, i)?);
        }
        let icon = |icon, key| IconButton::new(icon, Label::key(key));
        let new = self.ui.add(strip, icon(IconId::Plus, "editor.tab.new"))?;
        let all = self
            .ui
            .add(strip, icon(IconId::ChevronDown, "editor.tab.all"))?;
        self.nodes.strip.new = Some(new);
        self.ui.layout();
        let width = |id| self.ui.rect(id).map_or(0.0, |r| r.w);
        let widths: Vec<f32> = chips.iter().map(|id| width(*id)).collect();
        let gap = Space::S4.points();
        let ends = padding.inline_sum() + width(new) + gap;
        // the strip itself is as wide as all it holds until the tabs without room are gone
        let room = self.ui.size().w - ends;
        let shown = self.shelf.shown;
        if widths.iter().sum::<f32>() + gap * (widths.len() as f32 - 1.0) <= room {
            self.shelf.from = 0;
            return self.ui.remove(all);
        }
        let room = room - width(all) - gap;
        let (from, to) = in_sight(&widths, shown, self.shelf.from, (room, gap));
        self.shelf.from = from;
        for (i, chip) in chips.into_iter().enumerate() {
            if i < from || i >= to {
                self.ui.remove(chip)?;
            }
        }
        self.nodes.strip.tabs.retain(|t| (from..to).contains(&t.0));
        self.nodes.strip.all = Some(all);
        Ok(())
    }

    fn build_tab(&mut self, strip: NodeId, i: usize) -> Result<NodeId, UiError> {
        let shown = i == self.shelf.shown;
        let (label, said) = self.tab_label(i);
        let name = self.marked(self.tab_state(i).0, false);
        let ui = &mut self.ui;
        let chip = ui.add(strip, Card::chip(shown))?;
        let button = Button::new(label).variant(ButtonVariant::Tab(shown));
        let button = ui.add(chip, button)?;
        ui.set_accessible_name(button, said)?;
        let close = Label::key_with("editor.tab.close", &[("name", &name)]);
        let close = ui.add(chip, IconButton::new(IconId::Close, close))?;
        self.nodes.strip.tabs.push((i, button, close));
        Ok(chip)
    }

    /// The document's name or its "unsaved" changed: the title and its tab follow.
    pub(super) fn titled(&mut self) -> Result<(), UiError> {
        let title = self.title();
        self.out.push(Out::Title(title));
        let shown = self.shelf.shown;
        let node = self.nodes.strip.tabs.iter().find(|t| t.0 == shown);
        if let Some(&(_, button, _)) = node {
            let (label, said) = self.tab_label(shown);
            self.ui.set_label(button, label)?;
            self.ui.set_accessible_name(button, said)?;
        }
        Ok(())
    }

    /// The list of every document, below "All tabs".
    fn open_all(&mut self, anchor: NodeId) -> Result<(), UiError> {
        let (n, shown) = self.tabs();
        let item = |i: usize| {
            let (name, dirty) = self.tab_state(i);
            let label = Label::data(&self.marked(name, dirty));
            MenuItem::new(i as u32, label).checked(i == shown)
        };
        let menu = Menu::new((0..n).map(item).collect());
        self.ui.open_menu(anchor, menu)
    }

    /// A click in the strip; `false`: not one of its parts.
    pub(super) fn strip_action(&mut self, a: &Action) -> Result<bool, UiError> {
        let strip = &self.nodes.strip;
        let node = Some(a.node);
        if let ActionKind::MenuChosen(i) = a.kind {
            if node != strip.all {
                return Ok(false);
            }
            return self.show_tab(i as usize).map(|()| true);
        }
        if a.kind != ActionKind::Activated {
            return Ok(false);
        }
        if node == strip.new {
            return self.new_doc().map(|()| true);
        }
        if let Some(all) = strip.all.filter(|_| node == strip.all) {
            return self.open_all(all).map(|()| true);
        }
        let hit = strip.tabs.iter().find(|t| t.1 == a.node || t.2 == a.node);
        let Some(&(i, button, _)) = hit else {
            return Ok(false);
        };
        if button == a.node {
            self.show_tab(i)?;
        } else {
            self.close_tab(i)?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shown_tab_is_always_in_sight_and_no_room_is_wasted() {
        let w = [100.0; 6];
        let room = (330.0, 10.0);
        assert_eq!(in_sight(&w, 0, 0, room), (0, 3));
        assert_eq!(in_sight(&w, 2, 0, room), (0, 3), "nothing moves needlessly");
        assert_eq!(in_sight(&w, 4, 0, room), (2, 5));
        assert_eq!(in_sight(&w, 1, 2, room), (1, 4));
        // the last tabs were closed: the strip fills up from the start again
        assert_eq!(in_sight(&w[..3], 2, 2, room), (0, 3));
        // not even one has room: the shown one is there all the same
        assert_eq!(in_sight(&w, 3, 0, (50.0, 10.0)), (3, 4));
        assert_eq!(short("kurz.txt"), "kurz.txt");
        assert_eq!(short(&"ab".repeat(20)).chars().count(), MAX_NAME);
    }
}
