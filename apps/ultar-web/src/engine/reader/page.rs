//! A read page laid out for a width: each block wrapped in its own direction (Arabic from
//! the right), headings larger, list items with a bullet, links underlined, pictures and
//! players in their boxes; drawn for the part that is scrolled into view, and asked where a
//! link is ([`hit`]). A picture that comes later gets its box without the text being laid
//! out again ([`Laid::settle`]).

mod hit;
mod pic;

pub use hit::{link_at, link_stops, media_at, media_boxes, LinkStop, MediaBox};
pub use pic::Known;

use super::html::{Block, Document, Kind, Link, MediaKind};
use crate::media::Picture;
use std::rc::Rc;
use std::sync::Arc;
use ultar_i18n::bidi::direction_of;
use ultar_i18n::{Direction, Lang};
use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::geom::Rect;
use ultar_ui::icon::IconCache;
use ultar_ui::paint::{PaintEnv, Painter, Resources, TextSpec};
use ultar_ui::text::{FontRole, Overflow, TextAlign, TextEngine, TextLayout, Weight};
use ultar_ui::tokens::{ColorRole, ThemeKind, TypeSize};
use ultar_ui::Color;

/// Widest column of text, in points (longer lines are hard to read).
const COLUMN: f32 = 760.0;
/// Space at the edges, in points.
const MARGIN: f32 = 20.0;
/// Space after a block, in points.
const GAP: f32 = 10.0;
/// Bullet before a list item.
const BULLET: &str = "• ";
/// Highest video box, in points.
const VIDEO_MAX_H: f32 = 420.0;
/// Height of a sound bar, in points.
const AUDIO_H: f32 = 56.0;

struct Placed {
    /// Top of the block in page pixels.
    y: f32,
    /// Left edge of its box, in pixels.
    x: f32,
    /// Width of its box, in pixels.
    w: f32,
    layout: Rc<TextLayout>,
    links: Vec<Link>,
    color: ColorRole,
    /// A heading: more room above it.
    heading: bool,
    /// A media block: what it plays, its file, its box height (pixels).
    media: Option<(MediaKind, String, f32)>,
    /// A picture block: its file and its box (its description stands for it until it comes).
    picture: Option<pic::Pic>,
}

impl Placed {
    /// Height on the page in pixels.
    fn height(&self) -> f32 {
        match (&self.media, &self.picture) {
            (Some(m), _) => m.2,
            (None, Some(p)) if p.shown => p.h,
            // a picture that is not shown and has no description takes no room
            (None, Some(_)) if self.layout.glyphs.is_empty() => 0.0,
            _ => self.layout.height,
        }
    }
}

/// What a media box shows: its state as text and how far it is (0–1), and the newest picture.
pub struct MediaView {
    /// "▶ Play", "Loading 30 %" … (empty while a picture plays).
    pub label: String,
    /// Part played or fetched.
    pub progress: Option<f32>,
    /// The picture of a video.
    pub picture: Option<std::sync::Arc<crate::media::Picture>>,
}

/// What the boxes of a page show while it is drawn.
pub struct Boxes<'a> {
    /// What each media box shows (by its file).
    pub media: &'a dyn Fn(&str) -> MediaView,
    /// The picture of each picture box (by its file), once it came.
    pub pictures: &'a dyn Fn(&str) -> Option<Arc<Picture>>,
    /// The box of the link the D-pad is on (page pixels): it gets a ring.
    pub focus: Option<(f32, f32, f32, f32)>,
}

/// A page laid out for one width.
pub struct Laid {
    placed: Vec<Placed>,
    /// Height of the whole page in pixels.
    pub height: f32,
    /// Left edge and width of the column in pixels, and the scale it was laid out at.
    origin: f32,
    column: f32,
    scale: f32,
}

impl Laid {
    /// Puts the blocks under each other.
    fn flow(&mut self) {
        let s = self.scale;
        let mut y = MARGIN * s;
        for b in &mut self.placed {
            if b.heading {
                y += GAP * s;
            }
            b.y = y;
            let h = b.height();
            if h > 0.0 {
                y += h + GAP * s;
            }
        }
        self.height = y + MARGIN * s;
    }

