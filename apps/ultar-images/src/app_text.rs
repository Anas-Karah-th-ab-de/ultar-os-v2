//! The text in the picture (part of [`crate::app::ImagesApp`]): "Text" has the picture read by the
//! text recognition service, beside the window ([`ultar_textscan::Scan`]); the lines found are
//! outlined on the picture, a bar offers to copy them all (as text or as a table), and a click on a
//! line copies that line. What nobody else shall read is blacked out from there (`app_black`).

use crate::app::{ImagesApp, Shown, WIDE_BAR};
use crate::app_black::Black;
use std::sync::Arc;
use ultar_bus::messages::ocr;
use ultar_textscan::{Reader, Scan, Shot};
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, Text};
use ultar_ui::Point;

pub use ultar_textscan::State as TextState;

/// A press that moved less than this (logical points) is a click.
pub(crate) const CLICK: f32 = 4.0;

/// A button of the text bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextCommand {
    /// Copy every line.
    CopyAll,
    /// Copy the lines as a table (rows and tab-separated cells).
    CopyTable,
    /// Mark what is to be blacked out.
    Black,
    /// Black out what is marked.
    BlackOut,
    /// Put the marks away.
    Discard,
    /// Put the text away.
    Close,
}

/// What the window keeps for the text.
#[derive(Default)]
pub struct TextPart {
    pub(crate) scan: Scan,
    pub(crate) buttons: Vec<(NodeId, TextCommand)>,
    /// Text the window is asked to put on the clipboard.
    copy: Option<String>,
    pub(crate) pressed: Option<Point>,
    /// What is marked to be blacked out, while it is.
    pub(crate) black: Option<Black>,
}

impl TextPart {
    /// A new picture: its text is not read yet.
    pub(crate) fn reset(&mut self) {
        self.scan.stop();
        self.pressed = None;
        self.black = None;
    }

    /// The text is read or marked: it belongs to the picture shown now.
    pub(crate) fn busy(&self) -> bool {
        *self.scan.state() != TextState::Off
    }

    /// There is a service to ask and no reading under way.
    pub(crate) fn can_read(&self) -> bool {
        self.scan.can() && !self.scan.reading()
    }
}

impl ImagesApp {
    /// Lets the window read the text of its picture with `reader` (the bus call).
    pub fn set_reader(&mut self, reader: Arc<Reader>) -> Result<(), UiError> {
        if self.inline_work {
            self.text.scan = Scan::default().at_once();
        }
        self.text.scan.set_reader(Some(reader));
        self.rebuild()
    }

    /// Where the reading of the text stands.
    pub fn text(&self) -> &TextState {
        self.text.scan.state()
    }

    /// The node of a button of the text bar.
    pub fn text_button(&self, command: TextCommand) -> Option<NodeId> {
        let found = self.text.buttons.iter().find(|(_, c)| *c == command);
        found.map(|(n, _)| *n)
    }

    /// Text to put on the clipboard (the binary offers it to the compositor).
    pub fn take_copy(&mut self) -> Option<String> {
        self.text.copy.take()
    }

    /// Has the service read the picture.
    pub(crate) fn read_text(&mut self) {
        let Shown::Picture(picture) = &self.shown else {
            return;
        };
        let (picture, name) = (Arc::clone(picture), self.name().to_owned());
        self.text.black = None;
        self.text.scan.start(move || {
            let rgba: Vec<u8> = picture.rows().flatten().copied().collect();
            let shot = Shot::from_rgba(picture.width, picture.height, &rgba);
            Some(shot.of_file(&name))
        });
    }

    /// Takes the answer of the service; `true` when the window changed.
    pub(crate) fn poll_text(&mut self) -> bool {
        self.text.scan.poll()
    }

    /// The bar below the commands while the text is read or shown.
    pub(crate) fn text_bar(&mut self) -> Result<(), UiError> {
        self.text.buttons.clear();
        let lines = self.text.scan.lines().len();
        let message = match self.text.scan.state() {
            TextState::Off => return Ok(()),
            _ if self.text.black.is_some() => Label::key("images.black.hint"),
            TextState::Reading => Label::key("textscan.reading"),
            TextState::Failed(e) => Label::key(e.key()),
            TextState::Lines(_) if lines == 0 => Label::key("textscan.none"),
            TextState::Lines(_) => Label::key_count("textscan.found", "count", lines as i64),
        };
        let root = self.ui.root();
        let muted = Text::new(message).color(ColorRole::TextMuted);
        // in a narrow window the buttons stand below what is said, in as many rows as they need
        let bar = if self.ui.size().w < WIDE_BAR {
            let both = Flex::column().padding(Padding::all(Space::S8));
            let both = self.ui.add_sized(root, both.gap(Space::S8), Sizing::AUTO)?;
            let wrapped = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
            self.ui.add(both, muted.spec(wrapped))?;
            self.ui.add(both, Flex::row().wrap().gap(Space::S8))?
        } else {
            let row = Flex::row().padding(Padding::all(Space::S8));
            let row = row.gap(Space::S8).cross(CrossAlign::Center);
            let bar = self.ui.add_sized(root, row, Sizing::AUTO)?;
            self.ui.add_sized(bar, muted, Sizing::grow(1))?;
            bar
        };
        for command in self.text_commands() {
            let (key, variant) = look(command);
            let button = Button::new(Label::key(key)).variant(variant);
            let node = self.ui.add(bar, button)?;
            self.text.buttons.push((node, command));
        }
        self.black_buttons()
    }

