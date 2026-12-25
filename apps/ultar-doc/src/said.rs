//! What the visible part of the document says, line by line, for the screen reader and the
//! helper (`Ui::set_picture_text`): the picture itself is only pixels to them.

use crate::app::App;
use crate::layout::{Layout, LineBox};
use crate::paint::paper_x;
use ultar_ui::geom::Rect;
use ultar_ui::widgets::{PictureLine, PictureText};

/// The words of a line in reading order, its bullet or number first.
fn words(line: &LineBox) -> String {
    let mut pieces: Vec<_> = line.pieces.iter().collect();
    pieces.sort_by_key(|p| p.start);
    let marker = line.marker.iter().flat_map(|m| [m.text.as_str(), " "]);
    marker
        .chain(pieces.iter().map(|p| p.text.as_str()))
        .collect()
}

impl App {
    /// The lines in a view of `w` by `h` pixels. A blank one only where the caret stands.
    pub(crate) fn said(&self, lay: &Layout, (w, h): (f32, f32)) -> PictureText {
        let scale = self.ui.env().scale;
        let (left, top) = (paper_x(lay, w, self.scroll.0), self.scroll.1); // physical
        let caret = self.doc.cursor;
        let at = lay.line_of(&caret);
        let mut said = PictureText::default();
        for (i, placed) in lay.placed.iter().enumerate() {
            let line = placed.line();
            let y = placed.y - top;
            let text = words(line);
            let here = at == Some(i);
            let seen = y + line.h > 0.0 && y < h;
            if !seen || (text.trim().is_empty() && !here) {
                continue;
            }
            if said.lines.len() >= PictureText::MAX_LINES {
                break;
            }
            let x = left + placed.x; // physical
            let place = Rect::new(x / scale, y / scale, lay.col_w / scale, line.h / scale);
            said.lines.push(PictureLine {
                text,
                note: String::new(),
                rect: place,
            });
            if here {
                let marker = line.marker.as_ref();
                let before = marker.map_or(0, |m| m.text.chars().count() + 1);
                let ch = before + caret.ch.clamp(line.start, line.end) - line.start;
                said.caret = Some((said.lines.len() - 1, ch, ch));
            }
        }
        said
    }
}