    /// Pictures that came (or will not come) since the page was laid out get their boxes;
    /// the text is not laid out again. Gives the scroll position that keeps the block at the
    /// top of the view where it is, or `None` when no box changed.
    pub fn settle(&mut self, known: &dyn Fn(&str) -> Known, scroll: f32) -> Option<f32> {
        let (origin, column, s) = (self.origin, self.column, self.scale);
        let mut changed = false;
        for b in &mut self.placed {
            if let Some(p) = &mut b.picture {
                changed |= p.fit(known(&p.src), column, s);
                (b.x, b.w) = if p.shown {
                    (origin + (column - p.w) / 2.0, p.w)
                } else {
                    (origin, column)
                };
            }
        }
        if !changed {
            return None;
        }
        let top = self.placed.iter().position(|b| b.y + b.height() > scroll);
        let offset = top.map(|i| scroll - self.placed[i].y);
        self.flow();
        Some(
            top.zip(offset)
                .map_or(scroll, |(i, o)| self.placed[i].y + o),
        )
    }
}

/// Width of the text column for a page `width` pixels wide at scale `s` (pictures are kept
/// no wider).
pub fn column_width(width: u32, s: f32) -> f32 {
    (width as f32 - 2.0 * MARGIN * s).min(COLUMN * s).max(40.0)
}

/// Fonts and the environment of the reader's pages.
pub struct Painting {
    resources: Resources,
    env: PaintEnv,
}

fn spec(kind: Kind) -> TextSpec {
    let s = match kind {
        Kind::Heading(1) => TextSpec::title(TypeSize::S28),
        Kind::Heading(2) => TextSpec::title(TypeSize::S20),
        Kind::Heading(_) => TextSpec::new(TypeSize::S20).weight(Weight::Bold),
        Kind::Pre => TextSpec::new(TypeSize::S15).role(FontRole::Mono),
        Kind::Para | Kind::Item | Kind::Quote => TextSpec::new(TypeSize::S17),
        Kind::Media(_) | Kind::Image(..) => TextSpec::new(TypeSize::S15),
    };
    s.overflow(Overflow::Wrap)
}

impl Painting {
    /// Fonts for pages in `lang` (line height, fallback direction).
    pub fn new(lang: Lang) -> Option<Painting> {
        Some(Painting {
            resources: Resources {
                text: TextEngine::new().ok()?,
                icons: IconCache::new().ok()?,
            },
            env: PaintEnv::new(lang, ThemeKind::Light),
        })
    }

    /// Lays `doc` out for `width` pixels at `scale`; `known` tells what is known of each
    /// picture file.
    pub fn lay_out(
        &mut self,
        doc: &Document,
        width: u32,
        scale: f32,
        known: &dyn Fn(&str) -> Known,
    ) -> Laid {
        self.env.scale = scale.max(0.5);
        let s = self.env.scale;
        let column = column_width(width, s);
        let origin = ((width as f32 - column) / 2.0).max(0.0);
        let placed = doc
            .blocks
            .iter()
            .map(|block| self.place(block, origin, column))
            .collect();
        let mut laid = Laid {
            placed,
            height: 0.0,
            origin,
            column,
            scale: s,
        };
        if laid.settle(known, 0.0).is_none() {
            laid.flow();
        }
        laid
    }

    /// One block in the column from `origin`, `column` pixels wide ([`Laid::flow`] gives it
    /// its height on the page).
    fn place(&mut self, block: &Block, origin: f32, column: f32) -> Placed {
        let s = self.env.scale;
        let (text, links) = shown(block);
        let dir = direction_of(&text, Direction::Ltr);
        let indent = if block.kind == Kind::Quote {
            24.0 * s
        } else {
            0.0
        };
        let box_w = column - indent;
        let layout = ultar_ui::paint::layout_directed(
            &mut self.resources,
            &self.env,
            &text,
            spec(block.kind),
            Some(box_w / s),
            dir,
        );
        let media = match (block.kind, block.media_src()) {
            (Kind::Media(MediaKind::Video), Some(src)) => {
                let h = (column * 9.0 / 16.0).min(VIDEO_MAX_H * s);
                Some((MediaKind::Video, src.to_owned(), h))
            }
            (Kind::Media(kind), Some(src)) => Some((kind, src.to_owned(), AUDIO_H * s)),
            _ => None,
        };
        let picture = match (block.kind, block.image_src()) {
            (Kind::Image(w, h), Some(src)) => {
                Some(pic::Pic::new(src, block.image_target(), (w, h)))
            }
            _ => None,
        };
        let muted = block.kind == Kind::Quote || picture.is_some();
        Placed {
            y: 0.0,
            // a quote is indented at its start: on the right for Arabic
            x: if dir == Direction::Rtl {
                origin
            } else {
                origin + indent
            },
            w: box_w,
            layout,
            links: if media.is_some() { Vec::new() } else { links },
            color: if muted {
                ColorRole::TextMuted
            } else {
                ColorRole::Text
            },
            heading: matches!(block.kind, Kind::Heading(_)),
            media,
            picture,
        }
    }

