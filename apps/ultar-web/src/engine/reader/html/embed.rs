//! What a page embeds: pictures (`<img>`), sound and video (`<video>`, `<audio>` with their
//! `<source>`s). Each becomes a block of its own whose first link is the file. A second link
//! is where a click on a picture leads (a picture inside `<a>`) or the still picture a video
//! shows before it plays (`poster`).

use super::{attr, join, Block, Builder, Kind, Link, MediaKind, MAX_BLOCKS};

/// Most picture blocks of one page (further pictures are named by their description only).
pub const MAX_IMAGES: usize = 60;
/// A picture the page declares smaller than this (CSS pixels) is an icon or a counting
/// pixel: it is named by its description only.
const SMALL: u16 = 32;
/// The width a picture offered in several sizes (`srcset`) should have at least.
const WIDE_ENOUGH: u32 = 600;

/// A `<video>` or `<audio>` being read.
pub(super) struct PendingMedia {
    kind: MediaKind,
    src: Option<String>,
    label: String,
    poster: Option<String>,
}

impl Block {
    /// A media block for the file at `src` shown as `label`.
    pub fn media(kind: MediaKind, src: &str, label: &str) -> Block {
        let text = if label.trim().is_empty() {
            file_name(src)
        } else {
            label.trim().to_owned()
        };
        Block {
            kind: Kind::Media(kind),
            links: vec![whole(&text, src)],
            text,
        }
    }

    /// The same media block with the still picture it shows before it plays.
    pub fn with_poster(mut self, poster: Option<String>) -> Block {
        if let (Kind::Media(MediaKind::Video), Some(p)) = (self.kind, poster) {
            self.links.truncate(1);
            self.links.push(whole(&self.text, &p));
        }
        self
    }

    /// The file of a media block.
    pub fn media_src(&self) -> Option<&str> {
        matches!(self.kind, Kind::Media(_)).then(|| self.links.first().map(|l| l.href.as_str()))?
    }

    /// The still picture of a video block.
    pub fn poster(&self) -> Option<&str> {
        matches!(self.kind, Kind::Media(_)).then(|| self.links.get(1).map(|l| l.href.as_str()))?
    }

    /// A picture block for the file at `src`, described by `alt`, leading to `target` when
    /// clicked, `size` as the page declares it.
    pub fn image(src: &str, alt: &str, target: Option<&str>, size: (u16, u16)) -> Block {
        let text = alt.trim().to_owned();
        let mut links = vec![whole(&text, src)];
        links.extend(target.map(|t| whole(&text, t)));
        Block {
            kind: Kind::Image(size.0, size.1),
            links,
            text,
        }
    }

    /// The file of a picture block.
    pub fn image_src(&self) -> Option<&str> {
        matches!(self.kind, Kind::Image(..)).then(|| self.links.first().map(|l| l.href.as_str()))?
    }

    /// Where a click on a picture block leads.
    pub fn image_target(&self) -> Option<&str> {
        matches!(self.kind, Kind::Image(..)).then(|| self.links.get(1).map(|l| l.href.as_str()))?
    }
}

/// A link over the whole `text`.
fn whole(text: &str, href: &str) -> Link {
    Link {
        start: 0,
        end: text.len(),
        href: href.to_owned(),
    }
}

/// The last part of an address, decoded loosely (the name of a media file).
fn file_name(src: &str) -> String {
    let path = src.split(['?', '#']).next().unwrap_or(src);
    let last = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path);
    if last.is_empty() {
        src.to_owned()
    } else {
        last.replace("%20", " ")
    }
}

/// Media types the player plays best (a `<source>` of one of them is taken first).
const PLAYABLE: [&str; 7] = ["mp4", "mpeg", "aac", "wav", "ogg", "flac", "m4a"];

