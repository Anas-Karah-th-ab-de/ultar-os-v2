//! Which picture a character asks for: one with its own colours (an emoji) or a sign in the colour of
//! the text (Unicode UTS #51 "Unicode Emoji").
//!
//! Many signs exist in both forms. Without anything beside it, a character has the form the
//! standard gives it (a red heart is an emoji by U+FE0F only, a face always is one); U+FE0F asks
//! for the coloured one, U+FE0E for the plain one, a skin tone and a keycap sign need the
//! coloured one.

use super::fonts::{FontId, Fonts};
use rustybuzz::ttf_parser::GlyphId;
use rustybuzz::Face;

/// Characters that are emoji without being asked (property `Emoji_Presentation`, Unicode 16; the
/// block from 1FA70 on as a whole, every new version adds some there).
const BY_ITSELF: &[(u32, u32)] = &[
    (0x231A, 0x231B),
    (0x23E9, 0x23EC),
    (0x23F0, 0x23F0),
    (0x23F3, 0x23F3),
    (0x25FD, 0x25FE),
    (0x2614, 0x2615),
    (0x2648, 0x2653),
    (0x267F, 0x267F),
    (0x2693, 0x2693),
    (0x26A1, 0x26A1),
    (0x26AA, 0x26AB),
    (0x26BD, 0x26BE),
    (0x26C4, 0x26C5),
    (0x26CE, 0x26CE),
    (0x26D4, 0x26D4),
    (0x26EA, 0x26EA),
    (0x26F2, 0x26F3),
    (0x26F5, 0x26F5),
    (0x26FA, 0x26FA),
    (0x26FD, 0x26FD),
    (0x2705, 0x2705),
    (0x270A, 0x270B),
    (0x2728, 0x2728),
    (0x274C, 0x274C),
    (0x274E, 0x274E),
    (0x2753, 0x2755),
    (0x2757, 0x2757),
    (0x2795, 0x2797),
    (0x27B0, 0x27B0),
    (0x27BF, 0x27BF),
    (0x2B1B, 0x2B1C),
    (0x2B50, 0x2B50),
    (0x2B55, 0x2B55),
    (0x1F004, 0x1F004),
    (0x1F0CF, 0x1F0CF),
    (0x1F18E, 0x1F18E),
    (0x1F191, 0x1F19A),
    (0x1F1E6, 0x1F1FF),
    (0x1F201, 0x1F201),
    (0x1F21A, 0x1F21A),
    (0x1F22F, 0x1F22F),
    (0x1F232, 0x1F236),
    (0x1F238, 0x1F23A),
    (0x1F250, 0x1F251),
    (0x1F300, 0x1F320),
    (0x1F32D, 0x1F335),
    (0x1F337, 0x1F37C),
    (0x1F37E, 0x1F393),
    (0x1F3A0, 0x1F3CA),
    (0x1F3CF, 0x1F3D3),
    (0x1F3E0, 0x1F3F0),
    (0x1F3F4, 0x1F3F4),
    (0x1F3F8, 0x1F43E),
    (0x1F440, 0x1F440),
    (0x1F442, 0x1F4FC),
    (0x1F4FF, 0x1F53D),
    (0x1F54B, 0x1F54E),
    (0x1F550, 0x1F567),
    (0x1F57A, 0x1F57A),
    (0x1F595, 0x1F596),
    (0x1F5A4, 0x1F5A4),
    (0x1F5FB, 0x1F64F),
    (0x1F680, 0x1F6C5),
    (0x1F6CC, 0x1F6CC),
    (0x1F6D0, 0x1F6D2),
    (0x1F6D5, 0x1F6D7),
    (0x1F6DC, 0x1F6DF),
    (0x1F6EB, 0x1F6EC),
    (0x1F6F4, 0x1F6FC),
    (0x1F7E0, 0x1F7EB),
    (0x1F7F0, 0x1F7F0),
    (0x1F90C, 0x1F93A),
    (0x1F93C, 0x1F945),
    (0x1F947, 0x1F9FF),
    (0x1FA70, 0x1FAFF),
];
const PLAIN: char = '\u{FE0E}';
const COLOURED: char = '\u{FE0F}';
const KEYCAP: char = '\u{20E3}';
/// Joins emoji to one picture.
pub(super) const JOINER: char = '\u{200D}';

fn is_skin_tone(ch: char) -> bool {
    matches!(u32::from(ch), 0x1F3FB..=0x1F3FF)
}

