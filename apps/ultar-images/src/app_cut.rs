//! Cutting a part out of the picture (part of [`crate::app::ImagesApp`]): a frame with thirds
//! over the whole picture, pulled at its corners and edges or moved with the pointer, a finger
//! or the arrows, free or in a fixed proportion. The file stays as it is: the cut picture is
//! saved as a new file (`app_files`), "Undo" (Ctrl+Z) brings back what was cut away, and
//! whoever leaves it is asked (`app_leave`).

use crate::app::{ImagesApp, Shown};
use crate::app_play::Playing;
use crate::crop::{self, Frame, Grip, Ratio};
use crate::decode::Picture;
use crate::view::{View, Zoom};
use std::sync::Arc;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, Select, Text, Toast, Tone};
use ultar_ui::Point;

/// Id of the toast that offers "Undo".
const TOAST: u32 = 4;
/// From how far a corner or an edge is held (points): with the pointer, with a finger.
const POINTER_REACH: f32 = 12.0;
const FINGER_REACH: f32 = 24.0;
/// Room around the picture for the corners at its edges (points).
const ROOM: f32 = 24.0;
/// A small picture is shown larger while it is cut, up to so many window pixels per pixel.
const LARGEST: f32 = 8.0;
/// One press of an arrow moves the frame by so many window pixels.
const STEP: f32 = 8.0;

/// A button of the cutting bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutCommand {
    /// Leave the picture as it is.
    Cancel,
    /// A quarter turn clockwise.
    Turn,
    /// The frame around the whole picture again.
    Whole,
    /// Cut.
    Apply,
}

/// The frame while a part is cut out.
pub(crate) struct Cutting {
    frame: Frame,
    ratio: Ratio,
    /// What is held, the frame as it was then, and where in the window.
    hold: Option<(Grip, Frame, Point)>,
    /// The view before (and after, when nothing is cut).
    before: View,
    buttons: Vec<(NodeId, CutCommand)>,
    ratios: Option<NodeId>,
    /// The text that names the frame's size.
    size: Option<NodeId>,
}

/// The picture before a cut.
struct Before {
    picture: Arc<Picture>,
    view: View,
    playing: Option<Playing>,
    number: u64,
}

/// The cuts of the open picture.
#[derive(Default)]
pub(crate) struct Changes {
    /// The number of the cut shown (0: the picture as the file has it).
    pub now: u64,
    /// The one that was saved last, or that the person does not want.
    pub saved: u64,
    last: u64,
    before: Vec<Before>,
}

impl Changes {
    /// The picture shown exists nowhere but here.
    pub fn unsaved(&self) -> bool {
        self.now != 0 && self.now != self.saved
    }

    /// The picture shown is a cut one.
    pub fn any(&self) -> bool {
        self.now != 0
    }

    /// There is a cut to take back.
    pub fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }

    /// The picture shown need not be saved (any more).
    pub fn keep(&mut self) {
        self.saved = self.now;
    }
}

impl ImagesApp {
    /// A part is being cut out.
    pub fn cutting(&self) -> bool {
        self.tools.cut.is_some()
    }

    /// The frame in pixels of the picture as it is turned: x, y, width, height.
    pub fn cut_frame(&self) -> Option<(u32, u32, u32, u32)> {
        let frame = self.tools.cut.as_ref()?.frame;
        Some(crop::pixels(frame, self.view.turned(self.size()?)))
    }

    /// The node of a button of the cutting bars.
    pub fn cut_button(&self, command: CutCommand) -> Option<NodeId> {
        let found = self.tools.cut.as_ref()?.buttons.iter();
        found.clone().find(|(_, c)| *c == command).map(|(n, _)| *n)
    }

    /// The list of the proportions.
    pub fn cut_ratios(&self) -> Option<NodeId> {
        self.tools.cut.as_ref()?.ratios
    }

    /// Puts the frame around the whole picture.
    pub(crate) fn start_cut(&mut self) -> Result<(), UiError> {
        let Some(size) = self.size() else {
            return Ok(());
        };
        // the lines of text lie on the picture: they are put away
        self.text.reset();
        self.tools.cut = Some(Cutting {
            frame: crop::whole(self.view.turned(size), None),
            ratio: Ratio::Free,
            hold: None,
            before: self.view,
            buttons: Vec::new(),
            ratios: None,
            size: None,
        });
        self.rebuild()
    }

