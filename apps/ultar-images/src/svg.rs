//! A drawing (SVG) as pixels, set by `resvg`. The file is hostile input: its size, its depth and
//! the picture it is painted into are bounded. It reaches nothing outside itself – no address and
//! no other file is ever opened, whatever it names; pictures inside it (`data:`) are taken when
//! they are small enough. Its text is set in the system's own fonts.

use crate::decode::Picture;
use crate::place::ReadError;
use resvg::usvg::roxmltree::{self, Node, NodeId};
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;
use ultar_ui::text::FontId;

/// Largest drawing read (it is text).
pub const MAX_DRAWING: usize = 16 << 20;
/// The longer edge a drawing is painted with: it has no pixels of its own, and a small one stays
/// sharp when it is made larger. One that names a larger size is painted smaller.
pub const DRAWN_EDGE: f32 = 2048.0;
/// Deepest nesting of a drawing.
const MAX_DEPTH: u32 = 256;
/// Most parts a drawing has once every reference in it is followed.
const MAX_PARTS: u64 = 500_000;
/// Most pixels of a picture inside a drawing.
const MAX_INSIDE: u64 = 16_000_000;
/// Stack of the thread that reads a drawing: its parts are walked by recursion.
const STACK: usize = 32 << 20;

/// Whether `bytes` look like a drawing: an `<svg` near the start of a text.
pub fn is_drawing(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8192)];
    let text = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let first = text.iter().find(|b| !b.is_ascii_whitespace());
    first == Some(&b'<') && text.windows(4).any(|w| w == b"<svg")
}

/// Paints the drawing in `bytes`.
pub fn decode(bytes: &[u8]) -> Result<Picture, ReadError> {
    if bytes.len() > MAX_DRAWING {
        return Err(ReadError::TooLarge);
    }
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .name("svg".into())
            .stack_size(STACK);
        let painting = thread.spawn_scoped(scope, || paint(bytes));
        let painting = painting.map_err(|_| ReadError::TooLarge)?;
        painting.join().unwrap_or(Err(ReadError::Damaged))
    })
}

fn paint(bytes: &[u8]) -> Result<Picture, ReadError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ReadError::Unsupported)?;
    let reading = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let xml = roxmltree::Document::parse_with_options(text, reading);
    let xml = xml.map_err(|_| ReadError::Damaged)?;
    if Parts::of(&xml).count(xml.root_element(), 0) > MAX_PARTS {
        return Err(ReadError::TooLarge);
    }
    let tree = usvg::Tree::from_xmltree(&xml, &options()).map_err(|e| match e {
        usvg::Error::ElementsLimitReached => ReadError::TooLarge,
        _ => ReadError::Damaged,
    })?;
    let size = tree.size();
    let longer = size.width().max(size.height());
    if !(longer.is_finite() && longer > 0.0) {
        return Err(ReadError::Damaged);
    }
    let scale = DRAWN_EDGE / longer;
    let edge = |length: f32| (length * scale).round().clamp(1.0, DRAWN_EDGE) as u32;
    let (width, height) = (edge(size.width()), edge(size.height()));
    let mut canvas = tiny_skia::Pixmap::new(width, height).ok_or(ReadError::TooLarge)?;
    let to_canvas = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, to_canvas, &mut canvas.as_mut());
    // tiny-skia keeps the colours multiplied by their opacity, the viewer does not
    let rgba = canvas.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    Picture::new(width, height, rgba.collect()).ok_or(ReadError::Damaged)
}

/// Counts the parts of a drawing before it is painted. A part may name another one (`<use>`, a
/// pattern, a mask …) and that one again others: a few lines can stand for thousands of
/// millions of parts, which would paint for days.
struct Parts<'a, 'input> {
    named: HashMap<&'a str, Node<'a, 'input>>,
    /// What is counted already; 0 while it is being counted (a part inside itself).
    counted: HashMap<NodeId, u64>,
}

impl<'a, 'input> Parts<'a, 'input> {
    fn of(xml: &'a roxmltree::Document<'input>) -> Self {
        let nodes = xml.descendants();
        Parts {
            named: nodes
                .filter_map(|n| Some((n.attribute("id")?, n)))
                .collect(),
            counted: HashMap::new(),
        }
    }

    /// The parts of `node`, those it names included (as they stand there once more).
    fn count(&mut self, node: Node<'a, 'input>, depth: u32) -> u64 {
        if let Some(count) = self.counted.get(&node.id()) {
            return *count;
        }
        if depth > MAX_DEPTH * 2 {
            return u64::MAX;
        }
        self.counted.insert(node.id(), 0);
        let mut count: u64 = 1;
        for attribute in node.attributes() {
            for name in names_in(attribute.name(), attribute.value()) {
                if let Some(named) = self.named.get(name).copied() {
                    count = count.saturating_add(self.count(named, depth + 1));
                }
            }
        }
        for child in node.children().filter(Node::is_element) {
            count = count.saturating_add(self.count(child, depth + 1));
        }
        self.counted.insert(node.id(), count);
        count
    }
}

