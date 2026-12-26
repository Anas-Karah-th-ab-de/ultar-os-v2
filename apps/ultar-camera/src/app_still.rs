//! The text of the sheet on the picture itself (OFFEN-PLAN 5.17, boards CompactCameraText and
//! CameraText): "Read text" keeps the picture that is shown now. Every line that was read has its
//! frame where it lies on the sheet, also on one that lies slanted; a tap copies it, dragging marks
//! words ([`ultar_textscan::Pick`]). A narrow bar – below the picture on a phone, above it in a
//! window – copies all of the text or what is marked; the picture stays whole.

use crate::app::{CameraApp, Wish};
use crate::app_bar::Form;
use crate::frame::{self, Frame};
use crate::scan::{self, Plane, Quad, Tone};
use std::time::{Duration, Instant};
use ultar_textscan::pick::{Look, Place};
use ultar_textscan::{Pick, Picked, Scan, State, TextError};
use ultar_ui::canvas::Canvas;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{motion, ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, PixelArea, Progress, Text};
use ultar_ui::Point;

/// So long the bar says that something was copied.
const SAID: Duration = Duration::from_millis(motion::TOAST as u64);

/// A button of the bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Press {
    /// Copy what is marked, or everything.
    Copy,
    /// The same as a table (rows and tab-separated cells).
    Table,
    /// Read the picture again (it could not be read just now).
    Again,
    /// Back to the camera.
    Close,
}

/// The picture that stands still, and where the page that is read lies on it.
struct Still {
    frame: Frame,
    quad: Option<Quad>,
    plane: Plane,
}

/// The text of the sheet the camera showed.
#[derive(Default)]
pub(crate) struct Sheet {
    pub(crate) scan: Scan,
    pick: Pick,
    /// It is looked at.
    still: Option<Still>,
    nodes: Vec<(NodeId, Press)>,
    /// What the bar says.
    says: Option<NodeId>,
    /// What was copied just now, and since when the bar says so.
    copied: Option<(Label, Instant)>,
}

impl Sheet {
    /// Whether the still picture is shown instead of the camera's.
    pub(crate) fn open(&self) -> bool {
        self.still.is_some()
    }

    fn node(&self, press: Press) -> Option<NodeId> {
        let found = self.nodes.iter().find(|(_, p)| *p == press);
        found.map(|(n, _)| *n)
    }

    fn press(&self, node: Option<NodeId>) -> Option<Press> {
        let found = self.nodes.iter().find(|(n, _)| Some(*n) == node);
        found.map(|(_, p)| *p)
    }

    /// Takes the answer if it is there; `true`: the bar and the picture are to be built again.
    pub(crate) fn poll(&mut self) -> bool {
        if !self.scan.poll() {
            return false;
        }
        self.pick.set(self.scan.lines());
        self.open()
    }

    /// The buttons there are now, the one that is meant first.
    fn buttons(&self) -> Vec<(Press, &'static str, ButtonVariant)> {
        use ButtonVariant::{Plain, Primary, Quiet};
        let mut all = Vec::new();
        match self.scan.state() {
            State::Failed(TextError::Busy | TextError::Failed) => {
                all.push((Press::Again, "textscan.again", Primary));
            }
            State::Failed(_) => {}
            State::Lines(lines) if lines.is_empty() => {}
            // (while it is read they wait: the picture keeps its place when they can be pressed)
            _ => {
                all.push((Press::Copy, self.copies(), Primary));
                all.push((Press::Table, "textscan.table", Plain));
            }
        }
        all.push((Press::Close, "textscan.close", Quiet));
        all
    }

