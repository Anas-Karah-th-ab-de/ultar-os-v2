//! Badge: a short status word or count in a pill; the cap of a key.

use super::style;
use super::{Label, MeasureCx, PaintCx, Tone};
use crate::geom::{Rect, Size};
use crate::icon::{IconId, QuarterTurns};
use crate::paint::{Painter, TextSpec};
use crate::text::{FontRole, TextAlign, Weight};
use crate::tokens::{size, ColorRole, Radius, Space, TypeSize};
use ultar_i18n::Direction;

/// A badge. Its tone is carried by the optional icon and by its text, not by colour alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    /// The text (also the accessible name).
    pub label: Label,
    /// The meaning.
    pub tone: Tone,
    /// Show the tone's icon before the text.
    pub icon: bool,
    /// Another icon in place of the tone's (the tone keeps the colour).
    pub glyph: Option<IconId>,
    /// `true` for a key of the keyboard ([`Badge::key_cap`]).
    pub(crate) key: bool,
}

const PAD: Space = Space::S8;
const HEIGHT: f32 = Space::S24.points();
const ICON_GAP: Space = Space::S4;
const BADGE_TEXT: TextSpec = TextSpec::new(TypeSize::S13).weight(Weight::Semibold);
const KEY_TEXT: TextSpec = TextSpec::new(TypeSize::S13).role(FontRole::Mono);

impl Badge {
    /// A neutral badge.
    pub fn new(label: Label) -> Badge {
        Badge {
            label,
            tone: Tone::Neutral,
            icon: false,
            glyph: None,
            key: false,
        }
    }

    /// The key or keys `keys` as they are printed on the keyboard (board SettingsScreenReader): in
    /// the font of code, from left to right in every language, in the edge of a control.
    pub fn key_cap(keys: &str) -> Badge {
        Badge {
            key: true,
            ..Badge::new(Label::data(keys))
        }
    }

    fn spec(&self) -> TextSpec {
        match self.key {
            true => KEY_TEXT,
            false => BADGE_TEXT,
        }
    }

    /// The same badge with a tone.
    pub fn tone(mut self, tone: Tone) -> Badge {
        self.tone = tone;
        self
    }

    /// The same badge with the tone's icon before the text.
    pub fn with_icon(mut self) -> Badge {
        self.icon = true;
        self
    }

    /// The same badge with `icon` before the text (for a meaning the tone's icon does not
    /// carry, such as "encrypted").
    pub fn with(mut self, icon: IconId) -> Badge {
        self.icon = true;
        self.glyph = Some(icon);
        self
    }

    fn lead(&self) -> f32 {
        if self.icon {
            size::ICON_SMALL + ICON_GAP.points()
        } else {
            0.0
        }
    }

    pub(crate) fn measure(&self, cx: &mut MeasureCx<'_>, avail: f32) -> Size {
        let text = cx.text_size(&self.label, self.spec(), None);
        self.around(text.w, avail)
    }

    /// The size around a text of width `text`.
    fn around(&self, text: f32, avail: f32) -> Size {
        let natural = text + self.lead() + 2.0 * PAD.points();
        Size::new(natural.min(avail).max(HEIGHT), HEIGHT)
    }

    /// Paints the badge at the start of `area`, as wide as it is by itself (inside another widget).
    pub(crate) fn paint_in(&self, p: &mut Painter<'_>, cx: &PaintCx<'_>, area: Rect) {
        let text = self.label.resolve(cx.tr);
        let text = p.layout(&text, self.spec(), None).width / p.env().scale;
        let (size, direction) = (self.around(text.ceil(), area.w), p.env().direction);
        let mut rest = Rect::new(area.x, area.y, area.w, size.h);
        let rect = style::take_start(&mut rest, size.w, direction);
        self.paint(p, cx, rect);
    }

    /// A key: its name in the middle of an edge like a control's.
    fn paint_key(&self, p: &mut Painter<'_>, cx: &PaintCx<'_>, rect: Rect) {
        let (edge, ink) = (p.color(ColorRole::ControlBorder), p.color(ColorRole::Text));
        p.stroke(rect, Some(Radius::Control), p.hairline(), edge);
        let text = self.label.resolve(cx.tr);
        let layout = p.layout_directed(&text, KEY_TEXT, None, Direction::Ltr);
        let height = layout.height / p.env().scale;
        let at = style::centered(rect, Size::new(rect.w, height));
        p.text(&layout, at, TextAlign::Center, ink);
    }

    pub(crate) fn paint(&self, p: &mut Painter<'_>, cx: &PaintCx<'_>, rect: Rect) {
        if self.key {
            return self.paint_key(p, cx, rect);
        }
        // Boards: the control radius, no fill, text and edge in the colour of the tone.
        let (hairline, tone) = (p.hairline(), p.color(self.tone.role()));
        p.stroke(rect, Some(Radius::Control), hairline, tone);
        let direction = p.env().direction;
        let mut inner = style::inset_inline(rect, PAD);
        if self.icon {
            let slot = style::take_start(&mut inner, size::ICON_SMALL, direction);
            style::take_start(&mut inner, ICON_GAP.points(), direction);
            let edge = size::ICON_SMALL;
            p.icon(
                self.glyph.unwrap_or(self.tone.icon()),
                slot,
                edge,
                QuarterTurns::None,
                tone,
            );
        }
        let color = tone;
        let spec = BADGE_TEXT.overflow(crate::text::Overflow::Ellipsis);
        style::draw_label(p, cx, &self.label, spec, inner, TextAlign::Center, color);
    }
}
