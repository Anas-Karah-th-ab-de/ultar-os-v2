//! The helper's figure (HELFER-AYO-PLAN: "eine eigene Figur, nicht das Logo"): a round body
//! in the accent colour with two eyes, above every window of the desktop. How it looks says
//! how the helper is – resting, at work (a turning ring in the info colour), waiting for the person (a ring in
//! the warning colour, a shape and not only a colour: the eyes look up), incognito or off
//! (quiet body, closed eyes). Operated like a button; geometry and colours from the tokens.

use super::style::{self, Visual};
use super::PaintCx;
use crate::geom::{Rect, Size};
use crate::paint::Painter;
use crate::tokens::{ColorRole, Radius, Space};

/// How the helper is, as its figure shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FigureMood {
    /// Ready for a question.
    #[default]
    Rest,
    /// At a request.
    Working,
    /// A step waits for the person (the system dialog asks).
    Waiting,
    /// Incognito: nothing is kept, it sees nothing.
    Incognito,
    /// The helper's service does not run.
    Off,
}

/// Edge of the figure: touch-sized with room for its ring.
pub const EDGE: f32 = 56.0;

/// Natural size.
pub(super) fn measure() -> Size {
    Size::new(EDGE, EDGE)
}

/// Paints the figure into `rect`.
pub(super) fn paint(
    p: &mut Painter<'_>,
    cx: &PaintCx<'_>,
    rect: Rect,
    v: &Visual,
    mood: FigureMood,
) {
    let ring = Space::S4.points();
    let body = Rect::new(
        rect.x + ring,
        rect.y + ring,
        (rect.w - 2.0 * ring).max(0.0),
        (rect.h - 2.0 * ring).max(0.0),
    );
    let quiet = matches!(mood, FigureMood::Incognito | FigureMood::Off);
    let (fill, eyes) = if quiet {
        (ColorRole::Raised, ColorRole::TextMuted)
    } else {
        (ColorRole::Accent, ColorRole::OnAccent)
    };
    if v.hovered || v.pressed {
        // a halo like a button's hover, around the body
        let halo = p.color(style::neutral_background(v));
        p.fill(rect, Some(Radius::Round), halo);
    }
    let color = p.color(fill);
    p.fill(body, Some(Radius::Round), color);
    if quiet {
        let border = p.color(ColorRole::ControlBorder);
        p.stroke(body, Some(Radius::Round), p.hairline(), border);
    }
    match mood {
        FigureMood::Working => {
            // the helper's working light (plan: "Agent cyan"), apart from the accent body
            let info = p.color(ColorRole::Info);
            p.spinner(rect, cx.spin, info);
        }
        FigureMood::Waiting => {
            let warn = p.color(ColorRole::Warning);
            p.stroke(rect, Some(Radius::Round), 2.0 * p.hairline(), warn);
        }
        _ => {}
    }
    paint_eyes(p, body, mood, p.color(eyes));
}

/// Two eyes: upright pills, looking up while waiting, closed lines when quiet.
fn paint_eyes(p: &mut Painter<'_>, body: Rect, mood: FigureMood, color: crate::color::Color) {
    let w = (body.w / 8.0).max(2.0);
    let gap = body.w / 5.0;
    let cx = body.x + body.w / 2.0;
    let (h, top) = match mood {
        FigureMood::Incognito | FigureMood::Off => (w / 2.0, body.y + body.h * 0.46),
        FigureMood::Waiting => (body.h / 4.0, body.y + body.h * 0.26),
        FigureMood::Rest | FigureMood::Working => (body.h / 4.0, body.y + body.h * 0.34),
    };
    for x in [cx - gap / 2.0 - w, cx + gap / 2.0] {
        p.fill(Rect::new(x, top, w, h), Some(Radius::Round), color);
    }
}