    /// Draws the part of `laid` from `scroll` (pixels) into a `width` × `height` canvas;
    /// `boxes` tells what each media and picture box shows and where the D-pad is.
    pub fn draw(
        &mut self,
        laid: &Laid,
        (width, height): (u32, u32),
        scroll: f32,
        boxes: &Boxes<'_>,
    ) -> Option<Canvas> {
        let mut canvas = Canvas::new(width.max(1), height.max(1), PixelFormat::Bgrx8).ok()?;
        let env = self.env;
        let s = env.scale;
        {
            let mut p = Painter::new(&mut canvas, &mut self.resources, env);
            let ground = p.color(ColorRole::Surface);
            p.clear(ground);
            let bottom = scroll + height as f32;
            let visible = laid
                .placed
                .iter()
                .filter(|b| b.y + b.height() >= scroll && b.y <= bottom);
            for b in visible {
                let top = b.y - scroll;
                match (&b.media, &b.picture) {
                    (Some((_, src, h)), _) => {
                        let rect = Rect::new(b.x / s, top / s, b.w / s, h / s);
                        draw_media(&mut p, rect, &b.layout, &(boxes.media)(src));
                    }
                    (None, Some(pic)) if pic.shown => {
                        let rect = Rect::new(b.x / s, top / s, pic.w / s, pic.h / s);
                        pic::draw(&mut p, rect, (boxes.pictures)(&pic.src).as_deref());
                    }
                    _ => draw_text(&mut p, b, top),
                }
            }
            if let Some((x, y, w, h)) = boxes.focus {
                // the system's focus ring: accent, around the link with a little room
                let ring = p.color(ColorRole::Accent);
                let pad = 3.0 * s;
                let rect = Rect::new(
                    (x - pad) / s,
                    (y - scroll - pad) / s,
                    (w + 2.0 * pad) / s,
                    (h + 2.0 * pad) / s,
                );
                p.stroke(rect, None, 2.0, ring);
            }
        }
        canvas.take_damage();
        Some(canvas)
    }

    /// Draws `view` over the media box `b` of a drawn page canvas (a new picture of a playing
    /// video) and returns the changed area in canvas pixels.
    pub fn draw_media_box(
        &mut self,
        canvas: &mut Canvas,
        b: &MediaBox,
        scroll: f32,
        view: &MediaView,
        name: &str,
    ) -> Option<(u32, u32, u32, u32)> {
        let s = self.env.scale;
        let (x, y, w, h) = b.rect;
        let top = y - scroll;
        let (cw, ch) = (canvas.width() as f32, canvas.height() as f32);
        if top + h < 0.0 || top > ch {
            return None;
        }
        let mut p = Painter::new(canvas, &mut self.resources, self.env);
        let layout = p.layout(name, spec(Kind::Media(b.kind)), Some(w / s));
        draw_media(
            &mut p,
            Rect::new(x / s, top / s, w / s, h / s),
            &layout,
            view,
        );
        let clamp = |v: f32, max: f32| v.clamp(0.0, max) as u32;
        Some((
            clamp(x, cw),
            clamp(top, ch),
            clamp(x + w, cw),
            clamp(top + h, ch),
        ))
    }
}

/// A text block with its link underlines.
fn draw_text(p: &mut Painter<'_>, b: &Placed, top: f32) {
    let s = p.env().scale;
    let rect = Rect::new(b.x / s, top / s, b.w / s, b.layout.height / s);
    let color = p.color(b.color);
    p.text(&b.layout, rect, TextAlign::Start, color);
    let link_color = p.color(ColorRole::AccentText);
    for (x0, x1, base) in link_spans(b) {
        let y = top + base + 2.0 * s;
        p.fill(
            Rect::new(x0 / s, y / s, (x1 - x0) / s, 1.0),
            None,
            link_color,
        );
    }
}

