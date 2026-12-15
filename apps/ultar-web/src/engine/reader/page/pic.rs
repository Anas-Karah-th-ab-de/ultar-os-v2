//! The picture boxes of a laid page: how large a picture is shown, and the plate that keeps
//! its place while it is on its way.

use crate::media::Picture;
use ultar_ui::geom::Rect;
use ultar_ui::paint::Painter;
use ultar_ui::tokens::ColorRole;

/// What is known of a picture file when its box is fitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    /// Still on its way.
    Pending,
    /// It came: its width and height in its own pixels.
    Size(u32, u32),
    /// It did not come or cannot be shown.
    Gone,
}

/// A picture block on the page.
pub(super) struct Pic {
    /// The file.
    pub src: String,
    /// Where a click leads.
    pub target: Option<String>,
    /// Width and height as the page declares them (0 when it does not).
    declared: (u16, u16),
    /// Width of its box in pixels (while shown).
    pub w: f32,
    /// Height of its box in pixels (while shown).
    pub h: f32,
    /// A box is drawn; else the description stands for the picture.
    pub shown: bool,
}

impl Pic {
    /// The picture at `src` leading to `target`, its size not known yet.
    pub fn new(src: &str, target: Option<&str>, declared: (u16, u16)) -> Pic {
        Pic {
            src: src.to_owned(),
            target: target.map(str::to_owned),
            declared,
            w: 0.0,
            h: 0.0,
            shown: false,
        }
    }

    /// Fits the box into a column `column` pixels wide at scale `s`: a picture is shown in
    /// its own size, never wider than the column; one on its way keeps the place the page
    /// declares for it. `true` when the box changed.
    pub fn fit(&mut self, known: Known, column: f32, s: f32) -> bool {
        let (dw, dh) = (f32::from(self.declared.0), f32::from(self.declared.1));
        let natural = match known {
            Known::Size(w, h) => Some((w as f32, h as f32)),
            Known::Pending => Some((dw, dh)),
            Known::Gone => None,
        };
        let fitted = natural
            .filter(|(w, h)| *w >= 1.0 && *h >= 1.0)
            .map(|(w, h)| {
                let shown_w = (w * s).min(column);
                (shown_w, shown_w * h / w, true)
            })
            .unwrap_or((0.0, 0.0, false));
        let changed = (self.w, self.h, self.shown) != fitted;
        (self.w, self.h, self.shown) = fitted;
        changed
    }
}

/// Draws the box of a picture: the picture, or a plate while it is on its way.
pub(super) fn draw(p: &mut Painter<'_>, rect: Rect, picture: Option<&Picture>) {
    match picture {
        Some(pic) => p.image(rect, pic.width, pic.height, &pic.xrgb),
        None => {
            let (plate, line) = (p.color(ColorRole::Raised), p.color(ColorRole::Line));
            p.fill(rect, None, plate);
            p.stroke(rect, None, 1.0, line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_keeps_its_shape_and_never_leaves_the_column() {
        let mut p = Pic::new("https://h.org/a.png", None, (0, 0));
        // nothing is known and nothing declared: the description stands for it
        assert!(!p.fit(Known::Pending, 700.0, 1.0));
        assert!(!p.shown);
        // a small picture in its own size, doubled on a dense screen
        assert!(p.fit(Known::Size(200, 100), 700.0, 2.0));
        assert_eq!((p.w, p.h, p.shown), (400.0, 200.0, true));
        // a wide one is as wide as the column, its shape kept
        assert!(p.fit(Known::Size(1400, 700), 700.0, 1.0));
        assert_eq!((p.w, p.h), (700.0, 350.0));
        assert!(!p.fit(Known::Size(1400, 700), 700.0, 1.0), "unchanged");
        assert!(p.fit(Known::Gone, 700.0, 1.0));
        assert!(!p.shown);
        // a declared size keeps the place while the picture is on its way
        let mut q = Pic::new("https://h.org/b.png", None, (300, 150));
        assert!(q.fit(Known::Pending, 700.0, 1.0));
        assert_eq!((q.w, q.h, q.shown), (300.0, 150.0, true));
    }
}