/// The parts an attribute names: `href="#a"`, `fill="url(#a)"`, also inside `style`.
fn names_in<'a>(attribute: &str, value: &'a str) -> impl Iterator<Item = &'a str> {
    let whole = (attribute == "href").then(|| value.trim().strip_prefix('#'));
    let inside = value.split("url(").skip(1).filter_map(|rest| {
        let rest = rest
            .trim_start_matches([' ', '"', '\''])
            .strip_prefix('#')?;
        rest.split([')', '"', '\'', ' ']).next()
    });
    whole.flatten().into_iter().chain(inside)
}

/// How a drawing is read: with the system's fonts, and nothing from outside the file.
fn options() -> usvg::Options<'static> {
    let mut fonts = usvg::fontdb::Database::new();
    for font in [
        FontId::Latin,
        FontId::LatinBold,
        FontId::Arabic,
        FontId::ArabicBold,
        FontId::Mono,
        FontId::MonoBold,
    ] {
        fonts.load_font_source(usvg::fontdb::Source::Binary(Arc::new(font.bytes())));
    }
    let (sans, mono) = (FontId::Latin.family(), FontId::Mono.family());
    fonts.set_serif_family(sans);
    fonts.set_sans_serif_family(sans);
    fonts.set_cursive_family(sans);
    fonts.set_fantasy_family(sans);
    fonts.set_monospace_family(mono);
    usvg::Options {
        font_family: sans.to_owned(),
        fontdb: Arc::new(fonts),
        max_depth: MAX_DEPTH,
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, data, _| inside(data)),
            // a file or an address: never opened
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    }
}