/// `<img>`: a picture block when the page names a file this browser can show, else its
/// description stays in the text.
pub(super) fn image_element(b: &mut Builder, attrs: &str) {
    if b.media.is_some() {
        return;
    }
    let alt = attr(attrs, "alt").unwrap_or_default();
    let alt = alt.trim();
    let size = (pixels(attrs, "width"), pixels(attrs, "height"));
    let small = [size.0, size.1].iter().any(|d| (1..SMALL).contains(d));
    let room = b.images < MAX_IMAGES && b.doc.blocks.len() + 1 < MAX_BLOCKS;
    let file = image_file(attrs, &b.base).filter(|_| room && !small);
    let Some(src) = file else {
        if !alt.is_empty() {
            b.push_text(&format!(" [{alt}] "));
        }
        return;
    };
    // the picture stands between the text before and after it; a link around it goes on
    let (kind, target) = (b.kind, b.link.as_ref().map(|l| l.1.clone()));
    let had_text = !b.text.trim().is_empty();
    b.flush();
    b.doc
        .blocks
        .push(Block::image(&src, alt, target.as_deref(), size));
    b.images += 1;
    // a list item gets its bullet once
    b.kind = if kind == Kind::Item && had_text {
        Kind::Para
    } else {
        kind
    };
    b.link = target.map(|t| (0, t));
}

/// A size attribute in CSS pixels (0 when missing or not a number of pixels).
fn pixels(attrs: &str, name: &str) -> u16 {
    let value = attr(attrs, name).unwrap_or_default();
    let value = value.trim().trim_end_matches("px");
    value.parse::<u16>().unwrap_or(0)
}

/// The file of an `<img>`: its `src`, or where pages that load their pictures late keep it
/// (`data-src` …, a `srcset`). Vector drawings (SVG) are not shown.
fn image_file(attrs: &str, base: &str) -> Option<String> {
    let direct = ["src", "data-src", "data-lazy-src", "data-original"];
    let sets = ["srcset", "data-srcset"];
    let named = direct.iter().filter_map(|n| attr(attrs, n));
    let chosen = sets
        .iter()
        .filter_map(|n| attr(attrs, n))
        .filter_map(|set| from_set(&set));
    named
        .chain(chosen)
        .filter_map(|file| join(base, &file))
        .find(|url| !path_of(url).to_ascii_lowercase().ends_with(".svg"))
}

/// An address without its query and fragment.
fn path_of(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

/// One file of a `srcset`: the first at least [`WIDE_ENOUGH`] wide, else the last named.
fn from_set(set: &str) -> Option<String> {
    let mut last = None;
    for candidate in set.split(',') {
        let mut parts = candidate.split_whitespace();
        let Some(file) = parts.next() else {
            continue;
        };
        let width = parts
            .next()
            .and_then(|d| d.strip_suffix('w'))
            .and_then(|w| w.parse::<u32>().ok());
        last = Some(file.to_owned());
        if width.is_some_and(|w| w >= WIDE_ENOUGH) {
            break;
        }
    }
    last
}

/// `<video>`, `<audio>` and their `<source>`s.
pub(super) fn media_element(b: &mut Builder, name: &str, closing: bool, attrs: &str) {
    match (name, closing) {
        ("source", false) => {
            let src = attr(attrs, "src").and_then(|s| join(&b.base, &s));
            let kind = attr(attrs, "type").unwrap_or_default().to_ascii_lowercase();
            let Some((m, src)) = b.media.as_mut().zip(src) else {
                return;
            };
            let playable = PLAYABLE.iter().any(|p| kind.contains(p)) || is_playable(&src);
            if m.src.is_none() || (playable && !m.src.as_deref().is_some_and(is_playable)) {
                m.src = Some(src);
            }
        }
        ("source", true) => {}
        (_, true) => end_media(b),
        (_, false) => {
            end_media(b);
            b.flush();
            let kind = if name == "video" {
                MediaKind::Video
            } else {
                MediaKind::Audio
            };
            let label = attr(attrs, "title")
                .or_else(|| attr(attrs, "aria-label"))
                .unwrap_or_default();
            let src = attr(attrs, "src").and_then(|s| join(&b.base, &s));
            let poster = attr(attrs, "poster").and_then(|p| join(&b.base, &p));
            b.media = Some(PendingMedia {
                kind,
                src,
                label,
                poster,
            });
        }
    }
}

/// The `<video>`/`<audio>` being read becomes a block (when it named a file).
pub(super) fn end_media(b: &mut Builder) {
    if let Some(m) = b.media.take() {
        if let Some(src) = m.src {
            if b.doc.blocks.len() < MAX_BLOCKS {
                let block = Block::media(m.kind, &src, &m.label).with_poster(m.poster);
                b.doc.blocks.push(block);
            }
        }
    }
}

fn is_playable(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    PLAYABLE.iter().any(|p| lower.contains(p))
}
