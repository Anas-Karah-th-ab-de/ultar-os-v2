//! What the visible pages say, line by line, for the screen reader and the helper
//! (`Ui::set_picture_text`). A scanned page has no text layer: it stays a picture, and the
//! helper has it read by the text recognition. Of a page that cannot be drawn they hear what the
//! others see, its cross.

use crate::app::App;
use crate::state::rect_to_px;
use ultar_ui::geom::Rect;
use ultar_ui::widgets::{Label, PictureText};

impl App {
    /// The lines in the page area of `vw` by `vh` pixels; `None`: no visible page has any.
    pub(crate) fn said(&self, (vw, vh): (f32, f32)) -> Option<PictureText> {
        let mut said = PictureText::default();
        let (view, scale) = (&self.view, self.ui.env().scale);
        for page in view.layout.visible(view.scroll, vh) {
            let (Some(row), Some(size)) = (view.layout.rows.get(page), self.doc.sizes.get(page))
            else {
                continue;
            };
            let left = view.layout.origin_x(page, vw, view.scroll_x); // physical
            let top = row.y - view.scroll;
            if self.doc.page_failed(page) && self.doc.stale_image(page).is_none() {
                let failed = Label::key("pdf.page.failed");
                let place = Rect::new(left, top, row.w, row.h).scale(1.0 / scale);
                said.push(&failed.resolve(self.ui.translator()), place);
                continue;
            }
            let Some(text) = self.doc.text(page) else {
                continue;
            };
            for (first, last) in text.runs() {
                for b in text.line_boxes(first, last) {
                    let b = (b[0], b[1], b[2], b[3]);
                    let (l, t, r, b) = rect_to_px(b, *size, view.scale, view.rot);
                    let place = Rect::new(left + l, top + t, r - l, b - t); // physical
                    if place.bottom() > 0.0 && place.y < vh {
                        said.push(&text.text(first, last), place.scale(1.0 / scale));
                    }
                }
            }
        }
        (!said.lines.is_empty()).then_some(said)
    }
}
