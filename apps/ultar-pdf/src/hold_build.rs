//! What the window shows of the picked thing (`hold.rs`): its buttons in the edit bar, its
//! frame with the handles on the page, and – while it is moved – its picture on the way.

use crate::app::App;
use crate::hold::What;
use crate::raster::{Buf, Rgba};
use crate::state::rect_to_px;
use ultar_office::pdfedit::{FieldId, PieceKind};
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, Text};

/// The buttons of the picked thing.
#[derive(Default)]
pub(crate) struct HeldNodes {
    /// "Read", "Fill in" or "Sign".
    pub act: Option<NodeId>,
    pub larger: Option<NodeId>,
    pub smaller: Option<NodeId>,
    pub remove: Option<NodeId>,
    pub done: Option<NodeId>,
}

/// Half a handle's side, the frame's thickness (logical pixels).
const HANDLE: f32 = 5.0;
const FRAME: f32 = 2.0;

fn plain(key: &str) -> Button {
    Button::new(Label::key(key)).variant(ButtonVariant::Plain)
}

impl App {
    /// The name of the picked thing: what it is, or the field's own name.
    fn held_label(&self, id: FieldId, what: What) -> Label {
        let marks = &self.doc.marks;
        let named = |name: Option<&String>, key: &str| match name.filter(|n| !n.is_empty()) {
            Some(n) => Label::name(n),
            None => Label::key(key),
        };
        match what {
            What::Piece(PieceKind::Note) => Label::key("pdf.edit.note"),
            What::Piece(PieceKind::Ink) => Label::key("pdf.held.ink"),
            What::Piece(PieceKind::Shape) => Label::key("pdf.held.shape"),
            What::Piece(PieceKind::Text) => Label::key("pdf.held.text"),
            What::Piece(PieceKind::Stamp) => Label::key("pdf.held.stamp"),
            What::Field => {
                let field = marks.fields.iter().find(|f| f.id == id);
                named(field.map(|f| &f.name), "pdf.edit.field")
            }
            What::Signature => {
                let field = marks.signatures.iter().find(|s| s.id == id);
                named(field.map(|s| &s.name), "pdf.sign.field")
            }
        }
    }

    /// The buttons of the picked thing in the edit bar.
    pub(crate) fn held_buttons(&mut self, bar: NodeId) -> Result<(), UiError> {
        let Some(h) = self.edit.held.clone() else {
            return Ok(());
        };
        let name = self.held_label(h.id, h.what);
        self.ui.add(bar, Text::new(name))?;
        let act = match h.what {
            What::Field => Some("pdf.held.fill"),
            What::Signature => Some("pdf.edit.digital"),
            // an attached file has no text to read
            What::Piece(_) => {
                let mut notes = self.doc.marks.notes.iter();
                notes.any(|n| n.id == Some(h.id)).then_some("pdf.held.read")
            }
        };
        let busy = self.edit.busy();
        let ui = &mut self.ui;
        let mut n = HeldNodes::default();
        if let Some(key) = act {
            let id = ui.add(bar, plain(key))?;
            ui.set_disabled(id, busy)?;
            n.act = Some(id);
        }
        if h.resizable() {
            n.smaller = Some(ui.add(bar, plain("pdf.held.smaller"))?);
            n.larger = Some(ui.add(bar, plain("pdf.held.larger"))?);
        }
        if h.movable() {
            let id = ui.add(bar, plain("pdf.edit.remove"))?;
            ui.set_disabled(id, busy)?;
            n.remove = Some(id);
        }
        n.done = Some(ui.add(bar, plain("pdf.edit.done"))?);
        self.nodes.edit.held = n;
        Ok(())
    }

    /// A click on one of these buttons; `false`: none of them.
    pub(crate) fn held_click(&mut self, node: Option<NodeId>) -> Result<bool, UiError> {
        let n = &self.nodes.edit.held;
        if node.is_none() {
            return Ok(false);
        }
        if node == n.act {
            self.hold_use()?;
        } else if node == n.larger {
            self.hold_size(1)?;
        } else if node == n.smaller {
            self.hold_size(-1)?;
        } else if node == n.remove {
            self.hold_delete()?;
        } else if node == n.done {
            self.hold_none();
            self.rebuild()?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// The picked thing over its page: while the page's picture still has it elsewhere, its
    /// pixels where it is now; then the frame, with handles where the size can be changed.
    pub(crate) fn paint_held(&self, buf: &mut Buf, page: usize, (ox, oy): (i32, i32)) {
        let size = self.doc.sizes.get(page).copied();
        let held = self.edit.held.as_ref();
        let (Some(h), Some(size)) = (held.filter(|h| h.page == page && self.edit.bar), size) else {
            return;
        };
        let px = |r: [f32; 4]| {
            let r = (r[0], r[1], r[2], r[3]);
            let (l, t, e, b) = rect_to_px(r, size, self.view.scale, self.view.rot);
            let at = |o: i32, v: f32| o + v.round() as i32;
            (at(ox, l), at(oy, t), at(ox, e), at(oy, b))
        };
        let (l, t, e, b) = px(h.rect);
        if h.rect != h.drawn {
            let (l0, t0, e0, b0) = px(h.drawn);
            let piece = buf.part(l0, t0, e0 - l0, b0 - t0);
            let (paper, night) = (buf.paper(self.edit.night), self.edit.night);
            buf.blend(l0, t0, e0, b0, Rgba(paper.0, paper.1, paper.2, 170));
            buf.over((l, t, e - l, b - t), &piece, night);
        }
        let palette = self.ui.env().palette();
        let (accent, on) = (
            palette.get(ColorRole::Accent),
            palette.get(ColorRole::OnAccent),
        );
        let colour = |c: ultar_ui::color::Color| Rgba(c.r, c.g, c.b, 255);
        let s = self.ui.env().scale;
        let f = (FRAME * s).round().max(1.0) as i32;
        buf.frame(l - f, t - f, e + f, b + f, f, colour(accent));
        if !h.resizable() {
            return;
        }
        let r = (HANDLE * s).round() as i32;
        for (x, y) in [(l, t), (e, t), (l, b), (e, b)] {
            buf.blend(x - r, y - r, x + r, y + r, colour(on));
            let i = r - f.min(r - 1);
            buf.blend(x - i, y - i, x + i, y + i, colour(accent));
        }
    }
}
