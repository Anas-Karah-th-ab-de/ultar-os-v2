//! Physical keyboard layouts: Linux key code + modifiers → text.
//!
//! Arabic (PC 101, the layout Windows and Ubuntu call "Arabic") is the
//! default; US English is the second layout, German (QWERTZ, with AltGr
//! for `@ € { [ ] } \\ ~ |`) the third. Digits are 0–9 in all
//! (plan §3.4b). Super+Space, Ctrl+Shift and Alt+Shift switch
//! (`state/keys.rs`). The on-screen keyboard
//! (`platform/ultar-ime`) does not use this table: it commits text
//! through the input-method role.

use ultar_surface::proto::Modifiers;

/// A keyboard layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layout {
    /// Arabic (PC 101).
    Arabic,
    /// English (US).
    English,
    /// German (QWERTZ).
    German,
}

impl Layout {
    /// Wire and settings name (`ar`, `en`, `de`).
    pub fn name(self) -> &'static str {
        match self {
            Layout::Arabic => "ar",
            Layout::English => "en",
            Layout::German => "de",
        }
    }

    /// The layout of a name; `None` for unknown names.
    pub fn parse(name: &str) -> Option<Layout> {
        Some(match name {
            "ar" => Layout::Arabic,
            "en" => Layout::English,
            "de" => Layout::German,
            _ => return None,
        })
    }
}

/// What a key produces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// One character.
    Char(char),
    /// Several characters (the lam-alef keys).
    Text(&'static str),
    /// Nothing (modifier, function key, unknown).
    None,
}

const US: [&str; 4] = ["1234567890-=", "qwertyuiop[]", "asdfghjkl;'`", "zxcvbnm,./"];
const US_SHIFT: [&str; 4] = [
    "!@#$%^&*()_+",
    "QWERTYUIOP{}",
    "ASDFGHJKL:\"~",
    "ZXCVBNM<>?",
];
const DE: [&str; 4] = [
    "1234567890\u{DF}\u{B4}",
    "qwertzuiop\u{FC}+",
    "asdfghjkl\u{F6}\u{E4}^",
    "yxcvbnm,.-",
];
const DE_SHIFT: [&str; 4] = [
    "!\"\u{A7}$%&/()=?`",
    "QWERTZUIOP\u{DC}*",
    "ASDFGHJKL\u{D6}\u{C4}\u{B0}",
    "YXCVBNM;:_",
];
/// German AltGr (third level) of the keys that have one.
fn german_altgr(code: u16) -> Option<char> {
    Some(match code {
        3 => '\u{B2}',
        4 => '\u{B3}',
        8 => '{',
        9 => '[',
        10 => ']',
        11 => '}',
        12 => '\\',
        16 => '@',
        18 => '\u{20AC}',
        27 => '~',
        50 => '\u{B5}',
        86 => '|',
        _ => return None,
    })
}
/// Arabic rows; `#` stands for a multi-character key handled separately.
const AR: [&str; 4] = [
    "1234567890-=",
    "\u{636}\u{635}\u{62B}\u{642}\u{641}\u{63A}\u{639}\u{647}\u{62E}\u{62D}\u{62C}\u{62F}",
    "\u{634}\u{633}\u{64A}\u{628}\u{644}\u{627}\u{62A}\u{646}\u{645}\u{643}\u{637}\u{630}",
    "\u{626}\u{621}\u{624}\u{631}#\u{649}\u{629}\u{648}\u{632}\u{638}",
];
const AR_SHIFT: [&str; 4] = [
    "!@#$%^&*)(_+",
    "\u{64E}\u{64B}\u{64F}\u{64C}#\u{625}\u{2018}\u{F7}\u{D7}\u{61B}<>",
    "\u{650}\u{64D}][#\u{623}\u{640}\u{60C}/:\"~",
    "~\u{652}}{#\u{622}\u{2019},.\u{61F}",
];
/// First key code of each row.
const ROW_START: [u16; 4] = [2, 16, 30, 44];

/// Modifier bit of a key code, if it is a modifier.
pub fn modifier_bit(code: u16) -> Option<u8> {
    Some(match code {
        42 | 54 => Modifiers::SHIFT,
        29 | 97 => Modifiers::CTRL,
        56 => Modifiers::ALT,
        100 => Modifiers::ALT_GR,
        125 | 126 => Modifiers::SUPER,
        _ => return None,
    })
}

fn row_char(rows: &[&str; 4], code: u16) -> Option<char> {
    let (row, start) = ROW_START
        .iter()
        .enumerate()
        .rev()
        .find(|(_, &s)| code >= s)
        .map(|(i, &s)| (i, s))?;
    rows[row].chars().nth(usize::from(code - start))
}

