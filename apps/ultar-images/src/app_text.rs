//! The text in the picture (part of [`crate::app::ImagesApp`]): "Text" sends the picture to
//! the text recognition service on its own thread; the lines found are outlined on the
//! picture, a bar offers to copy them all (as text or as a table), and a click on a line
//! copies that line.

use crate::app::{ImagesApp, Shown};
use crate::text::{self, Reader, TextError};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use ultar_bus::messages::ocr::{self, TextLine};
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, Text, Toast, Tone};
use ultar_ui::Point;

/// Id of the "copied" toast.
const TOAST: u32 = 1;
/// A press that moved less than this (logical points) is a click.
const CLICK: f32 = 4.0;

/// Where the reading of the text stands.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum TextState {
    /// Not asked for.
    #[default]
    Off,
    /// The service is reading.
    Reading,
    /// The lines found, places in the picture's own pixels (none: no text in it).
    Lines(Vec<TextLine>),
    /// Why it could not be read.
    Failed(TextError),
}

/// A button of the text bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextCommand {
    /// Copy every line.
    CopyAll,
    /// Copy the lines as a table (rows and tab-separated cells).
    CopyTable,
    /// Put the text away.
    Close,
}

type Read = (u64, Result<Vec<TextLine>, TextError>);

/// What the window keeps for the text.
#[derive(Default)]
pub struct TextPart {
    pub(crate) reader: Option<Arc<Reader>>,
    pub(crate) state: TextState,
    reading: Option<Receiver<Read>>,
    buttons: Vec<(NodeId, TextCommand)>,
    /// Text the window is asked to put on the clipboard.
    copy: Option<String>,
    pub(crate) pressed: Option<Point>,
}

impl TextPart {
    /// A new picture: its text is not read yet.
    pub(crate) fn reset(&mut self) {
        self.state = TextState::Off;
        self.reading = None;
        self.pressed = None;
    }

    /// The text is read or marked: it belongs to the picture shown now.
    pub(crate) fn busy(&self) -> bool {
        self.state != TextState::Off
    }

    /// There is a service to ask and no reading under way.
    pub(crate) fn can_read(&self) -> bool {
        self.reader.is_some() && self.state != TextState::Reading
    }
}

impl ImagesApp {
    /// Where the reading of the text stands.
    pub fn text(&self) -> &TextState {
        &self.text.state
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

    /// Sends the picture to the service (on its own thread, or at once in tests).
    pub(crate) fn read_text(&mut self) {
        let (Shown::Picture(picture), Some(reader)) = (&self.shown, self.text.reader.clone())
        else {
            return;
        };
        let (picture, serial) = (picture.clone(), self.serial);
        let work = move || {
            let (jpeg, per) = text::prepare(&picture).ok_or(TextError::Failed)?;
            reader(jpeg).map(|lines| text::scaled(lines, per))
        };
        self.text.state = TextState::Reading;
        if self.inline_work {
            self.text.state = match work() {
                Ok(lines) => TextState::Lines(lines),
                Err(e) => TextState::Failed(e),
            };
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send((serial, work()));
        });
        self.text.reading = Some(rx);
    }

    /// Takes the answer of the service; `true` when the window changed.
    pub(crate) fn poll_text(&mut self) -> bool {
        let Some(rx) = self.text.reading.take() else {
            return false;
        };
        let state = match rx.try_recv() {
            // the answer for a picture that is not shown any more is dropped
            Ok((serial, _)) if serial != self.serial => return false,
            Ok((_, Ok(lines))) => TextState::Lines(lines),
            Ok((_, Err(e))) => TextState::Failed(e),
            Err(TryRecvError::Empty) => {
                self.text.reading = Some(rx);
                return false;
            }
            Err(TryRecvError::Disconnected) => TextState::Failed(TextError::Failed),
        };
        self.text.state = state;
        true
    }