    /// The word on the button that copies.
    fn copies(&self) -> &'static str {
        match self.pick.marked() {
            0 => "textscan.copy_all",
            _ => "textscan.copy",
        }
    }

    /// What the bar says; `true`: it has a line for it (two on a phone), however long it is.
    fn says(&self) -> (Label, bool) {
        let count = |key, n: usize| Label::key_count(key, "count", n as i64);
        if let Some((said, _)) = &self.copied {
            return (said.clone(), true);
        }
        match (self.scan.state(), self.pick.marked()) {
            (State::Off | State::Reading, _) => (Label::key("textscan.reading"), true),
            (State::Failed(e), _) => (Label::key(e.key()), false),
            (State::Lines(l), _) if l.is_empty() => (Label::key("textscan.none"), false),
            (State::Lines(l), 0) => (count("textscan.found.mark", l.len()), true),
            (State::Lines(_), n) => (count("textscan.marked", n), true),
        }
    }

    /// The same as a text of the bar.
    fn said(&self, wide: bool) -> Text {
        let (says, short) = self.says();
        let (size, few) = match wide {
            true => (TypeSize::S15, Overflow::Ellipsis),
            false => (TypeSize::S13, Overflow::Lines(2)),
        };
        let overflow = if short { few } else { Overflow::Wrap };
        let text = Text::new(says).spec(TextSpec::new(size).overflow(overflow));
        text.color(ColorRole::TextMuted).live()
    }
}

/// That `text` was copied; one line is said, so that it is heard which one it was.
fn copied(text: &str) -> Label {
    match text.contains('\n') {
        false => Label::key_with("textscan.copied.text", &[("text", text)]),
        true => Label::key("textscan.copied"),
    }
}

impl CameraApp {
    /// "Read text": the picture stands still, the sheet on it is read, straightened like a page.
    pub(crate) fn read_sheet(&mut self) -> Result<(), UiError> {
        let (Some(frame), quad) = (self.live.frame.clone(), self.live.quad) else {
            return Ok(());
        };
        let plane = quad.and_then(|q| Plane::of(&q)).unwrap_or(Plane::WHOLE);
        self.doc.sheet.still = Some(Still { frame, quad, plane });
        self.read_still()
    }

    /// Has the still picture read (again).
    fn read_still(&mut self) -> Result<(), UiError> {
        let sheet = &mut self.doc.sheet;
        if let Some(Still { frame, quad, .. }) = &sheet.still {
            let (frame, quad) = (frame.clone(), *quad);
            let page = move || scan::page(&frame, quad, Tone::Color);
            sheet
                .scan
                .start(move || Some(crate::app_text::shot(page())));
        }
        sheet.pick.clear();
        sheet.copied = None;
        self.rebuild()
    }

    /// Back to the camera.
    fn close_still(&mut self) -> Result<(), UiError> {
        let sheet = &mut self.doc.sheet;
        sheet.scan.stop();
        sheet.pick.clear();
        (sheet.still, sheet.copied) = (None, None);
        self.rebuild()?;
        self.nodes.text.map_or(Ok(()), |node| self.ui.focus(node))
    }

    /// The still picture with its bar; `focused`: what had the keyboard before.
    pub(crate) fn build_still(&mut self, focused: Option<NodeId>) -> Result<(), UiError> {
        let focused = self.doc.sheet.press(focused);
        self.doc.sheet.nodes.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        let (root, form) = (self.ui.root(), Form::of(self.ui.size()));
        if form == Form::Roomy {
            self.still_bar(root, true)?;
        }
        let area = PixelArea::new(Label::key("camera.text.title"));
        let picture = self.ui.add_sized(root, area, Sizing::grow(1))?;
        self.nodes.picture = Some(picture);
        if form != Form::Roomy {
            self.still_bar(root, form == Form::Low)?;
        }
        self.draw_still()?;
        // the keys are the picture's from the start: with them every line is reached
        let node = focused.and_then(|press| self.doc.sheet.node(press));
        self.ui.focus(node.unwrap_or(picture))
    }

