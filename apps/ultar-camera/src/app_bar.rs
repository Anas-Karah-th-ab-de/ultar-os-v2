//! How the parts of the window lie (boards CameraMic and CompactCameraMic): what the camera is
//! used for on top, the picture, what is said about it, and at the bottom the round button in
//! the middle with the last picture before it and the next camera after it. A narrow window (a
//! phone) gives zoom and self-timer a line of their own; a low one (a phone held sideways) has
//! everything beside the picture. Codes are read by themselves: there is no round button, and
//! zoom and next camera stand in the middle.

use crate::app::{CameraApp, Mode, Nodes};
use crate::scan::Tone;
use crate::source::Fault;
use crate::timer::Timer;
use crate::zoom::Zoom;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::text::TextAlign;
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Brick, BrickKind, Button, ButtonVariant, EmptyState, IconButton, Label, PixelArea, Scroll,
    Select, ShutterLook, Tabs, Text,
};
use ultar_ui::Size;

/// Narrower than this, zoom and self-timer have a line of their own.
const ROOMY: f32 = 760.0;
/// Lower than this, the controls stand beside the picture.
const LOW: f32 = 480.0;
/// Width of the controls beside the picture.
const BESIDE: f32 = 6.0 * Space::S48.points();
/// Edge of the round button (board: 64).
const SHUTTER: f32 = 16.0 * Space::S4.points();

/// How the window lays its parts out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Form {
    /// One line below the picture holds everything.
    Roomy,
    /// A phone held upright, a small window.
    Narrow,
    /// A phone held sideways: the controls beside the picture.
    Low,
}

impl Form {
    pub(crate) fn of(size: Size) -> Form {
        if size.h < LOW && size.w > size.h {
            Form::Low
        } else if size.w < ROOMY {
            Form::Narrow
        } else {
            Form::Roomy
        }
    }
}

fn fault_text(fault: Fault) -> (&'static str, &'static str) {
    match fault {
        Fault::Missing => ("camera.none.title", "camera.none.message"),
        Fault::Busy => ("camera.busy.title", "camera.busy.message"),
        Fault::Denied => ("camera.denied.title", "camera.denied.message"),
        Fault::Broken => ("camera.broken.title", "camera.broken.message"),
    }
}

fn mode_key(mode: Mode) -> &'static str {
    match mode {
        Mode::Photo => "camera.mode.photo",
        Mode::Video => "camera.mode.video",
        Mode::Document => "camera.mode.document",
        Mode::Code => "camera.mode.code",
    }
}

fn tone_key(tone: Tone) -> &'static str {
    match tone {
        Tone::Color => "camera.tone.color",
        Tone::Gray => "camera.tone.gray",
        Tone::BlackWhite => "camera.tone.bw",
    }
}

fn timer_key(timer: Timer) -> &'static str {
    match timer {
        Timer::Off => "camera.timer.off",
        Timer::Three => "camera.timer.three",
        Timer::Ten => "camera.timer.ten",
    }
}

/// Where `one` stands among `all`.
fn place<T: PartialEq>(all: &[T], one: T) -> usize {
    all.iter().position(|t| *t == one).unwrap_or(0)
}

