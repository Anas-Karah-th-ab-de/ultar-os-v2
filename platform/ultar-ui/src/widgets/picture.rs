//! A picture whose pixels the application supplies: the page of a web view, a video or a
//! camera image. The pixels are device pixels drawn 1:1 from the node's top start corner;
//! where they do not reach, the node shows the `surface` colour. The node takes focus (the
//! application forwards keys to what the picture shows while it has the focus) but draws no
//! state of its own.

use super::Label;
use crate::canvas::Canvas;
use crate::geom::Rect;
use crate::paint::Painter;
use crate::tokens::ColorRole;
use std::fmt;
use std::rc::Rc;

/// An application-supplied picture.
#[derive(Clone)]
pub struct PixelArea {
    /// Accessible name (catalog key or data), e.g. the page title.
    pub name: Label,
    /// The current frame; `None` until the application sets one.
    pub(crate) frame: Option<Rc<Canvas>>,
    /// The text the frame shows, when the application says it ([`PictureText`]).
    pub(crate) text: Option<Rc<PictureText>>,
}

/// The text an application drew into a picture itself (the editor, the terminal, a page of a
/// document): a screen reader and the helper read it instead of the pixels
/// ([`crate::ui::Ui::set_picture_text`]). Only what is shown, never the whole file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PictureText {
    /// The lines (or cells of a grid) in reading order.
    pub lines: Vec<PictureLine>,
    /// The caret or selection: the line and the first and last place in characters.
    pub caret: Option<(usize, usize, usize)>,
    /// A line can be pressed: the reader offers it as a button, and its press is reported as
    /// [`crate::event::ActionKind::Selected`] of the picture. (The pointer and fingers are the
    /// application's own.)
    pub press: bool,
}

/// One line of a [`PictureText`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PictureLine {
    /// The text.
    pub text: String,
    /// What it is called where the text alone does not say it (the address of a cell, `B3`);
    /// empty: a line of running text.
    pub note: String,
    /// Where it stands: points from the top left corner of the picture.
    pub rect: Rect,
}

impl PictureText {
    /// Most lines one picture says.
    pub const MAX_LINES: usize = 1024;

    /// Adds a line of running text; an empty one is left out. Returns its number, if it was
    /// added.
    pub fn push(&mut self, text: &str, rect: Rect) -> Option<usize> {
        self.push_cell(text, "", rect)
    }

    /// Adds the content of the cell `note`; an empty one is left out.
    pub fn push_cell(&mut self, text: &str, note: &str, rect: Rect) -> Option<usize> {
        if text.trim().is_empty() || self.lines.len() >= Self::MAX_LINES {
            return None;
        }
        self.lines.push(PictureLine {
            text: text.to_owned(),
            note: note.to_owned(),
            rect,
        });
        Some(self.lines.len() - 1)
    }
}

impl PixelArea {
    /// A picture without a frame yet.
    pub fn new(name: Label) -> PixelArea {
        PixelArea {
            name,
            frame: None,
            text: None,
        }
    }

    /// Width and height of the current frame in device pixels.
    pub fn frame_size(&self) -> Option<(u32, u32)> {
        self.frame.as_ref().map(|f| (f.width(), f.height()))
    }

    pub(crate) fn paint(&self, p: &mut Painter<'_>, rect: Rect) {
        let ground = p.color(ColorRole::Surface);
        p.fill(rect, None, ground);
        if let Some(frame) = &self.frame {
            p.draw_canvas(frame, rect);
        }
    }
}

impl PartialEq for PixelArea {
    fn eq(&self, other: &PixelArea) -> bool {
        let same = match (&self.frame, &other.frame) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        self.name == other.name && same && self.text == other.text
    }
}

impl fmt::Debug for PixelArea {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PixelArea")
            .field("name", &self.name)
            .field("frame", &self.frame_size())
            .finish()
    }
}