    /// The frame's size in words.
    fn cut_size(&self) -> Label {
        let (_, _, w, h) = self.cut_frame().unwrap_or_default();
        // (width first in every language: the two numbers go as one piece)
        let size = format!("{w} × {h}");
        Label::key_with("images.cut.size", &[("size", &size)])
    }

    /// The bar above the picture: what is done, and in a wide window all its commands.
    pub(crate) fn cut_top(&mut self, compact: bool) -> Result<(), UiError> {
        if let Some(cut) = &mut self.tools.cut {
            cut.buttons.clear();
        }
        let bar = self.new_bar()?;
        if !compact {
            self.cut_command(bar, CutCommand::Cancel, Sizing::AUTO)?;
        }
        let title = self.group(bar, Space::S8, true)?;
        self.ui.add(title, Text::new(Label::key("images.cut")))?;
        let size = Text::new(self.cut_size()).color(ColorRole::TextMuted);
        let size = self.ui.add(title, size)?;
        if let Some(cut) = &mut self.tools.cut {
            cut.size = Some(size);
        }
        if compact {
            return Ok(());
        }
        self.cut_choice(bar)?;
        for command in [CutCommand::Turn, CutCommand::Whole, CutCommand::Apply] {
            self.cut_command(bar, command, Sizing::AUTO)?;
        }
        Ok(())
    }

    /// A phone's bars below the picture, in reach of the thumb.
    pub(crate) fn cut_bottom(&mut self) -> Result<(), UiError> {
        let bar = self.new_bar()?;
        self.cut_choice(bar)?;
        self.cut_command(bar, CutCommand::Turn, Sizing::grow(1))?;
        self.cut_command(bar, CutCommand::Whole, Sizing::grow(1))?;
        let bar = self.new_bar()?;
        self.cut_command(bar, CutCommand::Cancel, Sizing::grow(1))?;
        self.cut_command(bar, CutCommand::Apply, Sizing::grow(1))
    }

    /// The list of the proportions.
    fn cut_choice(&mut self, bar: NodeId) -> Result<(), UiError> {
        let now = self.tools.cut.as_ref().map_or(Ratio::Free, |c| c.ratio);
        let names = Ratio::ALL.iter().map(|r| Label::key(r.key())).collect();
        let at = Ratio::ALL.iter().position(|r| *r == now);
        let select = Select::new(Label::key("images.ratio"), names).fit();
        let select = self.ui.add(bar, select.selected(at.unwrap_or(0)))?;
        if let Some(cut) = &mut self.tools.cut {
            cut.ratios = Some(select);
        }
        Ok(())
    }

    fn cut_command(
        &mut self,
        bar: NodeId,
        command: CutCommand,
        sizing: Sizing,
    ) -> Result<(), UiError> {
        let (key, variant) = match command {
            CutCommand::Cancel => ("images.cancel", ButtonVariant::Plain),
            CutCommand::Turn => ("images.turn", ButtonVariant::Quiet),
            CutCommand::Whole => ("images.cut.whole", ButtonVariant::Quiet),
            CutCommand::Apply => ("images.cut.apply", ButtonVariant::Primary),
        };
        let button = Button::new(Label::key(key)).variant(variant);
        let node = self.ui.add_sized(bar, button, sizing)?;
        if let Some(cut) = &mut self.tools.cut {
            cut.buttons.push((node, command));
        }
        Ok(())
    }

    /// The whole picture in the area, with room for the corners.
    pub(crate) fn cut_view(&mut self, size: (u32, u32), area: (u32, u32)) {
        let room = 2.0 * ROOM * self.ui.env().scale;
        let (w, h) = self.view.turned(size);
        let fit = |win: u32, pic: u32| (win as f32 - room).max(1.0) / pic.max(1) as f32;
        let factor = fit(area.0, w).min(fit(area.1, h)).min(LARGEST);
        self.view.zoom = Zoom::Factor(factor);
    }

    /// The frame in window pixels of the area.
    fn cut_shown(&self, size: (u32, u32), area: (u32, u32)) -> Option<Frame> {
        let f = self.tools.cut.as_ref()?.frame;
        let (x0, y0) = self.view.over(size, area, (f[0], f[1]));
        let (x1, y1) = self.view.over(size, area, (f[2], f[3]));
        Some([x0, y0, x1, y1])
    }

