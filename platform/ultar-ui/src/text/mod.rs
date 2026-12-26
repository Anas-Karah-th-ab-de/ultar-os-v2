//! Arabic-first text engine: shaping (rustybuzz), BiDi (unicode-bidi), line breaking,
//! ellipsis, measurement and cached glyph rasterisation (`ab_glyph_rasterizer`).
//!
//! All sizes here are device pixels; the painter converts from logical points.

mod cache;
mod colour;
mod compose;
mod emoji;
pub mod font_packs;
mod fonts;
mod layout;
mod raster;
mod shape;

pub use cache::CacheStats;
pub use fonts::{missing_families, FontId, FontRole, TextError, Weight};
pub use layout::{Line, PositionedGlyph, TextLayout, ELLIPSIS};
pub use raster::GlyphPath;
pub use shape::is_bidi_control;
pub use ultar_i18n::plain_name;

use crate::canvas::Canvas;
use crate::color::Color;
use crate::geom::{PixelRect, Rect};
use crate::tokens::typography;
use cache::TwoGen;
use raster::{GlyphKey, GlyphMask, SUBPIXEL_STEPS};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use ultar_i18n::{Direction, Lang};

/// Bytes of glyph bitmaps one cache generation may hold (two generations exist).
pub const GLYPH_CACHE_BYTES: usize = 1 << 20;
/// Bytes of layouts one cache generation may hold (two generations exist).
pub const LAYOUT_CACHE_BYTES: usize = 1 << 20;

/// What happens to text wider than the available width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Overflow {
    /// One line per paragraph; the caller clips.
    #[default]
    Clip,
    /// Break into lines at word boundaries.
    Wrap,
    /// One line, cut with an ellipsis at the end.
    Ellipsis,
    /// Break into lines at word boundaries, at most this many; what does not fit is cut with
    /// an ellipsis at the end of the last line.
    Lines(u8),
    /// [`Overflow::Lines`] for the name of a file: what does not fit is cut before its end, so
    /// that the ending (`.conf`) and the letters before it are always seen.
    Name(u8),
}

/// Horizontal placement of lines in their box, in logical terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextAlign {
    /// At the start edge (right in right-to-left paragraphs).
    #[default]
    Start,
    /// Centred.
    Center,
    /// At the end edge.
    End,
}

/// Everything that influences shaping and line layout of a text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// Font size in pixels per em.
    pub size: f32,
    /// Weight.
    pub weight: Weight,
    /// Font role.
    pub role: FontRole,
    /// Paragraph base direction.
    pub direction: Direction,
    /// Overflow rule.
    pub overflow: Overflow,
    /// Line height as a multiple of the size.
    pub line_height: f32,
    /// `true` for Arabic line metrics: the baseline also makes room for the role's Arabic
    /// face (set for Arabic, where every line may hold Arabic letters).
    pub arabic_metrics: bool,
    /// The bytes from … to of the text that stand out in semibold.
    pub strong: Option<(u32, u32)>,
}

impl TextStyle {
    /// A regular text style for `lang`: its direction and its line height from the tokens.
    pub fn new(size: f32, lang: Lang) -> TextStyle {
        TextStyle {
            size,
            weight: Weight::Regular,
            role: FontRole::Text,
            direction: lang.direction(),
            overflow: Overflow::Clip,
            line_height: if lang.is_arabic_script() {
                typography::LINE_HEIGHT_ARABIC
            } else {
                typography::LINE_HEIGHT_LATIN
            },
            arabic_metrics: lang.is_arabic_script(),
            strong: None,
        }
    }

    /// The same style with another weight.
    pub fn with_weight(mut self, weight: Weight) -> TextStyle {
        self.weight = weight;
        self
    }

    /// The same style with another font role.
    pub fn with_role(mut self, role: FontRole) -> TextStyle {
        self.role = role;
        self
    }

    /// The same style with another overflow rule.
    pub fn with_overflow(mut self, overflow: Overflow) -> TextStyle {
        self.overflow = overflow;
        self
    }

    /// The weight of the character at byte `at` of the text.
    fn weight_at(&self, at: usize) -> Weight {
        let strong = |(from, to): (u32, u32)| (from as usize..to as usize).contains(&at);
        match self.strong.is_some_and(strong) {
            true => self.weight.max(Weight::Semibold),
            false => self.weight,
        }
    }

    fn hash_into(&self, hasher: &mut impl Hasher) {
        self.size.to_bits().hash(hasher);
        self.weight.hash(hasher);
        self.role.hash(hasher);
        self.direction.is_rtl().hash(hasher);
        self.overflow.hash(hasher);
        self.line_height.to_bits().hash(hasher);
        self.arabic_metrics.hash(hasher);
        self.strong.hash(hasher);
    }
}