    /// The bar below the commands while the text is read or shown.
    pub(crate) fn text_bar(&mut self) -> Result<(), UiError> {
        self.text.buttons.clear();
        let (message, lines) = match &self.text.state {
            TextState::Off => return Ok(()),
            TextState::Reading => (Label::key("images.text.reading"), 0),
            TextState::Failed(e) => (Label::key(e.key()), 0),
            TextState::Lines(lines) if lines.is_empty() => (Label::key("images.text.none"), 0),
            TextState::Lines(lines) => {
                let count = lines.len().to_string();
                let found = Label::key_with("images.text.found", &[("count", &count)]);
                (found, lines.len())
            }
        };
        let flex = Flex::row()
            .padding(Padding::all(Space::S8))
            .gap(Space::S8)
            .cross(CrossAlign::Center);
        let root = self.ui.root();
        let bar = self.ui.add_sized(root, flex, Sizing::AUTO)?;
        let message = Text::new(message).color(ColorRole::TextMuted);
        self.ui.add_sized(bar, message, Sizing::grow(1))?;
        let mut commands = vec![TextCommand::Close];
        if lines > 0 {
            commands = vec![
                TextCommand::CopyAll,
                TextCommand::CopyTable,
                TextCommand::Close,
            ];
        }
        for command in commands {
            let key = match command {
                TextCommand::CopyAll => "images.text.copy_all",
                TextCommand::CopyTable => "images.text.copy_table",
                TextCommand::Close => "images.text.close",
            };
            // copying everything is what the text was read for: the bar's one main action
            let variant = match command {
                TextCommand::CopyAll => ButtonVariant::Primary,
                TextCommand::CopyTable => ButtonVariant::Plain,
                TextCommand::Close => ButtonVariant::Quiet,
            };
            let button = Button::new(Label::key(key)).variant(variant);
            let node = self.ui.add(bar, button)?;
            self.text.buttons.push((node, command));
        }
        Ok(())
    }

    /// A button of the text bar was pressed; `false`: `node` is none of them.
    pub(crate) fn text_action(&mut self, node: NodeId) -> Result<bool, UiError> {
        let Some((_, command)) = self.text.buttons.iter().find(|(n, _)| *n == node).copied() else {
            return Ok(false);
        };
        let lines = match &self.text.state {
            TextState::Lines(lines) => lines.clone(),
            _ => Vec::new(),
        };
        match command {
            TextCommand::CopyAll => self.copy(ocr::plain(&lines))?,
            TextCommand::CopyTable => self.copy(ocr::table(&lines))?,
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
        let toast = Toast::new(TOAST, Tone::Neutral, Label::key("images.text.copied"));
        self.ui.show_toast(toast)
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
        let TextState::Lines(lines) = &self.text.state else {
            return Ok(());
        };
        let lines = lines.clone();
        let (Some(size), Some(area), Some(rect)) = (self.size(), self.area(), self.rect()) else {
            return Ok(());
        };
        let s = self.ui.env().scale;
        let at = ((pos.x - rect.0) * s, (pos.y - rect.1) * s);
        let (x, y) = self.view.point_at(size, area, at);
        let hit = lines.iter().find(|l| {
            x >= l.x as f32 && y >= l.y as f32 && x < (l.x + l.w) as f32 && y < (l.y + l.h) as f32
        });
        match hit {
            Some(line) => self.copy(line.text.clone()),
            None => Ok(()),
        }
    }

    /// Outlines the lines of text on the rendered picture.
    pub(crate) fn outline_text(&self, data: &mut [u8], size: (u32, u32), area: (u32, u32)) {
        let TextState::Lines(lines) = &self.text.state else {
            return;
        };
        let accent = self.ui.env().palette().get(ColorRole::Accent);
        for line in lines {
            let from = (line.x as f32, line.y as f32);
            let to = ((line.x + line.w) as f32, (line.y + line.h) as f32);
            let a = self.view.place(size, area, from);
            let b = self.view.place(size, area, to);
            crate::view::outline(data, area, a, b, [accent.r, accent.g, accent.b]);
        }
    }
}
