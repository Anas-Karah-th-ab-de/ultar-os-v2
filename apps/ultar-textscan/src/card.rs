//! What was read, to be copied: the lines, one by one, all of them or as a table. An app puts the
//! card into a dialog or a page of its own; the card does not know where the picture came from.

use crate::port::{Reader, TextError};
use crate::scan::{Scan, State};
use crate::shot::Shot;
use std::sync::Arc;
use ultar_bus::messages::ocr::{plain, table, TextLine};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, SizeClass, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Label, List, ListItem, Progress, Scroll, Text, Toast, Tone,
};

/// Id of the "copied" toast.
const TOAST: u32 = 71;
/// Height of a line of the list, and most of it that is shown at once (points; then it scrolls).
const LINE: f32 = Space::S48.points();
/// Most lines the list shows; what is copied holds all of them.
const LINES: usize = 200;

/// A part of the card that can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Copy this line.
    Line(usize),
    /// Copy every line.
    All,
    /// Copy the lines as a table (rows and tab-separated cells).
    Table,
    /// Read the picture again (it could not be read just now).
    Again,
    /// Put the card away.
    Close,
}

/// What the app does for the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Offer this text on the clipboard.
    Copy(String),
    /// Read the picture again.
    Again,
    /// Put the card away.
    Close,
}

/// The text of one picture and how it is shown.
#[derive(Default)]
pub struct Card {
    scan: Scan,
    nodes: Vec<(NodeId, Press)>,
}

impl Card {
    /// A card over `scan`.
    pub fn new(scan: Scan) -> Card {
        Card {
            scan,
            nodes: Vec::new(),
        }
    }

    /// Who reads (`None`: nobody does on this device).
    pub fn set_reader(&mut self, reader: Option<Arc<Reader>>) {
        self.scan.set_reader(reader);
    }

    /// Reads the picture `shot` makes ([`Scan::start`]).
    pub fn start(&mut self, shot: impl FnOnce() -> Option<Shot> + Send + 'static) {
        self.scan.start(shot);
    }

    /// The reading behind the card.
    pub fn scan(&self) -> &Scan {
        &self.scan
    }

    /// Takes the answer if it is there; `true`: the card is to be built again.
    pub fn poll(&mut self) -> bool {
        self.scan.poll()
    }

    /// Puts the text away.
    pub fn stop(&mut self) {
        self.scan.stop();
        self.nodes.clear();
    }

    /// The node of a part of the card, as it was built last.
    pub fn node(&self, press: Press) -> Option<NodeId> {
        let found = self.nodes.iter().find(|(_, p)| *p == press);
        found.map(|(n, _)| *n)
    }

    /// Builds the card into `parent` (a column); its list is at most `high` points high. Returns
    /// the button that is meant by Enter.
    pub fn build(&mut self, ui: &mut Ui, parent: NodeId, high: f32) -> Result<NodeId, UiError> {
        self.nodes.clear();
        let lines = self.scan.lines().to_vec();
        let said = match self.scan.state() {
            State::Off | State::Reading => Label::key("textscan.reading"),
            State::Failed(e) => Label::key(e.key()),
            State::Lines(l) if l.is_empty() => Label::key("textscan.none"),
            State::Lines(l) => Label::key_count("textscan.found", "count", l.len() as i64),
        };
        let said = Text::new(said)
            .spec(TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap))
            .color(ColorRole::TextMuted);
        ui.add(parent, said)?;
        if self.scan.reading() {
            ui.add(parent, Progress::new(Label::key("textscan.reading")))?;
        }
        if !lines.is_empty() {
            self.build_lines(ui, parent, &lines, high)?;
        }
        self.build_buttons(ui, parent, !lines.is_empty())
    }

    fn build_lines(
        &mut self,
        ui: &mut Ui,
        parent: NodeId,
        lines: &[TextLine],
        high: f32,
    ) -> Result<(), UiError> {
        let need = lines.len().min(LINES) as f32 * LINE;
        let sizing = Sizing::AUTO.with_height(need.min(high));
        let scroll = ui.add_sized(parent, Scroll::new(), sizing)?;
        let list = ui.add(scroll, List::new().name(Label::key("textscan.lines")))?;
        for (i, line) in lines.iter().enumerate().take(LINES) {
            let node = ui.add(list, ListItem::new(Label::data(line.text.trim())))?;
            self.nodes.push((node, Press::Line(i)));
        }
        Ok(())
    }

    /// The buttons at the end of the card; the one that is meant by Enter.
    fn build_buttons(
        &mut self,
        ui: &mut Ui,
        parent: NodeId,
        found: bool,
    ) -> Result<NodeId, UiError> {
        let again = matches!(
            self.scan.state(),
            State::Failed(TextError::Busy | TextError::Failed | TextError::Resting)
        );
        let mut buttons = vec![(Press::Close, "textscan.close", ButtonVariant::Plain)];
        if again {
            buttons.push((Press::Again, "textscan.again", ButtonVariant::Primary));
        }
        if found {
            buttons.push((Press::Table, "textscan.copy_table", ButtonVariant::Plain));
            // copying everything is what the picture was read for
            buttons.push((Press::All, "textscan.copy_all", ButtonVariant::Primary));
        }
        let meant = buttons.last().map(|(press, ..)| *press);
        // on a phone below one another over the whole width, the one that is meant on top
        // (board CompactCameraMic)
        let side = if ui.size_class() == SizeClass::Compact {
            buttons.reverse();
            Flex::column()
        } else {
            let row = Flex::row().wrap().main(MainAlign::End);
            row.cross(CrossAlign::Center)
        };
        let side = ui.add(parent, side.gap(Space::S8))?;
        for (press, key, variant) in buttons {
            let node = ui.add(side, Button::new(Label::key(key)).variant(variant))?;
            self.nodes.push((node, press));
        }
        Ok(meant.and_then(|m| self.node(m)).unwrap_or(parent))
    }

    /// What `action` asks for; `None`: it is not about the card. Copying is said in a toast.
    pub fn pressed(&self, ui: &mut Ui, action: &Action) -> Result<Option<Asked>, UiError> {
        let pressed = self.nodes.iter().find(|(n, _)| *n == action.node);
        let Some((_, press)) = pressed.filter(|_| matches!(action.kind, ActionKind::Activated))
        else {
            return Ok(None);
        };
        let lines = self.scan.lines();
        let text = match press {
            Press::Again => return Ok(Some(Asked::Again)),
            Press::Close => return Ok(Some(Asked::Close)),
            Press::Line(i) => lines.get(*i).map(|l| l.text.trim().to_owned()),
            Press::All => Some(plain(lines)),
            Press::Table => Some(table(lines)),
        };
        let Some(text) = text.filter(|t| !t.is_empty()) else {
            return Ok(None);
        };
        copied(ui)?;
        Ok(Some(Asked::Copy(text)))
    }
}

/// Says that text was copied.
pub fn copied(ui: &mut Ui) -> Result<(), UiError> {
    let toast = Toast::new(TOAST, Tone::Neutral, Label::key("textscan.copied"));
    ui.show_toast(toast)
}
