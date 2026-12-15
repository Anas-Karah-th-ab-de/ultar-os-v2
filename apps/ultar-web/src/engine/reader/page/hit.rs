//! Where things are on a laid page: the link under a point, the media boxes, and the stops
//! of the D-pad (links, pictures that lead somewhere, players) in reading order.

use super::{Laid, Placed};
use crate::engine::reader::html::MediaKind;
use ultar_ui::text::TextAlign;

/// A media box on the page: its file and its rectangle in page pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaBox {
    /// The file.
    pub src: String,
    /// What it plays.
    pub kind: MediaKind,
    /// Left, top, width, height in page pixels.
    pub rect: (f32, f32, f32, f32),
}

/// The media boxes of the page.
pub fn media_boxes(laid: &Laid) -> Vec<MediaBox> {
    laid.placed
        .iter()
        .filter_map(|b| {
            let (kind, src, h) = b.media.as_ref()?;
            Some(MediaBox {
                src: src.clone(),
                kind: *kind,
                rect: (b.x, b.y, b.w, *h),
            })
        })
        .collect()
}

/// The media box at the page point `(x, y)`.
pub fn media_at(laid: &Laid, x: f32, y: f32) -> Option<MediaBox> {
    media_boxes(laid).into_iter().find(|m| {
        let (bx, by, bw, bh) = m.rect;
        x >= bx && x < bx + bw && y >= by && y < by + bh
    })
}

/// One stop of the D-pad on a page: a link with the box of its first piece, a picture that
/// leads somewhere, or a player (left, top, width, height in page pixels).
#[derive(Debug, Clone, PartialEq)]
pub struct LinkStop {
    /// Where it leads; the file of a player.
    pub href: String,
    /// Its box on the page.
    pub rect: (f32, f32, f32, f32),
    /// A player: OK starts or pauses it instead of opening a page.
    pub plays: Option<MediaKind>,
}

/// The stops of a laid page in reading order: one per link (a link wrapped over two lines
/// is one stop, at its first line), per picture that leads somewhere and per player.
pub fn link_stops(laid: &Laid) -> Vec<LinkStop> {
    let mut out = Vec::new();
    for b in &laid.placed {
        if let Some((kind, src, h)) = &b.media {
            out.push(LinkStop {
                href: src.clone(),
                rect: (b.x, b.y, b.w, *h),
                plays: Some(*kind),
            });
        } else if let Some(p) = b.picture.as_ref().filter(|p| p.shown) {
            out.extend(p.target.as_ref().map(|href| LinkStop {
                href: href.clone(),
                rect: (b.x, b.y, p.w, p.h),
                plays: None,
            }));
        } else {
            text_stops(b, &mut out);
        }
    }
    out
}

/// The links in the text of `b`.
fn text_stops(b: &Placed, out: &mut Vec<LinkStop>) {
    for link in &b.links {
        let first = b.layout.lines.iter().find_map(|line| {
            let origin = b.x + b.layout.line_offset(line, b.w, TextAlign::Start);
            let (mut x0, mut x1) = (f32::MAX, f32::MIN);
            let inside = |g: &&ultar_ui::text::PositionedGlyph| {
                (link.start..link.end).contains(&(g.cluster as usize))
            };
            for g in b.layout.glyphs[line.glyphs.clone()].iter().filter(inside) {
                x0 = x0.min(origin + g.x);
                x1 = x1.max(origin + g.x + g.advance);
            }
            (x1 > x0).then_some((x0, b.y + line.top, x1 - x0, line.height))
        });
        if let Some(rect) = first {
            out.push(LinkStop {
                href: link.href.clone(),
                rect,
                plays: None,
            });
        }
    }
}

/// The link at the page point `(x, y)` (pixels from the page's top left), if any.
pub fn link_at(laid: &Laid, x: f32, y: f32) -> Option<String> {
    let b = laid
        .placed
        .iter()
        .find(|b| y >= b.y && y < b.y + b.height())?;
    if let Some(p) = b.picture.as_ref().filter(|p| p.shown) {
        return p.target.clone().filter(|_| x >= b.x && x < b.x + p.w);
    }
    let line = b
        .layout
        .lines
        .iter()
        .find(|l| y - b.y >= l.top && y - b.y < l.top + l.height)?;
    let origin = b.x + b.layout.line_offset(line, b.w, TextAlign::Start);
    let g = b.layout.glyphs[line.glyphs.clone()]
        .iter()
        .find(|g| x >= origin + g.x && x < origin + g.x + g.advance.max(1.0))?;
    let at = g.cluster as usize;
    b.links
        .iter()
        .find(|l| at >= l.start && at < l.end)
        .map(|l| l.href.clone())
}