/// The text of `code` in `layout` with `modifiers` (and Caps Lock).
pub fn translate(layout: Layout, code: u16, modifiers: Modifiers, caps: bool) -> Output {
    if modifiers.has(Modifiers::CTRL)
        || modifiers.has(Modifiers::ALT)
        || modifiers.has(Modifiers::SUPER)
    {
        // Shortcuts: report the Latin letter so Ctrl+C is Ctrl+C in Arabic too
        // (German: the letters where its keys have them, Ctrl+Z on the key labelled Z).
        let rows = if layout == Layout::German { &DE } else { &US };
        return match row_char(rows, code) {
            Some(c) if code < 58 && c.is_ascii() => Output::Char(c),
            _ => match row_char(&US, code) {
                Some(c) if code < 58 => Output::Char(c),
                _ => Output::None,
            },
        };
    }
    if layout == Layout::German {
        if modifiers.has(Modifiers::ALT_GR) {
            return german_altgr(code).map_or(Output::None, Output::Char);
        }
        match code {
            43 => {
                return Output::Char(if modifiers.has(Modifiers::SHIFT) {
                    '\''
                } else {
                    '#'
                })
            }
            86 => {
                return Output::Char(if modifiers.has(Modifiers::SHIFT) {
                    '>'
                } else {
                    '<'
                })
            }
            _ => {}
        }
    }
    match code {
        57 => return Output::Char(' '),
        15 => return Output::Char('\t'),
        28 | 96 => return Output::Char('\n'),
        43 => {
            return Output::Char(if modifiers.has(Modifiers::SHIFT) {
                '|'
            } else {
                '\\'
            })
        }
        _ => {}
    }
    if !(2..=53).contains(&code)
        || code == 14
        || code == 15
        || code == 28
        || code == 29
        || code == 42
    {
        return Output::None;
    }
    let shift = modifiers.has(Modifiers::SHIFT);
    match layout {
        Layout::English => {
            let letter = row_char(&US, code).is_some_and(|c| c.is_ascii_alphabetic());
            let upper = shift ^ (caps && letter);
            let rows = if upper { &US_SHIFT } else { &US };
            row_char(rows, code).map_or(Output::None, Output::Char)
        }
        Layout::German => {
            let letter = row_char(&DE, code).is_some_and(char::is_alphabetic) && code != 12;
            let upper = shift ^ (caps && letter);
            let rows = if upper { &DE_SHIFT } else { &DE };
            row_char(rows, code).map_or(Output::None, Output::Char)
        }
        Layout::Arabic => {
            let rows = if shift { &AR_SHIFT } else { &AR };
            match row_char(rows, code) {
                Some('#') if code == 48 => Output::Text(match shift {
                    false => "\u{644}\u{627}",
                    true => "\u{644}\u{622}",
                }),
                Some('#') if code == 20 => Output::Text("\u{644}\u{625}"),
                Some('#') if code == 34 => Output::Text("\u{644}\u{623}"),
                Some('#') => Output::Char('#'),
                Some(c) => Output::Char(c),
                None => Output::None,
            }
        }
    }
}

