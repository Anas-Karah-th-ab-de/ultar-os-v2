//! What the visible cells say, for the screen reader and the helper (`Ui::set_picture_text`):
//! each cell with content by its address, and always the active one.

use crate::core::Core;
use crate::frame::Frame;
use ultar_office::sheet::cell_name;
use ultar_ui::geom::Rect;
use ultar_ui::widgets::{PictureLine, PictureText};

/// The cells of `frame`, row by row.
pub fn said(core: &mut Core, frame: &Frame) -> PictureText {
    let mut said = PictureText::default();
    let active = core.sel.active;
    for row in &frame.rows {
        for col in &frame.cols {
            let (r, c) = (row.idx, col.idx);
            let edited = core.edit.as_ref().filter(|e| e.at == (r, c));
            let (text, caret) = match edited {
                Some(edit) => {
                    let before = edit.text.get(..edit.caret).unwrap_or_default();
                    (edit.text.clone(), before.chars().count())
                }
                None => (core.book.shown(r, c).text, 0),
            };
            let here = active == (r, c);
            if text.trim().is_empty() && !here {
                continue;
            }
            if said.lines.len() >= PictureText::MAX_LINES {
                return said;
            }
            said.lines.push(PictureLine {
                text,
                note: cell_name(r, c),
                rect: Rect::new(col.pos, row.pos, col.size, row.size),
            });
            if here {
                said.caret = Some((said.lines.len() - 1, caret, caret));
            }
        }
    }
    said
}