/// Wraps `text` in a first-strong isolate so that it keeps its own direction inside text of
/// the other direction (for example `3840 × 2160` or `60 Hz` inside Arabic). `text` may be a
/// stranger's – the name of a file, a title: it neither turns its own letters round nor what
/// follows it.
pub fn isolate(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 6);
    out.push('\u{2068}');
    out.push_str(&unturned(text));
    out.push('\u{2069}');
    out
}

/// `text` without the characters that make `Bild\u{202E}gpj.exe` look like `Bildexe.jpg`:
/// embeddings, overrides, right-to-left isolates, and an isolate that is not whole. The whole
/// ones of a text that was put together stay.
fn unturned(text: &str) -> std::borrow::Cow<'_, str> {
    let turns = |c: char| matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    if !text.contains(turns) {
        return text.into();
    }
    let (mut begun, mut whole) = (Vec::new(), std::collections::BTreeSet::new());
    for (at, c) in text.char_indices() {
        match c {
            '\u{2066}' | '\u{2068}' => begun.push(at),
            '\u{2069}' => whole.extend(begun.pop().into_iter().flat_map(|from| [from, at])),
            _ => {}
        }
    }
    let kept = |(at, c): &(usize, char)| !turns(*c) || whole.contains(at);
    text.char_indices().filter(kept).map(|(_, c)| c).collect()
}

struct CachedLayout {
    text: Box<str>,
    style: TextStyle,
    max_width: Option<f32>,
    layout: Rc<TextLayout>,
}

/// The text engine: fonts, shaping buffer and the two bounded caches.
pub struct TextEngine {
    fonts: fonts::Fonts,
    buffer: Option<rustybuzz::UnicodeBuffer>,
    glyphs: TwoGen<GlyphKey, Rc<GlyphMask>>,
    layouts: TwoGen<u64, Rc<CachedLayout>>,
}

impl TextEngine {
    /// An engine with the default cache limits.
    pub fn new() -> Result<TextEngine, TextError> {
        TextEngine::with_limits(GLYPH_CACHE_BYTES, LAYOUT_CACHE_BYTES)
    }

    /// An engine whose cache generations hold at most the given number of bytes each.
    pub fn with_limits(glyph_bytes: usize, layout_bytes: usize) -> Result<TextEngine, TextError> {
        Ok(TextEngine {
            fonts: fonts::Fonts::new()?,
            buffer: None,
            glyphs: TwoGen::new(glyph_bytes),
            layouts: TwoGen::new(layout_bytes),
        })
    }

    /// Makes the fonts of `script` (ISO 15924, from the language's `lang.toml`) available:
    /// built-in scripts need nothing, others load their font pack once
    /// ([`font_packs`]). Laid-out text and glyphs are dropped when new faces came.
    pub fn ensure_script(&mut self, script: &str) {
        if self.fonts.ensure_script(script) {
            self.layouts.clear();
            self.glyphs.clear();
        }
    }

    /// Loads the font pack of every other script `text` is written in (a Hebrew name in an
    /// Arabic list, a Chinese file name), so that installed packs help in every language, not
    /// only in their own. Each script is looked for once per engine.
    fn ensure_fonts_for(&mut self, text: &str) {
        let mut last: &[&str] = &[];
        for (at, ch) in text.char_indices() {
            let rest = text.get(at + ch.len_utf8()..).unwrap_or_default();
            if emoji::is_coloured(ch, rest) {
                if !self.fonts.looked_for(&[font_packs::EMOJI]) && font_packs::room_for_others() {
                    self.ensure_script(font_packs::EMOJI);
                }
                if self.fonts.has_picture(ch) {
                    continue;
                }
            }
            let scripts = font_packs::scripts_of(ch);
            if scripts.is_empty() || scripts == last || self.fonts.looked_for(scripts) {
                continue;
            }
            // (the pack of a script has all of it; of the symbols each has some)
            last = if scripts.contains(&font_packs::EMOJI) {
                &[]
            } else {
                scripts
            };
            for script in scripts {
                if self.fonts.any_glyph(ch) || !font_packs::room_for_others() {
                    break;
                }
                self.ensure_script(script);
            }
        }
    }

