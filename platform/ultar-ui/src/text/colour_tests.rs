//! Tests of the coloured glyphs with a few emoji (`tests/fixtures/emoji`).

use super::*;
use crate::canvas::{Canvas, PixelFormat};
use crate::text::{FontId, TextAlign, TextEngine, TextStyle};
use crate::{Color, PixelRect, Rect};
use ultar_i18n::Lang;

const EMOJI: &[u8] = include_bytes!("../../tests/fixtures/emoji/NotoColorEmoji-Auswahl.ttf");

fn face() -> Face<'static> {
    Face::from_slice(EMOJI, 0).expect("the test font")
}

/// An engine whose first pack slot holds the emoji.
fn engine() -> TextEngine {
    let mut engine = TextEngine::new().expect("the embedded fonts");
    engine.fonts.hold_pack(0, face());
    engine
}

/// The picture of `ch` as large as `size` pixels per em makes it.
fn picture(ch: char, size: f32) -> GlyphMask {
    let face = face();
    let id = face.glyph_index(ch).expect("in the test font");
    paint(&face, id, size / face.units_per_em() as f32).expect("a coloured glyph")
}

fn px(mask: &GlyphMask, x: usize, y: usize) -> [u8; 4] {
    let p = mask.picture.as_ref().expect("a picture");
    let at = (y * p.width as usize + x) * 4;
    [p.rgba[at], p.rgba[at + 1], p.rgba[at + 2], p.rgba[at + 3]]
}

#[test]
fn a_face_is_yellow_and_beside_it_is_nothing() {
    let mask = picture('\u{1F600}', 100.0);
    assert!(mask.data.is_empty());
    // above the baseline, and a little before the pen
    assert!(mask.top < -90 && mask.left < 0, "{}", mask.top);
    let (w, h) = (mask.width, mask.height);
    assert_eq!(px(&mask, 0, 0), [0; 4]);
    assert_eq!(px(&mask, w - 1, h - 1), [0; 4]);
    // the forehead, in the middle and a quarter from above
    let at = px(&mask, w / 2, h / 4);
    assert!(at[0] > 230 && at[1] > 150 && at[2] < 130, "{at:?}");
    assert_eq!(at[3], 255);
}

#[test]
fn a_glyph_without_colours_and_an_absurd_size_paint_nothing() {
    let face = face();
    assert!(paint(&face, GlyphId(0), 0.1).is_none());
    let latin = Face::from_slice(FontId::Latin.bytes(), 0).expect("the embedded font");
    let h = latin.glyph_index('H').expect("an H");
    assert!(paint(&latin, h, 0.1).is_none());
    let huge = paint(&face, face.glyph_index('\u{1F600}').expect("a face"), 1.0e6);
    assert_eq!(huge, Some(GlyphMask::default()));
}

#[test]
fn a_large_picture_is_painted_smaller_and_drawn_enlarged() {
    let mask = picture('\u{1F600}', 2000.0);
    let p = mask.picture.as_ref().expect("a picture");
    assert!(mask.width > 2000 && p.width.max(p.height) as f32 <= MAX_EDGE);
    assert_eq!(p.rgba.len(), (p.width * p.height * 4) as usize);
}

/// The glyphs of `text`: the font and how many.
fn shaped(engine: &mut TextEngine, text: &str) -> Vec<FontId> {
    let layout = engine.layout(text, &TextStyle::new(40.0, Lang::En), None);
    let drawn = layout.glyphs.iter().filter(|g| g.advance > 0.0);
    drawn.map(|g| g.font).collect()
}

#[test]
fn what_belongs_together_is_one_picture() {
    let mut e = engine();
    let one = [FontId::Pack0];
    for text in [
        "\u{1F600}",
        "\u{2764}\u{FE0F}",
        "\u{1F469}\u{200D}\u{1F4BB}",
        "\u{1F1F8}\u{1F1FE}",
        "1\u{FE0F}\u{20E3}",
        "\u{1F44D}\u{1F3FD}",
    ] {
        assert_eq!(shaped(&mut e, text), one, "{text:?}");
    }
    // text beside it stays text, and so does the space between
    let beside = [FontId::Latin, FontId::Pack0, FontId::Latin, FontId::Latin];
    assert_eq!(shaped(&mut e, "a\u{1F600} 1"), beside);
    // a heart that asks for nothing is a sign, if a font of signs has it
    let heart = shaped(&mut e, "\u{2764}");
    let signs = crate::text::font_packs::load("Zsym");
    let slot = signs.first().map(|(slot, _)| FontId::PACKS[*slot]);
    assert_eq!(heart, [slot.unwrap_or(FontId::Pack0)]);
}

/// The colours of `text` on a dark ground, drawn with `ink`.
fn drawn(engine: &mut TextEngine, text: &str, ink: Color) -> Canvas {
    let mut canvas = Canvas::new(80, 60, PixelFormat::Rgba8).expect("a canvas");
    canvas.clear(Color::BLACK);
    let layout = engine.layout(text, &TextStyle::new(40.0, Lang::En), None);
    let area = Rect::new(4.0, 2.0, 72.0, 56.0);
    engine.draw(&mut canvas, &layout, area, TextAlign::Start, ink);
    canvas
}

#[test]
fn an_emoji_keeps_its_colours_whatever_the_ink_and_fades_with_it() {
    let mut e = engine();
    let mut cyan = Color::WHITE;
    cyan.r = 0;
    let other = drawn(&mut e, "\u{1F600}", cyan);
    let white = drawn(&mut e, "\u{1F600}", Color::WHITE);
    assert_eq!(other.data(), white.data());
    let whole = PixelRect::new(0, 0, 80, 60);
    let brightest = |c: &Canvas| {
        let rows = (whole.y0..whole.y1).flat_map(|y| (whole.x0..whole.x1).map(move |x| (x, y)));
        rows.filter_map(|(x, y)| c.pixel(x, y)).map(|p| p.r).max()
    };
    assert!(brightest(&white) > Some(240));
    let mut faint = Color::WHITE;
    faint.a = 64;
    let faded = drawn(&mut e, "\u{1F600}", faint);
    assert!(brightest(&faded) < Some(80), "{:?}", brightest(&faded));
    // painted once for both inks, whatever part of a pixel it stands at
    assert_eq!(e.glyph_cache_stats().entries, 1);
}

#[test]
fn layers_that_cut_and_shade_leave_no_hole() {
    // the laptop cuts with `SRC_IN`, the flag is shaded with `SOFT_LIGHT`
    let laptop = picture('\u{1F4BB}', 100.0);
    let middle = px(&laptop, laptop.width / 2, laptop.height / 2);
    assert_eq!(middle[3], 255, "{middle:?}");
    let mut e = engine();
    let flag = drawn(&mut e, "\u{1F1F8}\u{1F1FE}", Color::WHITE);
    let at = |x, y| flag.pixel(x, y).expect("within");
    // down the middle of it: green, white with red stars, black
    let down: Vec<Color> = (0..60).map(|y| at(28, y)).collect();
    let green = down.iter().position(|c| c.g > c.r + 40 && c.g > 90);
    let white = down.iter().position(|c| c.r.min(c.g).min(c.b) > 200);
    assert!(green.is_some() && green < white, "{down:?}");
}