/// Whether `ch`, with `rest` after it in the text, asks for the picture with its own colours.
pub(super) fn is_coloured(ch: char, rest: &str) -> bool {
    let mut after = rest.chars();
    match after.next() {
        Some(PLAIN) => return false,
        // a digit is one only on a keycap
        Some(COLOURED) if ch.is_ascii() => return after.next() == Some(KEYCAP),
        Some(COLOURED) => return true,
        Some(KEYCAP) => return ch.is_ascii(),
        Some(next) if is_skin_tone(next) && !ch.is_ascii() => return true,
        _ => {}
    }
    let code = u32::from(ch);
    let place = BY_ITSELF.partition_point(|(_, last)| *last < code);
    let range = BY_ITSELF.get(place);
    range.is_some_and(|(first, _)| *first <= code)
}

/// Whether `ch` belongs to the picture before it: a joiner, a form or skin tone, the keycap, the
/// letters of a region's flag.
pub(super) fn belongs_to_the_one_before(ch: char) -> bool {
    matches!(ch, PLAIN | COLOURED | KEYCAP | JOINER)
        || is_skin_tone(ch)
        || matches!(u32::from(ch), 0xE0020..=0xE007F)
}

/// Whether the font brings colours of its own.
pub(super) fn has_colours(face: &Face<'_>) -> bool {
    face.tables().colr.is_some()
}

/// Whether the font has a picture with its own colours for `ch`.
pub(super) fn has_picture(face: &Face<'_>, ch: char) -> bool {
    let id = face.glyph_index(ch).unwrap_or(GlyphId(0));
    // (the digits of keycaps have no picture of their own, only the keycap has one)
    id.0 != 0 && has_colours(face) && (ch.is_ascii() || face.is_color_glyph(id))
}

impl Fonts {
    /// `true` when the font's glyphs bring their own colours (the emoji pack).
    pub(crate) fn has_colours(&self, id: FontId) -> bool {
        id.pack_slot().is_some() && has_colours(self.face(id))
    }

    fn picture_face(&self, ch: char) -> Option<FontId> {
        let mut packs = self.packs.iter().enumerate();
        let has = |face: &Face<'_>| has_picture(face, ch);
        let slot = packs.find(|(_, face)| face.as_ref().is_some_and(has))?.0;
        Some(FontId::PACKS[slot])
    }

    /// `true` when a loaded face has a picture of `ch` with its own colours.
    pub(crate) fn has_picture(&self, ch: char) -> bool {
        self.picture_face(ch).is_some()
    }

    /// The font of an emoji's picture: for a character that asks for one (`rest` is the text after
    /// it) and for all that belongs to it – what is joined to one picture has to be shaped with
    /// one font. `previous` is the character before it with its font. `None`: a character of
    /// text, or no such font is there ([`Fonts::pick`] then says which).
    pub(crate) fn pick_picture(
        &self,
        ch: char,
        rest: &str,
        previous: Option<(char, FontId)>,
    ) -> Option<FontId> {
        if let Some((before, font)) = previous.filter(|(_, font)| self.has_colours(*font)) {
            let joined = before == JOINER && self.has_glyph(font, ch);
            if joined || belongs_to_the_one_before(ch) {
                return Some(font);
            }
        }
        let asked = is_coloured(ch, rest);
        asked.then(|| self.picture_face(ch)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(text: &str) -> bool {
        let ch = text.chars().next().unwrap();
        is_coloured(ch, &text[ch.len_utf8()..])
    }

    #[test]
    fn the_table_is_sorted() {
        for pair in BY_ITSELF.windows(2) {
            assert!(pair[0].0 <= pair[0].1 && pair[0].1 < pair[1].0, "{pair:X?}");
        }
    }

    #[test]
    fn a_character_has_the_form_the_standard_gives_it_or_the_text_asks_for() {
        for emoji in [
            "\u{1F600}",          // a face
            "\u{231A}",           // a watch
            "\u{2764}\u{FE0F}",   // the heart, asked for
            "\u{1F1F8}\u{1F1FE}", // a flag
            "1\u{FE0F}\u{20E3}",  // a keycap
            "#\u{20E3}",
            "\u{261D}\u{1F3FD}", // a hand with its skin tone
            "\u{1FAEA}",         // new in Unicode 17
        ] {
            assert!(first(emoji), "{emoji:?}");
        }
        for sign in [
            "a",
            "1",
            "1\u{FE0F}",
            "\u{0639}",
            "\u{2192}",         // an arrow
            "\u{2713}",         // a check mark
            "\u{2764}",         // the heart as a sign
            "\u{231A}\u{FE0E}", // the watch, asked for as a sign
            "\u{1F321}",        // a thermometer
        ] {
            assert!(!first(sign), "{sign:?}");
        }
    }

    #[test]
    fn what_continues_a_picture() {
        for ch in ['\u{200D}', '\u{FE0F}', '\u{20E3}', '\u{1F3FB}', '\u{E0067}'] {
            assert!(belongs_to_the_one_before(ch), "{ch:?}");
        }
        for ch in ['a', ' ', '\u{1F600}', '\u{200C}'] {
            assert!(!belongs_to_the_one_before(ch), "{ch:?}");
        }
    }
}
