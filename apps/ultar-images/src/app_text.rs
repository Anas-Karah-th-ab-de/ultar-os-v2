//! The text in the picture (part of [`crate::app::ImagesApp`]): "Text" has the picture read by the
//! text recognition service, beside the window ([`ultar_textscan::Scan`]); the lines found are
//! outlined on the picture and picked there as on a page ([`ultar_textscan::Pick`]): a click copies
//! a line, dragging marks words across them. A bar offers to copy them all or what is marked (as
//! text or as a table). What nobody else shall read is blacked out from there (`app_black`).

use crate::app::{ImagesApp, Shown, WIDE_BAR};
use crate::app_black::Black;
use std::sync::Arc;
use std::time::Instant;
use ultar_textscan::pick::{Look, Place};
use ultar_textscan::{Pick, Picked, Reader, Scan, Shot};
use ultar_ui::event::{Action, ActionKind, Key, Modifiers};
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, PictureText, Text};
use ultar_ui::Point;

pub use ultar_textscan::State as TextState;

/// A button of the text bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextCommand {
    /// Copy every line, or the words that are marked.
    CopyAll,
    /// Copy the same as a table (rows and tab-separated cells).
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
    /// Its lines on the picture, and what is marked of them.
    pub(crate) pick: Pick,
    pub(crate) buttons: Vec<(NodeId, TextCommand)>,
    /// What the bar says.
    says: Option<NodeId>,
    /// Text the window is asked to put on the clipboard.
    copy: Option<String>,
    /// What is marked to be blacked out, while it is.
    pub(crate) black: Option<Black>,
}

impl TextPart {
    /// A new picture: its text is not read yet.
    pub(crate) fn reset(&mut self) {
        self.scan.stop();
        self.pick.clear();
        self.black = None;
    }

    /// The text is read or marked: it belongs to the picture shown now.
    pub(crate) fn busy(&self) -> bool {
        *self.scan.state() != TextState::Off
    }

    /// The word on the button that copies.
    fn copies(&self) -> Label {
        Label::key(match self.pick.marked() {
            0 => look(TextCommand::CopyAll).0,
            _ => "textscan.copy",
        })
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
        // (nothing yet, unless it was read at once)
        self.text.pick.set(self.text.scan.lines());
    }

    /// Takes the answer of the service; `true` when the window changed.
    pub(crate) fn poll_text(&mut self) -> bool {
        let read = self.text.scan.poll();
        if read {
            self.text.pick.set(self.text.scan.lines());
        }
        read
    }

    /// What the bar says (`None`: there is no bar).
    fn text_says(&self) -> Option<Label> {
        let lines = self.text.scan.lines().len();
        Some(match self.text.scan.state() {
            TextState::Off => return None,
            _ if self.text.black.is_some() => Label::key("images.black.hint"),
            TextState::Reading => Label::key("textscan.reading"),
            TextState::Failed(e) => Label::key(e.key()),
            TextState::Lines(_) if lines == 0 => Label::key("textscan.none"),
            TextState::Lines(_) => Label::key_count("textscan.found", "count", lines as i64),
        })
    }

    /// The bar below the commands while the text is read or shown.
    pub(crate) fn text_bar(&mut self) -> Result<(), UiError> {
        self.text.buttons.clear();
        self.text.says = None;
        let Some(message) = self.text_says() else {
            return Ok(());
        };
        let root = self.ui.root();
        let muted = Text::new(message).color(ColorRole::TextMuted).live();
        // in a narrow window the buttons stand below what is said, in as many rows as they need
        let bar = if self.ui.size().w < WIDE_BAR {
            let both = Flex::column().padding(Padding::all(Space::S8));
            let both = self.ui.add_sized(root, both.gap(Space::S8), Sizing::AUTO)?;
            let wrapped = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
            self.text.says = Some(self.ui.add(both, muted.spec(wrapped))?);
            self.ui.add(both, Flex::row().wrap().gap(Space::S8))?
        } else {
            let row = Flex::row().padding(Padding::all(Space::S8));
            let row = row.gap(Space::S8).cross(CrossAlign::Center);
            let bar = self.ui.add_sized(root, row, Sizing::AUTO)?;
            self.text.says = Some(self.ui.add_sized(bar, muted, Sizing::grow(1))?);
            bar
        };
        for command in self.text_commands() {
            let (key, variant) = look(command);
            let button = Button::new(Label::key(key)).variant(variant);
            let node = self.ui.add(bar, button)?;
            self.text.buttons.push((node, command));
        }
        self.black_buttons()?;
        self.text_places()
    }

    /// The words of the bar change with what is marked, its size does not: the picture below it
    /// would move under the hand that marks.
    fn text_places(&mut self) -> Result<(), UiError> {
        let copy = self.text_button(TextCommand::CopyAll);
        let (Some(copy), Some(says)) = (copy, self.text.says) else {
            return Ok(());
        };
        let width = self.ui.button_width(copy)?;
        self.ui.set_sizing(copy, Sizing::width(width))?;
        self.ui.layout();
        let height = self.ui.rect(says).map_or(0.0, |r| r.h);
        let grow = u8::from(self.ui.size().w >= WIDE_BAR);
        self.ui
            .set_sizing(says, Sizing::grow(grow).with_height(height))?;
        self.text_words()
    }