/// A media box: dark ground, the picture fitted in, the state and the name over it, the bar.
fn draw_media(p: &mut Painter<'_>, rect: Rect, name: &TextLayout, view: &MediaView) {
    p.fill(rect, None, Color::rgb(16, 16, 20));
    if let Some(pic) = &view.picture {
        let (pw, ph) = (pic.shape.0.max(1) as f32, pic.shape.1.max(1) as f32);
        let k = (rect.w / pw).min(rect.h / ph);
        let (w, h) = (pw * k, ph * k);
        let fitted = Rect::new(
            rect.x + (rect.w - w) / 2.0,
            rect.y + (rect.h - h) / 2.0,
            w,
            h,
        );
        p.image(fitted, pic.width, pic.height, &pic.xrgb);
    }
    if !view.label.is_empty() {
        if view.picture.is_some() {
            // the still picture of a video: darkened so that the words over it can be read
            p.fill(rect, None, Color::rgba(0, 0, 0, 120));
        }
        let s = p.env().scale;
        let label = p.layout(&view.label, TextSpec::title(TypeSize::S17), Some(rect.w));
        let (lh, nh) = (label.height / s, name.height / s);
        let at = Rect::new(rect.x, rect.y + (rect.h - lh - nh) / 2.0, rect.w, lh);
        p.text(&label, at, TextAlign::Center, Color::rgb(240, 240, 245));
        let below = Rect::new(rect.x, at.y + lh, rect.w, nh);
        p.text(name, below, TextAlign::Center, Color::rgb(170, 170, 180));
    }
    if let Some(done) = view.progress {
        let bar = Rect::new(
            rect.x,
            rect.y + rect.h - 4.0,
            rect.w * done.clamp(0.0, 1.0),
            4.0,
        );
        let accent = p.color(ColorRole::Accent);
        p.fill(bar, None, accent);
    }
}

/// The text of a block as shown (list items get a bullet) and its links moved with it.
fn shown(block: &Block) -> (String, Vec<Link>) {
    if matches!(block.kind, Kind::Image(..)) {
        // what stands for a picture that has not come: its description, leading where it leads
        let text = match block.text.as_str() {
            "" => String::new(),
            alt => format!("[{alt}]"),
        };
        let link = block.image_target().map(|href| Link {
            start: 0,
            end: text.len(),
            href: href.to_owned(),
        });
        return (text, link.into_iter().collect());
    }
    if block.kind != Kind::Item {
        return (block.text.clone(), block.links.clone());
    }
    let shift = BULLET.len();
    let links = block
        .links
        .iter()
        .map(|l| Link {
            start: l.start + shift,
            end: l.end + shift,
            href: l.href.clone(),
        })
        .collect();
    (format!("{BULLET}{}", block.text), links)
}

/// Underlines of the links of `b`: left, right (pixels) and the baseline from the top.
fn link_spans(b: &Placed) -> Vec<(f32, f32, f32)> {
    let mut out = Vec::new();
    for line in &b.layout.lines {
        let origin = b.x + b.layout.line_offset(line, b.w, TextAlign::Start);
        for link in &b.links {
            let glyphs = b.layout.glyphs[line.glyphs.clone()]
                .iter()
                .filter(|g| (g.cluster as usize) >= link.start && (g.cluster as usize) < link.end);
            let (mut x0, mut x1) = (f32::MAX, f32::MIN);
            for g in glyphs {
                x0 = x0.min(origin + g.x);
                x1 = x1.max(origin + g.x + g.advance);
            }
            if x1 > x0 {
                out.push((x0, x1, line.baseline));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::reader::html::read;

    /// Boxes that show nothing.
    fn nothing() -> Boxes<'static> {
        Boxes {
            media: &|_| MediaView {
                label: String::new(),
                progress: None,
                picture: None,
            },
            pictures: &|_| None,
            focus: None,
        }
    }

    #[test]
    fn a_page_is_laid_out_drawn_and_its_links_found() {
        let doc = read(
            "<h1>عنوان</h1><p>نص قبل <a href='/x'>الرابط</a> وبعده</p><ul><li><a href='https://e.org/'>English link</a></li></ul>",
            "https://h.org/",
        );
        let mut p = Painting::new(Lang::Ar).unwrap();
        let laid = p.lay_out(&doc, 800, 1.0, &|_| Known::Pending);
        assert!(laid.height > 100.0);
        let canvas = p.draw(&laid, (800, 400), 0.0, &nothing()).unwrap();
        assert_eq!(canvas.width(), 800);
        // every underline is on a link
        let mut found = Vec::new();
        for b in &laid.placed {
            for (x0, x1, base) in link_spans(b) {
                let hit = link_at(&laid, (x0 + x1) / 2.0, b.y + base - 4.0);
                found.push(hit.unwrap_or_default());
            }
        }
        assert_eq!(found, ["https://h.org/x", "https://e.org/"]);
        assert_eq!(link_at(&laid, 5.0, 5.0), None);
    }
}
