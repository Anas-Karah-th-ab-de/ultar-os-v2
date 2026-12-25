//! Toast: a short message at the bottom of the surface that goes away by itself (status,
//! never an alert). It may offer one action. Shown with `Ui::show_toast`.

use super::style;
use super::{Label, MeasureCx, PaintCx, Tone};
use crate::geom::{Rect, Size};
use crate::icon::{IconId, QuarterTurns};
use crate::paint::Painter;
use crate::paint::TextSpec;
use crate::text::{Overflow, TextAlign, Weight};
use crate::tokens::{size, ColorRole, Radius, Space};
use ultar_i18n::Direction;

/// Most toasts visible at once; a further one replaces the oldest.
pub const MAX_TOASTS: usize = 3;

/// A toast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    /// Identifier reported in `ToastAction` and `ToastClosed` (chosen by the application).
    pub id: u32,
    /// The meaning (icon and spoken name).
    pub tone: Tone,
    /// The message: one line, or two in a taller toast when it is longer.
    pub message: Label,
    /// The label of the action button. A toast with an action stays `motion.toast_action`
    /// instead of `motion.toast`, longer while the pointer or the keyboard is on it.
    pub action: Option<Label>,
}

const PAD: Space = Space::S12;
const GAP: Space = Space::S8;
const EDGE: Space = Space::S16;
/// Width of a toast (boards and toolkit: `size.toast_width`), less on a narrow surface.
const MAX_W: f32 = size::TOAST_WIDTH;
/// The message. Who or what it is about often stands at its end: a second line shows it.
const MESSAGE: TextSpec = style::CONTROL_TEXT.overflow(Overflow::Lines(2));

/// Where a shown toast and its parts are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ToastView {
    pub(crate) rect: Rect,
    pub(crate) action: Option<Rect>,
    pub(crate) close: Rect,
}

/// A button of a toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ToastPart {
    /// The action button.
    Action,
    /// The close button.
    Close,
}

impl ToastView {
    /// The button under `pos`.
    pub(crate) fn part_at(&self, pos: crate::geom::Point) -> Option<ToastPart> {
        if self.action.is_some_and(|r| r.contains(pos)) {
            Some(ToastPart::Action)
        } else if self.close.contains(pos) {
            Some(ToastPart::Close)
        } else {
            None
        }
    }
}

impl Toast {
    /// A toast with a message.
    pub fn new(id: u32, tone: Tone, message: Label) -> Toast {
        Toast {
            id,
            tone,
            message,
            action: None,
        }
    }

    /// The same toast with an action button.
    pub fn action(mut self, action: Label) -> Toast {
        self.action = Some(action);
        self
    }

    /// Geometry of the toast whose lower edge is at `bottom`, and that of the next one above it.
    pub(crate) fn view(
        &self,
        cx: &mut MeasureCx<'_>,
        surface: Size,
        bottom: Option<f32>,
    ) -> (ToastView, f32) {
        let width = MAX_W.min(surface.w - 2.0 * EDGE.points()).max(0.0);
        let x = (surface.w - width) / 2.0;
        let direction = cx.env.direction;
        let mut inner = style::inset_inline(Rect::new(x, 0.0, width, 0.0), PAD);
        let target = cx.mode.min_target();
        let close = style::take_end(&mut inner, target, direction);
        // Boards ("Bricks"): the parts 8 apart, the action button padded 8 on each side.
        style::take_end(&mut inner, GAP.points(), direction);
        let action = self.action.as_ref().map(|label| {
            let width = cx.text_size(label, style::BUTTON_TEXT, None).w + 2.0 * GAP.points();
            let slot = style::take_end(&mut inner, width, direction);
            style::take_end(&mut inner, GAP.points(), direction);
            slot
        });
        style::take_start(&mut inner, size::ICON + GAP.points(), direction);
        let text = cx.text_size(&self.message, MESSAGE, Some(inner.w.max(0.0)));
        let height = target.max(text.h) + 2.0 * Space::S8.points();
        let bottom = bottom.unwrap_or(surface.h - EDGE.points());
        let rect = Rect::new(x, bottom - height, width, height);
        let button = |slot: Rect| {
            let y = rect.y + (height - target) / 2.0;
            Rect::new(slot.x, y, slot.w, target)
        };
        let (close, action) = (button(close), action.map(button));
        let view = ToastView {
            rect,
            action,
            close,
        };
        (view, rect.y - GAP.points())
    }

    /// Paints the toast; `focus` is its button with the keyboard focus.
    pub(crate) fn paint(
        &self,
        p: &mut Painter<'_>,
        cx: &PaintCx<'_>,
        view: &ToastView,
        focus: Option<ToastPart>,
    ) {
        p.shadow(view.rect, Some(Radius::Card));
        let (bg, tone, border) = (
            p.color(ColorRole::Raised),
            p.color(self.tone.role()),
            p.hairline(),
        );
        p.fill(view.rect, Some(Radius::Card), bg);
        p.stroke(view.rect, Some(Radius::Card), border, tone);
        let direction: Direction = p.env().direction;
        let mut inner = style::inset_inline(view.rect, PAD);
        let used = view.close.w + view.action.map_or(0.0, |a| a.w + GAP.points()) + GAP.points();
        style::take_end(&mut inner, used, direction);
        let slot = style::take_start(&mut inner, size::ICON, direction);
        style::take_start(&mut inner, GAP.points(), direction);
        p.icon(self.tone.icon(), slot, size::ICON, QuarterTurns::None, tone);
        let text = p.color(ColorRole::Text);
        style::draw_label(p, cx, &self.message, MESSAGE, inner, TextAlign::Start, text);
        if let (Some(rect), Some(label)) = (view.action, &self.action) {
            let accent = p.color(ColorRole::AccentText);
            let spec = style::CONTROL_TEXT.weight(Weight::Semibold);
            style::draw_label(p, cx, label, spec, rect, TextAlign::Center, accent);
        }
        // Boards ("Bricks"): the close button in `text`, like every icon button.
        let edge = size::ICON_SMALL;
        p.icon(IconId::Close, view.close, edge, QuarterTurns::None, text);
        let ring = match focus {
            Some(ToastPart::Action) => view.action,
            Some(ToastPart::Close) => Some(view.close),
            None => None,
        };
        if let Some(rect) = ring {
            style::focus_ring(p, rect, Radius::Card);
        }
    }
}