/// The key that types `c` and whether Shift is held for it: in `layout`, else in any.
pub fn key_of(layout: Layout, c: char) -> Option<(u16, bool)> {
    let layouts = [layout, Layout::English, Layout::German, Layout::Arabic];
    layouts.into_iter().find_map(|layout| {
        [false, true].into_iter().find_map(|shift| {
            let held = Modifiers(if shift { Modifiers::SHIFT } else { 0 });
            let types = |&code: &u16| translate(layout, code, held, false) == Output::Char(c);
            (2..=86).find(types).map(|code| (code, shift))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers(0);
    const SHIFT: Modifiers = Modifiers(Modifiers::SHIFT);

    #[test]
    fn english_layout() {
        assert_eq!(
            translate(Layout::English, 30, NONE, false),
            Output::Char('a')
        );
        assert_eq!(
            translate(Layout::English, 30, SHIFT, false),
            Output::Char('A')
        );
        assert_eq!(
            translate(Layout::English, 30, NONE, true),
            Output::Char('A')
        );
        assert_eq!(
            translate(Layout::English, 30, SHIFT, true),
            Output::Char('a')
        );
        assert_eq!(translate(Layout::English, 2, NONE, true), Output::Char('1'));
        assert_eq!(
            translate(Layout::English, 2, SHIFT, false),
            Output::Char('!')
        );
        assert_eq!(
            translate(Layout::English, 53, NONE, false),
            Output::Char('/')
        );
        assert_eq!(
            translate(Layout::English, 57, NONE, false),
            Output::Char(' ')
        );
        assert_eq!(
            translate(Layout::English, 43, SHIFT, false),
            Output::Char('|')
        );
        assert_eq!(translate(Layout::English, 14, NONE, false), Output::None);
        assert_eq!(translate(Layout::English, 59, NONE, false), Output::None);
        assert_eq!(translate(Layout::English, 1, NONE, false), Output::None);
    }

    #[test]
    fn arabic_layout_with_western_digits() {
        assert_eq!(
            translate(Layout::Arabic, 30, NONE, false),
            Output::Char('ش')
        );
        assert_eq!(
            translate(Layout::Arabic, 16, NONE, false),
            Output::Char('ض')
        );
        assert_eq!(
            translate(Layout::Arabic, 41, NONE, false),
            Output::Char('ذ')
        );
        assert_eq!(
            translate(Layout::Arabic, 53, NONE, false),
            Output::Char('ظ')
        );
        assert_eq!(
            translate(Layout::Arabic, 53, SHIFT, false),
            Output::Char('؟')
        );
        assert_eq!(translate(Layout::Arabic, 2, NONE, false), Output::Char('1'));
        assert_eq!(
            translate(Layout::Arabic, 48, NONE, false),
            Output::Text("لا")
        );
        assert_eq!(
            translate(Layout::Arabic, 48, SHIFT, false),
            Output::Text("لآ")
        );
        assert_eq!(
            translate(Layout::Arabic, 20, SHIFT, false),
            Output::Text("لإ")
        );
        assert_eq!(
            translate(Layout::Arabic, 34, SHIFT, false),
            Output::Text("لأ")
        );
        assert_eq!(
            translate(Layout::Arabic, 4, SHIFT, false),
            Output::Char('#')
        );
        assert_eq!(
            translate(Layout::Arabic, 16, SHIFT, false),
            Output::Char('\u{64E}')
        );
    }

    #[test]
    fn shortcuts_and_table_shape() {
        // Shortcuts use the Latin letter.
        let ctrl = Modifiers(Modifiers::CTRL);
        assert_eq!(
            translate(Layout::Arabic, 46, ctrl, false),
            Output::Char('c')
        );
        assert_eq!(translate(Layout::Arabic, 59, ctrl, false), Output::None);
        for row in AR.iter().chain(AR_SHIFT.iter()) {
            assert_eq!(
                row.chars().count(),
                if row.starts_with('\u{626}') || row.starts_with('~') {
                    10
                } else {
                    12
                },
                "{row}"
            );
        }
    }

    #[test]
    fn german_layout() {
        let altgr = Modifiers(Modifiers::ALT_GR);
        let ctrl = Modifiers(Modifiers::CTRL);
        assert_eq!(
            translate(Layout::German, 21, NONE, false),
            Output::Char('z')
        );
        assert_eq!(
            translate(Layout::German, 44, NONE, false),
            Output::Char('y')
        );
        assert_eq!(
            translate(Layout::German, 26, NONE, false),
            Output::Char('ü')
        );
        assert_eq!(translate(Layout::German, 26, NONE, true), Output::Char('Ü'));
        assert_eq!(translate(Layout::German, 12, NONE, true), Output::Char('ß'));
        assert_eq!(
            translate(Layout::German, 3, SHIFT, false),
            Output::Char('"')
        );
        assert_eq!(
            translate(Layout::German, 16, altgr, false),
            Output::Char('@')
        );
        assert_eq!(
            translate(Layout::German, 18, altgr, false),
            Output::Char('€')
        );
        assert_eq!(
            translate(Layout::German, 86, NONE, false),
            Output::Char('<')
        );
        assert_eq!(
            translate(Layout::German, 43, NONE, false),
            Output::Char('#')
        );
        assert_eq!(translate(Layout::German, 2, NONE, false), Output::Char('1'));
        // Ctrl+Z on the key labelled Z; non-letters fall back to the US letter.
        assert_eq!(
            translate(Layout::German, 21, ctrl, false),
            Output::Char('z')
        );
        assert_eq!(
            translate(Layout::German, 26, ctrl, false),
            Output::Char('[')
        );
        for rows in [&DE, &DE_SHIFT] {
            let n: Vec<usize> = rows.iter().map(|r| r.chars().count()).collect();
            assert_eq!(n, [12, 12, 12, 10]);
        }
        for l in [Layout::Arabic, Layout::English, Layout::German] {
            assert_eq!(Layout::parse(l.name()), Some(l));
        }
        assert_eq!(Layout::parse("fr"), None);
    }

    #[test]
    fn modifier_bits() {
        assert_eq!(modifier_bit(42), Some(Modifiers::SHIFT));
        assert_eq!(modifier_bit(97), Some(Modifiers::CTRL));
        assert_eq!(modifier_bit(125), Some(Modifiers::SUPER));
        assert_eq!(modifier_bit(100), Some(Modifiers::ALT_GR));
        assert_eq!(modifier_bit(56), Some(Modifiers::ALT));
        assert_eq!(modifier_bit(30), None);
    }

    #[test]
    fn the_key_of_a_character_is_found_in_its_layout_first() {
        assert_eq!(key_of(Layout::English, 'a'), Some((30, false)));
        assert_eq!(key_of(Layout::English, 'A'), Some((30, true)));
        assert_eq!(key_of(Layout::English, 'z'), Some((44, false)));
        assert_eq!(key_of(Layout::German, 'z'), Some((21, false)));
        assert_eq!(key_of(Layout::Arabic, 'a'), Some((30, false)), "of another");
        assert_eq!(key_of(Layout::English, '\u{634}'), Some((30, false)));
        assert_eq!(key_of(Layout::English, ' '), Some((57, false)));
        assert_eq!(key_of(Layout::English, '\u{4e2d}'), None);
    }
}