    /// The buttons of the bar, in their order.
    fn text_commands(&self) -> Vec<TextCommand> {
        if self.text.black.is_some() {
            return vec![TextCommand::BlackOut, TextCommand::Discard];
        }
        let mut commands = Vec::new();
        if let TextState::Lines(lines) = self.text.scan.state() {
            if !lines.is_empty() {
                commands.extend([TextCommand::CopyAll, TextCommand::CopyTable]);
            }
            // (an area can be blacked out in a picture without text as well)
            commands.push(TextCommand::Black);
        }
        commands.push(TextCommand::Close);
        commands
    }

    /// A button of the text bar was pressed; `false`: `node` is none of them.
    pub(crate) fn text_action(&mut self, node: NodeId) -> Result<bool, UiError> {
        let Some((_, command)) = self.text.buttons.iter().find(|(n, _)| *n == node).copied() else {
            return Ok(false);
        };
        let lines = self.text.scan.lines();
        match command {
            TextCommand::CopyAll => self.copy(ocr::plain(lines))?,
            TextCommand::CopyTable => self.copy(ocr::table(lines))?,
            TextCommand::Black => self.start_black()?,
            TextCommand::BlackOut => self.black_out()?,
            TextCommand::Discard => self.discard_black()?,
            TextCommand::Close => {
                self.text.reset();
                self.rebuild()?;
            }
        }
        Ok(true)
    }

    fn copy(&mut self, text: String) -> Result<(), UiError> {
        if text.is_empty() {
            return Ok(());
        }
        self.text.copy = Some(text);
        ultar_textscan::card::copied(&mut self.ui)
    }

    /// The pointer went up at `pos`: a click (no move since the press) on a line of text
    /// copies that line.
    pub(crate) fn text_click(&mut self, pos: Point) -> Result<(), UiError> {
        let Some(from) = self.text.pressed.take() else {
            return Ok(());
        };
        if (pos.x - from.x).abs() > CLICK || (pos.y - from.y).abs() > CLICK {
            return Ok(());
        }
        let Some((x, y)) = self.picture_at(pos) else {
            return Ok(());
        };
        let mut lines = self.text.scan.lines().iter();
        match lines.find(|l| l.holds(x, y)) {
            Some(line) => self.copy(line.text.clone()),
            None => Ok(()),
        }
    }

    /// The point of the picture (its own pixels, not turned) at `pos` of the window.
    pub(crate) fn picture_at(&mut self, pos: Point) -> Option<(f32, f32)> {
        let (size, area, rect) = (self.size()?, self.area()?, self.rect()?);
        let s = self.ui.env().scale;
        let at = ((pos.x - rect.0) * s, (pos.y - rect.1) * s);
        Some(self.view.point_at(size, area, at))
    }

    /// Outlines the lines of text on the rendered picture, as they lie on it.
    pub(crate) fn outline_text(&self, data: &mut [u8], size: (u32, u32), area: (u32, u32)) {
        let accent = self.ui.env().palette().get(ColorRole::Accent);
        let accent = [accent.r, accent.g, accent.b];
        for line in self.text.scan.lines() {
            let corners = line.corners().map(|p| self.view.place(size, area, p));
            crate::view::around(data, area, corners, accent);
        }
        self.show_black(data, size, area);
    }
}

/// The text of a button and how it stands out: copying everything is what the text was read for,
/// the bar's one main action – while something is blacked out, that is.
fn look(command: TextCommand) -> (&'static str, ButtonVariant) {
    match command {
        TextCommand::CopyAll => ("textscan.copy_all", ButtonVariant::Primary),
        TextCommand::CopyTable => ("textscan.copy_table", ButtonVariant::Plain),
        TextCommand::Black => ("images.black", ButtonVariant::Plain),
        TextCommand::BlackOut => ("images.black", ButtonVariant::Primary),
        TextCommand::Discard => ("images.black.discard", ButtonVariant::Plain),
        TextCommand::Close => ("textscan.close", ButtonVariant::Quiet),
    }
}