    /// What is said and what can be done: in one row (`wide`), or what is said with "Close" and
    /// below it the other buttons, which share the width. What is said and the word on a button
    /// change with the marks; the height of the bar does not, so that the picture keeps its place
    /// under the hand.
    fn still_bar(&mut self, parent: NodeId, wide: bool) -> Result<(), UiError> {
        let sheet = &mut self.doc.sheet;
        let (buttons, reading) = (sheet.buttons(), sheet.scan.reading());
        let row = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
        let (top, below) = if wide {
            let bar = self.ui.add(parent, row.padding(Padding::all(Space::S8)))?;
            (bar, bar)
        } else {
            let both = Flex::column().gap(Space::S8).cross(CrossAlign::Stretch);
            let both = both.padding(Padding::symmetric(Space::S12, Space::S8));
            let both = self.ui.add(parent, both)?;
            let top = self.ui.add(both, row)?;
            let below = buttons.len() > 1;
            (top, if below { self.ui.add(both, row)? } else { top })
        };
        let column = Flex::column().gap(Space::S4).cross(CrossAlign::Stretch);
        let column = self.ui.add_sized(top, column, Sizing::grow(1))?;
        sheet.says = Some(self.ui.add(column, sheet.said(wide))?);
        if reading {
            let progress = Progress::new(Label::key("textscan.reading"));
            self.ui.add(column, progress)?;
        }
        for (press, key, variant) in buttons {
            let button = Button::new(Label::key(key)).variant(variant);
            let node = match press {
                Press::Close => self.ui.add(top, button)?,
                _ if wide => self.ui.add(top, button)?,
                _ => self.ui.add_sized(below, button, Sizing::grow(1))?,
            };
            self.ui
                .set_disabled(node, reading && press != Press::Close)?;
            sheet.nodes.push((node, press));
        }
        Ok(())
    }

    /// Where the point `pos` of the window lies on the page that was read.
    fn still_place(&mut self, pos: Point) -> Option<Place> {
        let (x, y, w, h) = self.place()?;
        let scale = self.ui.env().scale;
        let still = self.doc.sheet.still.as_ref()?;
        let fit = frame::fit((still.frame.w, still.frame.h), (w, h));
        let per = still.frame.w as f32 / fit.w.max(1) as f32;
        let on = |pos: Point| {
            let px = ((pos.x - x) * scale - fit.x as f32) * per;
            let py = ((pos.y - y) * scale - fit.y as f32) * per;
            still.plane.under((px, py))
        };
        let (here, beside) = (on(pos), on(Point::new(pos.x + 1.0, pos.y)));
        Some(Place {
            pos,
            on: here,
            per: (here.0 - beside.0).hypot(here.1 - beside.1),
        })
    }

    /// Draws the still picture with the frames of its lines and what is marked, and says the lines
    /// to a screen reader.
    fn draw_still(&mut self) -> Result<(), UiError> {
        let (Some(node), Some((x, y, w, h))) = (self.nodes.picture, self.place()) else {
            return Ok(());
        };
        let scale = self.ui.env().scale;
        let middle = Point::new(x + w as f32 / scale / 2.0, y + h as f32 / scale / 2.0);
        let per = self.still_place(middle).map_or(1.0, |at| at.per);
        let Some(still) = self.doc.sheet.still.as_ref() else {
            return Ok(());
        };
        let palette = self.ui.env().palette();
        let colour = |role| {
            let c = palette.get(role);
            [c.r, c.g, c.b]
        };
        let (frame, area) = (&still.frame, (w, h));
        let mut data = frame::render(frame, area, colour(ColorRole::Ground));
        let fit = frame::fit((frame.w, frame.h), area);
        let larger = fit.w as f32 / frame.w as f32;
        let place = |p: (f32, f32)| {
            let (px, py) = still.plane.on(p);
            (fit.x as f32 + px * larger, fit.y as f32 + py * larger)
        };
        let look = Look {
            accent: colour(ColorRole::Accent),
            scale,
            per,
        };
        let pick = &self.doc.sheet.pick;
        pick.paint(&mut data, area, look, place);
        let said = pick.said(|p| {
            let (px, py) = place(p);
            (px / scale, py / scale)
        });
        let canvas = Canvas::from_bgrx(w, h, data).map_err(|_| UiError::InvalidSize)?;
        self.ui.set_picture(node, canvas)?;
        let said = Some(said).filter(|said| !said.lines.is_empty());
        self.ui.set_picture_text(node, said)
    }

