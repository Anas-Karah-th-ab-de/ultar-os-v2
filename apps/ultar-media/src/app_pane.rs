//! The play list as it is shown (board MediaMusic): at the window's end side, below the player in
//! a window too narrow for both. Its entries scroll; the player stays where it is.

use crate::app::{Command, MediaApp};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, ButtonVariant, Card, Label, List, ListItem, Scroll, Select, Text,
};

/// A window as wide as this has room for the player and the list beside each other.
const BOTH: f32 = 640.0;
/// The least and the greatest width of the list at the side.
const LEAST: f32 = 280.0;
const MOST: f32 = 400.0;
/// Most entries the list shows: those around the one that plays.
const MAX_SHOWN: usize = 200;

impl MediaApp {
    /// Where the film and its bars stand: the window, or its part beside the play list.
    pub(crate) fn column(&self) -> NodeId {
        self.nodes.column.unwrap_or_else(|| self.ui.root())
    }

    /// How wide the list at the side is (`None`: none is there).
    fn side(&self) -> Option<f32> {
        let shown = self.listing.shown && self.player.is_some();
        let width = self.ui.size().w;
        (shown && width >= BOTH).then(|| (width * 0.4).clamp(LEAST, MOST))
    }

    /// The width the film and its bars have.
    pub(crate) fn width(&self) -> f32 {
        self.ui.size().w - self.side().unwrap_or(0.0)
    }

    /// Parts the window when the list stands at its side.
    pub(crate) fn beside(&mut self) -> Result<(), UiError> {
        let Some(width) = self.side() else {
            return Ok(());
        };
        let root = self.ui.root();
        let both = Flex::row().cross(CrossAlign::Stretch);
        let both = self.ui.add_sized(root, both, Sizing::grow(1))?;
        let column = self.ui.add_sized(both, Flex::column(), Sizing::grow(1))?;
        let pane = Card::bar(BarEdge::Start).flex(pane());
        let pane = self.ui.add_sized(both, pane, Sizing::width(width))?;
        (self.nodes.column, self.nodes.pane) = (Some(column), Some(pane));
        Ok(())
    }

    /// How far the entries are scrolled.
    pub(crate) fn scrolled(&self) -> Option<f32> {
        self.ui.scroll_offset(self.nodes.scroll?).ok()
    }

    /// The play list, when shown: the saved list followed, "Save list", the entries, `scrolled` as
    /// before; an entry that plays since then is brought into view.
    pub(crate) fn list_pane(&mut self, scrolled: Option<f32>) -> Result<(), UiError> {
        if !self.listing.shown {
            self.listing.marked = None;
            return Ok(());
        }
        let pane = match self.nodes.pane {
            Some(pane) => pane,
            None => {
                let below = Card::bar(BarEdge::Top).flex(pane());
                let root = self.ui.root();
                // the list gets twice the room of the film
                self.ui.add_sized(root, below, Sizing::grow(2))?
            }
        };
        self.list_head(pane)?;
        let scroll = self.ui.add_sized(pane, Scroll::new(), Sizing::grow(1))?;
        self.nodes.scroll = Some(scroll);
        let now = self.entries(scroll)?;
        let count = self.listing.list.names.len() as i64;
        let count = Label::key_count("media.list.count", "count", count);
        let count = Text::new(count).color(ColorRole::TextMuted);
        self.ui.add(pane, count)?;
        self.ui.set_scroll_offset(scroll, scrolled.unwrap_or(0.0))?;
        let playing = now.as_ref().map(|(_, name)| name.clone());
        if let Some((node, _)) = now.filter(|_| playing != self.listing.marked) {
            self.ui.scroll_into_view(node)?;
        }
        self.listing.marked = playing;
        Ok(())
    }

    /// The choice of the list that is followed, and "Save list".
    fn list_head(&mut self, pane: NodeId) -> Result<(), UiError> {
        let head = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
        let head = self.ui.add(pane, head)?;
        let mut options = vec![Label::key("media.list.folder")];
        options.extend(self.listing.saved.iter().map(|n| Label::data(n)));
        let chosen = self.listing.chosen.as_ref();
        let chosen = chosen.and_then(|c| self.listing.saved.iter().position(|n| n == c));
        let select = Select::new(Label::key("media.list.choose"), options);
        let select = select.selected(chosen.map_or(0, |i| i + 1));
        self.nodes.lists = Some(self.ui.add_sized(head, select, Sizing::grow(1))?);
        let save = Button::new(Label::key("media.list.save")).variant(ButtonVariant::Quiet);
        let save = self.ui.add(head, save)?;
        self.ui.set_disabled(save, !self.enabled(Command::Save))?;
        self.nodes.buttons.push((save, Command::Save));
        Ok(())
    }

    /// The entries around the one that plays, and that one.
    fn entries(&mut self, scroll: NodeId) -> Result<Option<(NodeId, String)>, UiError> {
        let list = List::navigation().name(Label::key("media.list"));
        let list = self.ui.add(scroll, list)?;
        let now = self.place.as_ref().and_then(|p| self.listing.entry(p));
        let names = &self.listing.list.names;
        let at = now.and_then(|now| names.iter().position(|n| *n == now));
        let last = names.len().saturating_sub(MAX_SHOWN);
        let first = at.map_or(0, |at| at.saturating_sub(MAX_SHOWN / 2).min(last));
        let (names, mut playing) = (names.clone().into_iter().enumerate(), None);
        for (i, name) in names.skip(first).take(MAX_SHOWN) {
            let mut item = ListItem::new(Label::data(&name));
            if at == Some(i) {
                item = item.selected().icon(IconId::Play);
            }
            let node = self.ui.add(list, item)?;
            // the order changes by dragging an entry onto another one
            self.ui.set_draggable(node, true)?;
            self.ui.set_drop_target(node, true)?;
            if at == Some(i) {
                playing = Some((node, name.clone()));
            }
            self.nodes.items.push((node, name));
        }
        Ok(playing)
    }
}

fn pane() -> Flex {
    Flex::column()
        .padding(Padding::symmetric(Space::S12, Space::S8))
        .gap(Space::S8)
}