/// A picture inside the drawing, when it is one the viewer knows and small enough (its size is
/// read before anything is decoded). A drawing inside the drawing is not taken.
fn inside(data: Arc<Vec<u8>>) -> Option<usvg::ImageKind> {
    let reader = image::ImageReader::new(Cursor::new(data.as_slice()));
    let reader = reader.with_guessed_format().ok()?;
    let format = reader.format()?;
    let (width, height) = reader.into_dimensions().ok()?;
    if u64::from(width) * u64::from(height) > MAX_INSIDE {
        return None;
    }
    match format {
        image::ImageFormat::Png => Some(usvg::ImageKind::PNG(data)),
        image::ImageFormat::Jpeg => Some(usvg::ImageKind::JPEG(data)),
        image::ImageFormat::Gif => Some(usvg::ImageKind::GIF(data)),
        image::ImageFormat::WebP => Some(usvg::ImageKind::WEBP(data)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg"
        xmlns:xlink="http://www.w3.org/1999/xlink" width="20" height="10">"#;

    fn drawing(inner: &str) -> Vec<u8> {
        format!("<?xml version=\"1.0\"?>\n{HEAD}{inner}</svg>").into_bytes()
    }

    /// The pixel at a part (0..1) of the width and height.
    fn at(p: &Picture, x: f32, y: f32) -> [u8; 4] {
        let (x, y) = (p.width as f32 * x, p.height as f32 * y);
        let i = (y as usize * p.width as usize + x as usize) * 4;
        [p.rgba[i], p.rgba[i + 1], p.rgba[i + 2], p.rgba[i + 3]]
    }

    fn inked(p: &Picture) -> usize {
        p.rgba.chunks_exact(4).filter(|c| c[3] > 0).count()
    }

    #[test]
    fn a_drawing_is_painted_sharp_with_what_it_leaves_open() {
        let bytes = drawing(
            r##"<rect width="10" height="10" fill="#c00"/>
            <rect x="10" width="5" height="10" fill="#00f" fill-opacity="0.5"/>"##,
        );
        assert!(is_drawing(&bytes) && !is_drawing(b"a text about <svg"));
        let p = crate::decode::decode(&bytes).unwrap();
        assert_eq!((p.width, p.height), (2048, 1024));
        assert_eq!(at(&p, 0.2, 0.5), [204, 0, 0, 255]);
        // half open: the full colour, half the opacity
        let half = at(&p, 0.6, 0.5);
        assert!(half[2] > 250 && (126..=129).contains(&half[3]), "{half:?}");
        assert_eq!(at(&p, 0.9, 0.5)[3], 0);
        assert_eq!(crate::decode::film(&bytes), None);
    }

    #[test]
    fn its_text_is_set_in_latin_and_arabic() {
        for text in ["Ultar", "\u{645}\u{631}\u{62d}\u{628}\u{627}"] {
            let look = r#"x="1" y="8" font-size="6" font-family="Arial""#;
            let line = format!("<text {look}>{text}</text>");
            let p = decode(&drawing(&line)).unwrap();
            assert!(inked(&p) > 2000, "{text}: {}", inked(&p));
        }
    }

    #[test]
    fn nothing_outside_the_file_is_opened() {
        let dir = std::env::temp_dir().join(format!("ultar-svg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let red = dir.join("red.png");
        let png = image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]));
        png.save(&red).unwrap();
        for href in [
            red.display().to_string(),
            format!("file://{}", red.display()),
        ] {
            let image = format!(r#"<image width="20" height="10" xlink:href="{href}"/>"#);
            assert_eq!(inked(&decode(&drawing(&image)).unwrap()), 0, "{href}");
        }
        // an entity from outside is no way out either
        let path = red.display();
        let entity = format!(
            r#"<!DOCTYPE svg [<!ENTITY x SYSTEM "file://{path}">]>
            {HEAD}<text y="8">&x;</text></svg>"#
        );
        let read = decode(entity.as_bytes());
        assert!(read.is_err() || inked(&read.unwrap()) == 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Decodes and says how long it took (a drawing must not keep the reader busy for ever).
    fn timed(what: &str, bytes: &[u8]) -> Result<Picture, ReadError> {
        let started = std::time::Instant::now();
        let read = decode(bytes);
        eprintln!("{what}: {:?}", started.elapsed());
        read
    }

    #[test]
    fn a_drawing_nested_too_deep_is_refused() {
        let deep = format!("{}{}", "<g>".repeat(50_000), "</g>".repeat(50_000));
        assert!(timed("deep", &drawing(&deep)).is_err());
    }

    #[test]
    fn a_drawing_that_multiplies_itself_is_refused() {
        // each part uses the one before it ten times: ten thousand million at the end
        let mut uses = String::from(r#"<rect id="a0" width="1" height="1"/>"#);
        for i in 1..=10 {
            let one = format!(r##"<use xlink:href="#a{}"/>"##, i - 1);
            uses.push_str(&format!(r#"<g id="a{i}">{}</g>"#, one.repeat(10)));
        }
        let read = timed("uses", &drawing(&uses));
        assert_eq!(read, Err(ReadError::TooLarge));
        // the same with patterns, named by a style
        let mut patterns = String::new();
        for i in 1..=10 {
            let one = format!(
                r#"<rect width="1" height="1" style="fill:url(#a{})"/>"#,
                i - 1
            );
            let of = r#"width="9" height="9" patternUnits="userSpaceOnUse""#;
            let ten = one.repeat(10);
            patterns.push_str(&format!(r#"<pattern id="a{i}" {of}>{ten}</pattern>"#));
        }
        patterns.push_str(r#"<rect width="9" height="9" fill="url('#a10')"/>"#);
        let read = timed("patterns", &drawing(&patterns));
        assert_eq!(read, Err(ReadError::TooLarge));
        // a part that uses itself
        let own = r##"<g id="a"><use xlink:href="#a"/></g>"##;
        let _ = timed("itself", &drawing(own));
    }

    #[test]
    fn odd_sizes_and_a_huge_blur_stay_within_the_canvas() {
        for size in [r#"width="1e30" height="1""#, r#"width="0" height="0""#, ""] {
            let odd = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {size}></svg>"#);
            if let Ok(p) = timed(size, odd.as_bytes()) {
                assert!(p.width <= 2048 && p.height <= 2048);
            }
        }
        let blur = r##"<filter id="f" x="-9" y="-9" width="99" height="99"><feGaussianBlur
            stdDeviation="9999"/></filter><rect width="9" height="9" filter="url(#f)"/>"##;
        let _ = timed("blur", &drawing(blur));
    }

    #[test]
    fn damaged_drawings_never_panic() {
        let good = drawing(
            r##"<defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient>
            <clipPath id="c"><circle cx="5" cy="5" r="4"/></clipPath></defs>
            <path d="M1 1L9 9A3 3 0 0 1 5 2z" fill="url(#g)" clip-path="url(#c)"/>
            <text x="2" y="8" font-size="4">abc</text>"##,
        );
        assert!(decode(&good).is_ok());
        for cut in (0..good.len()).step_by(17) {
            assert!(decode(&good[..cut]).is_err(), "cut at {cut}");
        }
        let mut seed = 0x9e37_79b9_u32;
        for _ in 0..120 {
            let mut bad = good.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = seed as usize % bad.len();
                bad[at] = 32 + ((seed >> 24) as u8 % 95);
            }
            let _ = decode(&bad);
        }
    }
}