impl CameraApp {
    /// Builds the tree (also after a size change). The control that had the keyboard has it
    /// again.
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        let focused = self.ui.focused();
        let held = (self.nodes.controls().iter()).position(|n| n.is_some() && *n == focused);
        self.nodes = Nodes::default();
        self.ui.clear();
        if self.shots.open {
            let column = Flex::column().cross(CrossAlign::Stretch);
            self.ui.set_root_flex(column);
            self.build_gallery()?;
        } else if self.doc.sheet.open() {
            return self.build_still(focused);
        } else {
            match Form::of(self.ui.size()) {
                Form::Low => self.build_low()?,
                form => self.build_upright(form == Form::Roomy)?,
            }
            self.paint_last()?;
            self.redraw()?;
        }
        if self.build_question()? {
            return Ok(());
        }
        match held.and_then(|i| self.nodes.controls()[i]) {
            Some(node) => self.ui.focus(node),
            None => Ok(()),
        }
    }

    /// Everything below one another.
    fn build_upright(&mut self, roomy: bool) -> Result<(), UiError> {
        let (inline, block) = if roomy {
            (Space::S24, Space::S16)
        } else {
            (Space::S12, Space::S8)
        };
        let column = Flex::column()
            .gap(Space::S8)
            .padding(Padding::symmetric(inline, block));
        self.ui.set_root_flex(column);
        let root = self.ui.root();
        let row = self.ui.add(root, Flex::row().main(MainAlign::Center))?;
        let modes = Mode::ALL.map(|m| Label::key(mode_key(m))).to_vec();
        let tabs = Tabs::new(Label::key("camera.mode"), modes).pills();
        let tabs = tabs.selected(place(&Mode::ALL, self.mode));
        self.nodes.mode = Some(self.ui.add(row, tabs)?);
        self.build_picture(root)?;
        let codes = self.mode == Mode::Code;
        if (codes || !roomy) && self.fault.is_none() {
            let line = Flex::row().gap(Space::S8).main(MainAlign::Center);
            let line = self.ui.add(root, line.wrap())?;
            self.build_zoom(line)?;
            self.build_look(line)?;
            if codes {
                self.build_next(line)?;
            }
        }
        self.build_note(root)?;
        self.build_orders(root)?;
        let width = self.ui.size().w - 2.0 * inline.points();
        self.build_button(root, width, roomy)
    }

    /// The controls beside the picture; only the round button and its neighbours never scroll.
    fn build_low(&mut self) -> Result<(), UiError> {
        let row = Flex::row()
            .gap(Space::S12)
            .padding(Padding::all(Space::S8))
            .cross(CrossAlign::Stretch);
        self.ui.set_root_flex(row);
        let root = self.ui.root();
        let column = Flex::column().gap(Space::S8);
        let main = self.ui.add_sized(root, column, Sizing::grow(1))?;
        self.build_picture(main)?;
        self.build_note(main)?;
        let side = self.ui.add_sized(root, column, Sizing::width(BESIDE))?;
        let rest = self.ui.add_sized(side, Scroll::new(), Sizing::grow(1))?;
        let rest = self.ui.add(rest, column)?;
        let modes = Mode::ALL.map(|m| Label::key(mode_key(m))).to_vec();
        let select = Select::new(Label::key("camera.mode"), modes);
        let select = select.selected(place(&Mode::ALL, self.mode));
        self.nodes.mode = Some(self.ui.add(rest, select)?);
        if self.fault.is_none() {
            let line = self.ui.add(rest, Flex::row().gap(Space::S8).wrap())?;
            self.build_zoom(line)?;
            self.build_look(line)?;
            if self.mode == Mode::Code {
                self.build_next(line)?;
            }
        }
        self.build_orders(rest)?;
        self.build_button(side, BESIDE, false)
    }

    /// The camera's picture, or why there is none.
    fn build_picture(&mut self, parent: NodeId) -> Result<(), UiError> {
        let grow = Sizing::grow(1);
        if let Some(fault) = self.fault {
            let (title, message) = fault_text(fault);
            let empty =
                EmptyState::new(IconId::Video, Label::key(title)).message(Label::key(message));
            return self.ui.add_sized(parent, empty, grow).map(|_| ());
        }
        let area = PixelArea::new(Label::key("camera.picture"));
        self.nodes.picture = Some(self.ui.add_sized(parent, area, grow)?);
        Ok(())
    }

    /// How large the middle of the picture is shown.
    fn build_zoom(&mut self, parent: NodeId) -> Result<(), UiError> {
        let steps = Zoom::ALL.map(|z| Label::data(&format!("{}×", z.times())));
        let zoom = Tabs::new(Label::key("camera.zoom"), steps.to_vec()).pills();
        let zoom = zoom.selected(place(&Zoom::ALL, self.set.zoom));
        let zoom = self.ui.add(parent, zoom)?;
        // a film keeps the size it began with
        self.ui.set_disabled(zoom, self.rec.is_some())?;
        self.nodes.set.zoom = Some(zoom);
        Ok(())
    }

    /// The self-timer of a photo, how the pages of a document are stored.
    fn build_look(&mut self, parent: NodeId) -> Result<(), UiError> {
        match self.mode {
            Mode::Photo => {
                let times = Timer::ALL.map(|t| Label::key(timer_key(t))).to_vec();
                let select = Select::new(Label::key("camera.timer"), times).fit();
                let select = select.selected(place(&Timer::ALL, self.set.timer));
                let select = self.ui.add(parent, select)?;
                self.ui.set_disabled(select, self.set.due.is_some())?;
                self.nodes.set.timer = Some(select);
            }
            Mode::Document => {
                let tones = Tone::ALL.map(|t| Label::key(tone_key(t))).to_vec();
                let select = Select::new(Label::key("camera.tone"), tones).fit();
                let select = select.selected(place(&Tone::ALL, self.set.tone));
                self.nodes.set.tone = Some(self.ui.add(parent, select)?);
            }
            Mode::Video | Mode::Code => {}
        }
        Ok(())
    }

    /// The button to the next camera, where there is more than one.
    fn build_next(&mut self, parent: NodeId) -> Result<(), UiError> {
        if self.set.cameras < 2 {
            return Ok(());
        }
        let next = IconButton::new(IconId::CameraSwitch, Label::key("camera.next"));
        let next = self.ui.add(parent, next)?;
        let busy = self.rec.is_some() || self.set.due.is_some();
        self.ui.set_disabled(next, busy)?;
        self.nodes.set.next = Some(next);
        Ok(())
    }

    /// What is said below the picture.
    fn build_note(&mut self, parent: NodeId) -> Result<(), UiError> {
        let note = Text::new(self.notice_label()).align(TextAlign::Center);
        self.nodes.note = Some(self.ui.add(parent, note)?);
        Ok(())
    }

    /// One of the buttons in the line of what can be done now.
    pub(crate) fn order(
        &mut self,
        row: NodeId,
        key: &'static str,
        variant: ButtonVariant,
    ) -> Result<Option<NodeId>, UiError> {
        let button = Button::new(Label::key(key)).variant(variant);
        self.ui.add(row, button).map(Some)
    }

    /// What can be done now beside taking a picture: try the camera again, read the text of the
    /// sheet, go on with a scanned document (also when the camera went away), follow a code.
    fn build_orders(&mut self, parent: NodeId) -> Result<(), UiError> {
        use ButtonVariant::{Plain, Primary};
        let document = self.mode == Mode::Document;
        let manual = document && self.fault.is_none() && self.live.manual;
        let pages = document && !self.doc.pages.is_empty();
        let text = self.can_read();
        let code = self.mode == Mode::Code && self.fault.is_none() && self.live.code.is_some();
        if !(self.fault.is_some() || manual || pages || text || code) {
            return Ok(());
        }
        let line = Flex::row().gap(Space::S8).main(MainAlign::Center);
        let row = self.ui.add(parent, line.wrap())?;
        if self.fault.is_some() {
            self.nodes.retry = self.order(row, "camera.retry", Primary)?;
        }
        if manual {
            self.nodes.auto = self.order(row, "camera.auto", Plain)?;
        }
        if text {
            self.nodes.text = self.order(row, "camera.text", Plain)?;
        }
        if pages {
            self.nodes.discard = self.order(row, "camera.discard", Plain)?;
            let (finish, look) = match self.waits() {
                true => ("camera.finish.now", Plain),
                false => ("camera.finish", Primary),
            };
            self.nodes.finish = self.order(row, finish, look)?;
        }
        if code {
            self.build_code(row)?;
        }
        Ok(())
    }

    /// What the round button does now, with its look (`None`: there is none).
    fn button(&self) -> Option<(&'static str, ShutterLook)> {
        if self.fault.is_some() {
            return None;
        }
        Some(match self.mode {
            Mode::Photo if self.set.due.is_some() => ("camera.timer.stop", ShutterLook::Stop),
            Mode::Photo => ("camera.shoot", ShutterLook::Photo),
            Mode::Video if self.rec.is_some() => ("camera.stop", ShutterLook::Stop),
            Mode::Video => ("camera.record", ShutterLook::Record),
            Mode::Document => ("camera.scan", ShutterLook::Photo),
            Mode::Code => return None,
        })
    }

    /// The last line: the round button in the middle of `width`, the last picture before it,
    /// the next camera after it – and in a roomy window zoom and self-timer on both sides.
    fn build_button(&mut self, parent: NodeId, width: f32, roomy: bool) -> Result<(), UiError> {
        let Some((key, look)) = self.button() else {
            return Ok(());
        };
        let line = Flex::row().gap(Space::S8);
        let row = self.ui.add(parent, line)?;
        // both sides equally wide, so that the button stands in the middle
        let side = (width - SHUTTER) / 2.0 - Space::S8.points();
        let side = Sizing::width(side.max(0.0));
        let apart = line.main(MainAlign::SpaceBetween);
        let before = self.ui.add_sized(row, apart, side)?;
        let last = self.ui.add(before, line)?;
        self.build_last(last, roomy)?;
        let brick = Brick::new(BrickKind::Shutter(look), Label::key(key));
        let shoot = self.ui.add(row, brick)?;
        // no page is added to a document that is about to be written
        self.ui.set_disabled(shoot, self.waits())?;
        self.nodes.shoot = Some(shoot);
        let after = self.ui.add_sized(row, apart, side)?;
        let look = self.ui.add(after, line)?;
        if roomy {
            self.build_zoom(before)?;
            self.build_look(look)?;
        }
        self.build_next(after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_follows_the_window() {
        let of = |w, h| Form::of(Size::new(w, h));
        assert_eq!(of(1440.0, 900.0), Form::Roomy);
        assert_eq!(of(900.0, 600.0), Form::Roomy);
        assert_eq!(of(640.0, 480.0), Form::Narrow);
        assert_eq!(of(360.0, 760.0), Form::Narrow);
        assert_eq!(of(300.0, 400.0), Form::Narrow, "small, but upright");
        assert_eq!(of(760.0, 360.0), Form::Low);
        assert_eq!(of(1200.0, 400.0), Form::Low);
    }
}