    /// Shapes and lays out `text`. `max_width` (pixels) is used by the wrap and ellipsis
    /// overflow rules. Results are cached.
    pub fn layout(
        &mut self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
    ) -> Rc<TextLayout> {
        self.ensure_fonts_for(text);
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut hasher);
        style.hash_into(&mut hasher);
        max_width.map(f32::to_bits).hash(&mut hasher);
        let key = hasher.finish();
        let (fonts, buffer) = (&self.fonts, &mut self.buffer);
        let mut build = || {
            let layout = layout::layout_text(fonts, buffer, text, style, max_width);
            let cost = text.len()
                + layout.text.len()
                + layout.glyphs.len() * std::mem::size_of::<PositionedGlyph>()
                + std::mem::size_of::<CachedLayout>();
            let entry = CachedLayout {
                text: text.into(),
                style: *style,
                max_width,
                layout: Rc::new(layout),
            };
            (Rc::new(entry), cost)
        };
        let cached = self.layouts.get_or_insert_with(&key, &mut build);
        if &*cached.text == text && cached.style == *style && cached.max_width == max_width {
            return Rc::clone(&cached.layout);
        }
        // Hash collision: rebuild for this text and let it take the slot.
        let (entry, cost) = build();
        let layout = Rc::clone(&entry.layout);
        self.layouts.replace(&key, entry, cost);
        layout
    }

    /// The glyph a font maps `ch` to before shaping (its isolated form), if any.
    pub fn nominal_glyph(&self, font: FontId, ch: char) -> Option<u16> {
        self.fonts.face(font).glyph_index(ch).map(|g| g.0)
    }

    /// Walks the outline of glyph `id` of `font` at `size` into `path` (y up, origin at the pen
    /// position on the baseline) – for programs that write text as shapes, such as the value of
    /// a PDF form field. False when the glyph has no outline (a space).
    pub fn glyph_outline(
        &self,
        font: FontId,
        id: u16,
        size: f32,
        path: &mut dyn GlyphPath,
    ) -> bool {
        let scale = self.fonts.scale(font, size);
        let mut scaled = raster::Scaled { path, scale };
        let glyph = rustybuzz::ttf_parser::GlyphId(id);
        self.fonts
            .face(font)
            .outline_glyph(glyph, &mut scaled)
            .is_some()
    }

    /// Draws a layout into `area` (pixels): lines are aligned horizontally by `align`, the
    /// first line starts at the top of `area`.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        layout: &TextLayout,
        area: Rect,
        align: TextAlign,
        color: Color,
    ) {
        let steps = f32::from(SUBPIXEL_STEPS);
        for line in &layout.lines {
            let left = area.x + layout.line_offset(line, area.w, align);
            let baseline = (area.y + line.baseline).round();
            for g in &layout.glyphs[line.glyphs.clone()] {
                let pen = left + g.x + g.dx;
                let mut whole = pen.floor();
                let mut bin = ((pen - whole) * steps).round();
                if self.fonts.has_colours(g.font) {
                    // a picture is painted once, on whole pixels
                    (whole, bin) = (pen.round(), 0.0);
                }
                if bin >= steps {
                    bin = 0.0;
                    whole += 1.0;
                }
                let key = GlyphKey {
                    font: g.font,
                    id: g.id,
                    size_bits: layout.size.to_bits(),
                    subpixel: bin as u8,
                };
                let fonts = &self.fonts;
                let mask = self.glyphs.get_or_insert_with(&key, || {
                    let mask = raster::rasterise(fonts, key);
                    let cost = mask.cost();
                    (Rc::new(mask), cost)
                });
                let x = (whole as i32).saturating_add(mask.left);
                let y = ((baseline + g.dy).round() as i32).saturating_add(mask.top);
                if let Some(p) = &mask.picture {
                    let (w, h) = (mask.width as i32, mask.height as i32);
                    let area = PixelRect::new(x, y, x.saturating_add(w), y.saturating_add(h));
                    canvas.draw_rgba_faded(&p.rgba, p.width, p.height, area, color.a);
                    continue;
                }
                // The mask length always matches its dimensions.
                let _ = canvas.fill_mask(x, y, mask.width, mask.height, &mask.data, color);
            }
        }
    }

    /// Counters of the glyph cache.
    pub fn glyph_cache_stats(&self) -> CacheStats {
        self.glyphs.stats()
    }

    /// Counters of the layout cache.
    pub fn layout_cache_stats(&self) -> CacheStats {
        self.layouts.stats()
    }

    /// Drops all cached glyphs and layouts (for example after a memory-pressure signal).
    pub fn clear_caches(&mut self) {
        self.glyphs.clear();
        self.layouts.clear();
    }
}

#[cfg(test)]
mod metrics_tests;
#[cfg(test)]
mod tests;