    /// Writes how many words are marked, and what the button copies then.
    fn text_words(&mut self) -> Result<(), UiError> {
        let marked = self.text.pick.marked() as i64;
        let says = match marked {
            0 => self.text_says(),
            n => Some(Label::key_count("textscan.marked", "count", n)),
        };
        if let (Some(node), Some(says)) = (self.text.says, says) {
            self.ui.set_label(node, says)?;
        }
        match self.text_button(TextCommand::CopyAll) {
            Some(node) => self.ui.set_label(node, self.text.copies()),
            None => Ok(()),
        }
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
        match command {
            TextCommand::CopyAll => self.copy(self.text.pick.text())?,
            TextCommand::CopyTable => self.copy(self.text.pick.table())?,
            TextCommand::Black => self.start_black()?,
            TextCommand::BlackOut => self.black_out()?,
            TextCommand::Discard => self.discard_black()?,
            TextCommand::Close => self.close_text()?,
        }
        Ok(true)
    }

    /// Puts the text away.
    pub(crate) fn close_text(&mut self) -> Result<(), UiError> {
        self.text.reset();
        self.rebuild()
    }

    fn copy(&mut self, text: String) -> Result<(), UiError> {
        if text.is_empty() {
            return Ok(());
        }
        self.text.copy = Some(text);
        ultar_textscan::card::copied(&mut self.ui)
    }

    /// A line the screen reader or the helper pressed on the picture; `false`: it was none.
    pub(crate) fn text_line(&mut self, action: &Action) -> Result<bool, UiError> {
        match action.kind {
            ActionKind::Selected(line) if Some(action.node) == self.picture => {
                let picked = self.text.pick.take_line(line);
                self.text_picked(picked).map(|()| true)
            }
            _ => Ok(false),
        }
    }

    /// Where `pos` lies on the text that was read.
    fn text_place(&mut self, pos: Point) -> Option<Place> {
        let on = self.picture_at(pos)?;
        let (size, area) = (self.size()?, self.area()?);
        let per = self.ui.env().scale / self.view.scale(size, area).max(f32::EPSILON);
        Some(Place { pos, on, per })
    }

    /// The pointer (`finger`: a finger) went down; `true`: on the text, a drag marks. Beside it a
    /// drag moves the picture, and a tap takes the marks away.
    pub(crate) fn text_down(&mut self, pos: Point, finger: bool) -> bool {
        let Some(at) = self.text_place(pos) else {
            return false;
        };
        let on = self.text.pick.down(at, finger, Instant::now());
        if !on {
            self.text.pick.slide();
        }
        on
    }

    /// It moved: what lies between is marked. `false`: it moves the picture.
    pub(crate) fn text_pull(&mut self, pos: Point) -> Result<bool, UiError> {
        if !self.text.pick.holds() {
            return Ok(false);
        }
        if let Some(at) = self.text_place(pos) {
            let marks = self.text.pick.moved(at);
            self.text_picked(marks.then_some(Picked::Marks))?;
        }
        Ok(true)
    }

    /// It went up: a tap copies the line of text there.
    pub(crate) fn text_up(&mut self, pos: Point) -> Result<(), UiError> {
        let at = self.text_place(pos);
        let picked = at.and_then(|at| self.text.pick.up(at));
        self.text_picked(picked)
    }

    /// It rests: a long press marks a word. `true`: now.
    pub(crate) fn text_rests(&mut self, now: Instant) -> Result<bool, UiError> {
        let marks = self.text.pick.rest(now);
        self.text_picked(marks.then_some(Picked::Marks))?;
        Ok(marks)
    }

    /// A key while the text is shown; `false`: it is not the text's. The keyboard goes to the
    /// picture then, so that a screen reader says the line.
    pub(crate) fn text_key(&mut self, key: Key, modifiers: Modifiers) -> Result<bool, UiError> {
        if self.text.black.is_some() {
            return Ok(false);
        }
        let Some(picked) = self.text.pick.key(key, modifiers) else {
            return Ok(false);
        };
        self.text_picked(Some(picked))?;
        match self.picture {
            Some(picture) => self.ui.focus(picture).map(|()| true),
            None => Ok(true),
        }
    }

    /// Carries out what a tap, a mark or a key asked for.
    fn text_picked(&mut self, picked: Option<Picked>) -> Result<(), UiError> {
        match picked {
            None => return Ok(()),
            Some(Picked::Marks) => {}
            Some(Picked::Copy(text)) => self.copy(text)?,
        }
        self.text_words()?;
        self.redraw()
    }

    /// The point of the picture (its own pixels, not turned) at `pos` of the window.
    pub(crate) fn picture_at(&mut self, pos: Point) -> Option<(f32, f32)> {
        let (size, area, rect) = (self.size()?, self.area()?, self.rect()?);
        let s = self.ui.env().scale;
        let at = ((pos.x - rect.0) * s, (pos.y - rect.1) * s);
        Some(self.view.point_at(size, area, at))
    }

    /// Outlines the lines of text on the rendered picture, as they lie on it, tints what is marked
    /// and says the lines to a screen reader (`None`: there are none).
    pub(crate) fn outline_text(
        &self,
        data: &mut [u8],
        size: (u32, u32),
        area: (u32, u32),
    ) -> Option<PictureText> {
        let (env, pick) = (self.ui.env(), &self.text.pick);
        let accent = env.palette().get(ColorRole::Accent);
        let look = Look {
            accent: [accent.r, accent.g, accent.b],
            scale: env.scale,
            per: env.scale / self.view.scale(size, area).max(f32::EPSILON),
        };
        let place = |p| self.view.place(size, area, p);
        pick.paint(data, area, look, place);
        self.show_black(data, size, area);
        let said = pick.said(|p| {
            let (x, y) = place(p);
            (x / env.scale, y / env.scale)
        });
        // (while something is blacked out a press marks, it copies nothing)
        let offered = self.text.black.is_none() && !said.lines.is_empty();
        offered.then_some(said)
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
