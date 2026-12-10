//! The widget tree of the terminal: the tab row, the search row, the output, the prompt.

use super::{Nodes, Terminal};
use crate::profile::Scheme;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Label, PixelArea, SearchField, Select, Tabs, Text, TextField,
};

fn plain(key: &str) -> Button {
    Button::new(Label::key(key)).variant(ButtonVariant::Plain)
}

fn row(space: Space) -> Flex {
    Flex::row()
        .gap(Space::S8)
        .padding(Padding::all(space))
        .cross(CrossAlign::Center)
}

impl Terminal {
    /// Builds the whole tree (also after a size change); the typed command is kept.
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        self.keep_typed();
        self.nodes = Nodes::default();
        self.ui.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        let root = self.ui.root();
        self.build_bar(root)?;
        if self.finder.open {
            self.build_find_row(root)?;
        }
        let output = PixelArea::new(Label::key("term.output"));
        self.nodes.output = Some(self.ui.add_sized(root, output, Sizing::grow(1))?);
        let field = self.build_prompt(root)?;
        match self.nodes.find_field {
            Some(f) => self.ui.focus(f)?,
            None => self.ui.focus(field)?,
        }
        self.sync_count()?;
        self.draw()
    }

    /// The tab row: the tabs (from two on), Copy while text is marked, Search, the profile and
    /// a new tab.
    fn build_bar(&mut self, root: NodeId) -> Result<(), UiError> {
        let titles: Vec<Label> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| Label::data(&t.title(i + 1)))
            .collect();
        let ui = &mut self.ui;
        let n = &mut self.nodes;
        let bar = ui.add(root, row(Space::S4))?;
        if titles.len() > 1 {
            let tabs = Tabs::new(Label::key("term.tabs"), titles).selected(self.active);
            n.tabs = Some(ui.add_sized(bar, tabs, Sizing::grow(1))?);
        } else {
            ui.add_sized(bar, Flex::row(), Sizing::grow(1))?;
        }
        if self.selection.is_some() {
            n.copy = Some(ui.add(bar, plain("term.copy"))?);
        }
        n.find_open = Some(ui.add(bar, plain("term.find"))?);
        let names = Scheme::ALL.iter().map(|s| Label::key(s.key())).collect();
        let current = Scheme::ALL
            .iter()
            .position(|s| *s == self.profile.scheme)
            .unwrap_or(0);
        let profile = Select::new(Label::key("term.profile"), names)
            .selected(current)
            .fit();
        n.profile = Some(ui.add(bar, profile)?);
        n.new_tab = Some(ui.add(bar, plain("term.tab.new"))?);
        Ok(())
    }

    /// The search row: field, previous, next, the count, close.
    fn build_find_row(&mut self, root: NodeId) -> Result<(), UiError> {
        let ui = &mut self.ui;
        let n = &mut self.nodes;
        let bar = ui.add(root, row(Space::S4))?;
        let field = SearchField::new(Label::key("term.find.field"))
            .placeholder(Label::key("term.find.hint"))
            .text(&self.finder.query)
            .into_field();
        n.find_field = Some(ui.add_sized(bar, field, Sizing::grow(1))?);
        n.find_prev = Some(ui.add(bar, plain("term.find.prev"))?);
        n.find_next = Some(ui.add(bar, plain("term.find.next"))?);
        let count = Text::new(Label::data("")).color(ColorRole::TextMuted);
        n.find_count = Some(ui.add(bar, count)?);
        let close = Button::new(Label::key("term.find.close")).variant(ButtonVariant::Quiet);
        n.find_close = Some(ui.add(bar, close)?);
        Ok(())
    }

    /// The prompt, the command line (with the command typed in this tab) and Run / Stop.
    fn build_prompt(&mut self, root: NodeId) -> Result<NodeId, UiError> {
        let tab = &self.tabs[self.active];
        let ui = &mut self.ui;
        let n = &mut self.nodes;
        let bar = ui.add(root, row(Space::S8))?;
        let prompt = Text::new(Label::data(&tab.shell.prompt())).color(ColorRole::AccentText);
        n.prompt = Some(ui.add(bar, prompt)?);
        let field = TextField::new(Label::key("term.command"))
            .direction(ultar_ui::widgets::TextDirection::Auto)
            .text(&tab.typed);
        let field = ui.add_sized(bar, field, Sizing::grow(1))?;
        n.field = Some(field);
        let (key, variant) = if tab.running.is_some() {
            ("term.stop", ButtonVariant::Danger)
        } else {
            ("term.run", ButtonVariant::Plain)
        };
        n.run = Some(ui.add(bar, Button::new(Label::key(key)).variant(variant))?);
        Ok(field)
    }
}