    /// Carries out what a tap, a mark or a key asked for.
    fn picked(&mut self, picked: Option<Picked>) -> Result<(), UiError> {
        let copied = match picked {
            None => return Ok(()),
            Some(Picked::Marks) => None,
            Some(Picked::Copy(text)) => {
                let said = copied(&text);
                self.wish = Some(Wish::Copy(text));
                Some((said, Instant::now()))
            }
        };
        self.doc.sheet.copied = copied;
        // only what changed is written anew: the picture keeps its place under the finger
        let sheet = &self.doc.sheet;
        if let Some(node) = sheet.says {
            self.ui.set_label(node, sheet.says().0)?;
        }
        if let Some(node) = sheet.node(Press::Copy) {
            self.ui.set_label(node, Label::key(sheet.copies()))?;
        }
        self.draw_still()
    }

    /// The actions on the still picture; `true`: the action was one of them.
    pub(crate) fn still_action(&mut self, a: &Action) -> Result<bool, UiError> {
        let sheet = &mut self.doc.sheet;
        if !sheet.open() {
            return Ok(false);
        }
        let press = match a.kind {
            // a line the screen reader or the helper pressed
            ActionKind::Selected(i) if Some(a.node) == self.nodes.picture => {
                let picked = sheet.pick.take_line(i);
                return self.picked(picked).map(|()| true);
            }
            ActionKind::Activated => sheet.press(Some(a.node)),
            _ => None,
        };
        let copy = match press {
            Some(Press::Copy) => sheet.pick.text(),
            Some(Press::Table) => sheet.pick.table(),
            Some(Press::Again) => return self.read_still().map(|()| true),
            Some(Press::Close) => return self.close_still().map(|()| true),
            None => return Ok(true),
        };
        self.picked(Some(Picked::Copy(copy))).map(|()| true)
    }

    /// The pointer or one finger on the still picture.
    pub(crate) fn still_pointer(&mut self, event: Event, finger: bool) -> Result<(), UiError> {
        let at = match event {
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } => Some(pos).filter(|pos| self.over_picture(*pos)),
            // (a second finger came: the first is off the window)
            Event::PointerUp { pos, .. } if finger && pos.x < 0.0 => None,
            Event::PointerMove { pos } | Event::PointerUp { pos, .. } => Some(pos),
            Event::PointerLeave => None,
            _ => return Ok(()),
        };
        let Some(pos) = at else {
            self.doc.sheet.pick.give_up();
            return Ok(());
        };
        let Some(at) = self.still_place(pos) else {
            return Ok(());
        };
        let pick = &mut self.doc.sheet.pick;
        let picked = match event {
            Event::PointerUp { .. } => pick.up(at),
            Event::PointerMove { .. } => pick.moved(at).then_some(Picked::Marks),
            _ => {
                pick.down(at, finger, Instant::now());
                None
            }
        };
        self.picked(picked)
    }

    /// What is down on the still picture rests: a long press marks a word.
    pub(crate) fn still_rests(&mut self, now: Instant) -> Result<(), UiError> {
        let sheet = &mut self.doc.sheet;
        let since = |(_, at): &(Label, Instant)| now.saturating_duration_since(*at);
        // what was copied is said as long as a toast would say it: the bar has a line for it, and
        // a toast would lie over its buttons
        let said = sheet.copied.as_ref().is_some_and(|c| since(c) >= SAID);
        let marks = sheet.pick.rest(now) || said;
        self.picked(marks.then_some(Picked::Marks))
    }

    /// A key while the still picture is shown.
    pub(crate) fn still_key(&mut self, key: Key, modifiers: Modifiers) -> Result<(), UiError> {
        match (self.doc.sheet.pick.key(key, modifiers), key) {
            (None, Key::Escape) => self.close_still(),
            (picked, _) => self.picked(picked),
        }
    }
}