    /// Draws the frame over the rendered picture.
    pub(crate) fn outline_cut(&self, data: &mut [u8], size: (u32, u32), area: (u32, u32)) {
        let Some(frame) = self.cut_shown(size, area) else {
            return;
        };
        let accent = self.ui.env().palette().get(ColorRole::Accent);
        let colour = [accent.r, accent.g, accent.b];
        crop::paint(data, area, frame, self.ui.env().scale, colour);
    }

    /// The pointer or a finger on the picture while a part is cut out.
    pub(crate) fn cut_event(&mut self, event: Event) -> Result<(), UiError> {
        match event {
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } => self.cut_hold(pos, POINTER_REACH),
            // (a second finger changes nothing)
            Event::TouchDown { pos, .. } if self.cut_held().is_none() => {
                self.cut_hold(pos, FINGER_REACH);
            }
            Event::PointerMove { pos } | Event::TouchMove { pos, .. } => {
                return self.cut_pull(pos);
            }
            Event::PointerUp { .. }
            | Event::PointerLeave
            | Event::TouchUp { .. }
            | Event::TouchCancel { .. } => {
                if let Some(cut) = &mut self.tools.cut {
                    cut.hold = None;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn cut_held(&self) -> Option<(Grip, Frame, Point)> {
        self.tools.cut.as_ref()?.hold
    }

    /// Holds what lies at `pos` of the window: a corner, an edge, or the frame itself.
    fn cut_hold(&mut self, pos: Point, reach: f32) {
        let (Some(size), Some(area), Some(rect)) = (self.size(), self.area(), self.rect()) else {
            return;
        };
        let s = self.ui.env().scale;
        let at = ((pos.x - rect.0) * s, (pos.y - rect.1) * s);
        let Some(shown) = self.cut_shown(size, area) else {
            return;
        };
        let grip = crop::grip(shown, at, reach * s);
        if let Some(cut) = &mut self.tools.cut {
            cut.hold = grip.map(|g| (g, cut.frame, pos));
        }
    }

    /// The hold moved on to `pos`.
    fn cut_pull(&mut self, pos: Point) -> Result<(), UiError> {
        let (Some((grip, start, from)), Some(size), Some(area)) =
            (self.cut_held(), self.size(), self.area())
        else {
            return Ok(());
        };
        let per = self.ui.env().scale / self.view.scale(size, area);
        let by = ((pos.x - from.x) * per, (pos.y - from.y) * per);
        self.cut_to(start, grip, by, size)
    }

    /// The frame is `start` with its `grip` gone by `by` pixels of the picture.
    fn cut_to(
        &mut self,
        start: Frame,
        grip: Grip,
        by: (f32, f32),
        size: (u32, u32),
    ) -> Result<(), UiError> {
        let shown = self.view.turned(size);
        if let Some(cut) = &mut self.tools.cut {
            cut.frame = crop::pulled(start, grip, by, shown, cut.ratio.of(shown));
        }
        self.cut_named()?;
        self.redraw()
    }

    /// The bar names the size of the frame as it is now.
    fn cut_named(&mut self) -> Result<(), UiError> {
        let size = self.cut_size();
        match self.tools.cut.as_ref().and_then(|c| c.size) {
            Some(node) => self.ui.set_label(node, size),
            None => Ok(()),
        }
    }

    /// A key while a part is cut out: Enter cuts, Escape leaves the picture as it is, the
    /// arrows move the frame, with Shift its end corner (with Ctrl by single pixels).
    pub(crate) fn cut_key(&mut self, key: Key, held: Modifiers) -> Result<(), UiError> {
        let by = match key {
            Key::Enter => return self.cut_run(CutCommand::Apply),
            Key::Escape => return self.cut_run(CutCommand::Cancel),
            Key::Char('r' | 'R') if !held.ctrl => return self.cut_run(CutCommand::Turn),
            // the picture is not mirrored in Arabic: an arrow goes where it points
            Key::ArrowLeft => (-1.0, 0.0), // physical
            Key::ArrowRight => (1.0, 0.0), // physical
            Key::ArrowUp => (0.0, -1.0),
            Key::ArrowDown => (0.0, 1.0),
            _ => return Ok(()),
        };
        let (Some(size), Some(area)) = (self.size(), self.area()) else {
            return Ok(());
        };
        let step = if held.ctrl {
            1.0
        } else {
            (STEP / self.view.scale(size, area)).round().max(1.0)
        };
        let end = i8::from(held.shift);
        // an edge alone in a fixed proportion would pull the other side both ways
        let grip = Grip { x: end, y: end };
        let Some(start) = self.tools.cut.as_ref().map(|c| c.frame) else {
            return Ok(());
        };
        self.cut_to(start, grip, (by.0 * step, by.1 * step), size)
    }

    /// An action of the cutting bars or of the "Undo" toast; `false`: not one of them.
    pub(crate) fn cut_action(&mut self, action: &Action) -> Result<bool, UiError> {
        if action.kind == ActionKind::ToastAction(TOAST) {
            self.undo_cut()?;
            return Ok(true);
        }
        let Some(cut) = &mut self.tools.cut else {
            return Ok(false);
        };
        if let ActionKind::Selected(i) = action.kind {
            if cut.ratios == Some(action.node) {
                cut.ratio = Ratio::ALL.get(i).copied().unwrap_or_default();
                self.cut_whole()?;
                return Ok(true);
            }
        }
        let hit = cut.buttons.iter().find(|(n, _)| *n == action.node);
        match hit.copied() {
            Some((_, command)) if action.kind == ActionKind::Activated => {
                self.cut_run(command)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn cut_run(&mut self, command: CutCommand) -> Result<(), UiError> {
        match command {
            CutCommand::Cancel => {
                let before = self.tools.cut.take().map(|c| c.before);
                // (a turn made meanwhile is taken back too)
                self.view = before.unwrap_or(self.view);
                self.rebuild()
            }
            CutCommand::Turn => {
                let Some(size) = self.size() else {
                    return Ok(());
                };
                let high = self.view.turned(size).1 as f32;
                self.view.turn(size);
                if let Some(cut) = &mut self.tools.cut {
                    cut.frame = crop::turned(cut.frame, high);
                }
                self.rebuild()
            }
            CutCommand::Whole => self.cut_whole(),
            CutCommand::Apply => self.apply_cut(),
        }
    }

    /// The frame as large as the proportion allows.
    fn cut_whole(&mut self) -> Result<(), UiError> {
        let shown = self.size().map(|s| self.view.turned(s));
        if let (Some(cut), Some(shown)) = (&mut self.tools.cut, shown) {
            cut.frame = crop::whole(shown, cut.ratio.of(shown));
            cut.hold = None;
        }
        self.rebuild()
    }

    /// Cuts: the part in the frame is the picture now.
    fn apply_cut(&mut self) -> Result<(), UiError> {
        let (Some(cut), Shown::Picture(picture)) = (self.tools.cut.take(), &self.shown) else {
            return Ok(());
        };
        let (picture, turn) = (picture.clone(), self.view.turn);
        let whole = (picture.width, picture.height);
        self.view = View {
            zoom: Zoom::Fit,
            ..self.view
        };
        let part = crop::cut(&picture, turn, cut.frame);
        let Some(part) = part.filter(|p| (p.width, p.height) != whole) else {
            // nothing lies outside the frame (a turn made meanwhile stays)
            return self.rebuild();
        };
        self.take_changed(part, cut.before, "images.cut.done")
    }

    /// The picture is `new` from now on, which `said` tells; "Undo" brings back the one that was
    /// shown, with the view it had (`before`).
    pub(crate) fn take_changed(
        &mut self,
        new: Picture,
        before: View,
        said: &str,
    ) -> Result<(), UiError> {
        let Shown::Picture(picture) = &self.shown else {
            return Ok(());
        };
        let changes = &mut self.tools.changes;
        changes.before.push(Before {
            picture: picture.clone(),
            view: before,
            playing: self.playing.take(),
            number: changes.now,
        });
        changes.last += 1;
        changes.now = changes.last;
        self.serial += 1;
        self.shown = Shown::Picture(Arc::new(new));
        let done = Toast::new(TOAST, Tone::Success, Label::key(said));
        self.ui.show_toast(done.action(Label::key("images.undo")))?;
        self.rebuild()
    }

    /// Takes the last cut back.
    pub(crate) fn undo_cut(&mut self) -> Result<(), UiError> {
        let Some(before) = self.tools.changes.before.pop() else {
            return Ok(());
        };
        self.tools.changes.now = before.number;
        self.text.reset();
        self.serial += 1;
        self.shown = Shown::Picture(before.picture);
        (self.view, self.playing) = (before.view, before.playing);
        self.ui.hide_toast(TOAST);
        self.rebuild()
    }
}
