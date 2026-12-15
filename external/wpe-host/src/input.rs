//! Keys of the browser (evdev key codes, the character a key produced) as WPE key events: a
//! hardware code and a key symbol (the X11 values WPE uses), and the modifier bits.

use ultar_web::engine::KeyInput;

/// A key as WebKit takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// Press or release.
    pub pressed: bool,
    /// Hardware code: the evdev code plus 8.
    pub keycode: u32,
    /// Key symbol.
    pub keyval: u32,
    /// WPE modifier bits ([`modifiers`]).
    pub modifiers: u32,
}

/// No symbol for this key (`WPE_KEY_VoidSymbol`).
pub const VOID: u32 = 0x00ff_ffff;
/// `WPE_KEY_Return`.
pub const RETURN: u32 = 0xff0d;
/// The evdev code of the Enter key.
const ENTER_CODE: u16 = 28;

/// The WPE key of the browser's key input.
pub fn key(input: KeyInput) -> Key {
    let code = if is_ok(input.code) {
        ENTER_CODE
    } else {
        input.code
    };
    Key {
        pressed: input.pressed,
        keycode: u32::from(code) + 8,
        keyval: keyval(code, input.character),
        modifiers: modifiers(input.modifiers),
    }
}

/// The OK key of a remote control: `KEY_REPLY` (what Rockchip remotes send for the centre key),
/// `KEY_OK` and `KEY_SELECT`. A page gets Enter, which follows the link in focus.
fn is_ok(code: u16) -> bool {
    matches!(code, 232 | 352 | 353)
}

/// Browser bits (1 Shift, 2 Ctrl, 4 Alt, 8 Super) as WPE bits (1 Ctrl, 2 Shift, 4 Alt, 8 Meta).
pub fn modifiers(bits: u8) -> u32 {
    let mut out = 0;
    for (bit, wpe) in [(1, 2), (2, 1), (4, 4), (8, 8)] {
        if bits & bit != 0 {
            out |= wpe;
        }
    }
    out
}

/// The key symbol: the name of the key for Enter, Tab, the arrows …; else the character.
fn keyval(code: u16, character: u32) -> u32 {
    if let Some(named) = named(code) {
        return named;
    }
    match char::from_u32(character).filter(|c| !c.is_control()) {
        // Latin-1 has its own symbols, every other character is 0x01000000 + code point
        Some(c) if (c as u32) < 0x100 => c as u32,
        Some(c) => 0x0100_0000 | c as u32,
        None => VOID,
    }
}

fn named(code: u16) -> Option<u32> {
    Some(match code {
        1 => 0xff1b,                              // Escape
        14 => 0xff08,                             // BackSpace
        15 => 0xff09,                             // Tab
        28 => RETURN,                             // Return
        96 => 0xff8d,                             // KP_Enter
        29 => 0xffe3,                             // Control_L
        97 => 0xffe4,                             // Control_R
        42 => 0xffe1,                             // Shift_L
        54 => 0xffe2,                             // Shift_R
        56 => 0xffe9,                             // Alt_L
        100 => 0xffea,                            // Alt_R
        58 => 0xffe5,                             // Caps_Lock
        59..=68 => 0xffbe + u32::from(code - 59), // F1 … F10
        87 => 0xffc8,                             // F11
        88 => 0xffc9,                             // F12
        102 => 0xff50,                            // Home
        103 => 0xff52,                            // Up
        104 => 0xff55,                            // Page_Up
        105 => 0xff51,                            // Left
        106 => 0xff53,                            // Right
        107 => 0xff57,                            // End
        108 => 0xff54,                            // Down
        109 => 0xff56,                            // Page_Down
        110 => 0xff63,                            // Insert
        111 => 0xffff,                            // Delete
        125 => 0xffeb,                            // Super_L
        126 => 0xffec,                            // Super_R
        127 => 0xff67,                            // Menu
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(code: u16, character: char, modifiers: u8) -> KeyInput {
        KeyInput {
            code,
            character: character as u32,
            modifiers,
            pressed: true,
        }
    }

    #[test]
    fn letters_are_their_characters_and_named_keys_keep_their_names() {
        let a = key(input(30, 'a', 0));
        assert_eq!((a.keycode, a.keyval, a.modifiers), (38, 0x61, 0));
        let shifted = key(input(30, 'A', 1));
        assert_eq!(
            (shifted.keyval, shifted.modifiers),
            (0x41, 2),
            "Shift is WPE bit 2"
        );
        // Enter arrives with '\r' or '\n' as its character and stays Return
        assert_eq!(key(input(28, '\r', 0)).keyval, RETURN);
        assert_eq!(key(input(15, '\t', 0)).keyval, 0xff09);
        assert_eq!(key(input(108, '\0', 0)).keyval, 0xff54, "arrow down");
        assert_eq!(key(input(68, '\0', 0)).keyval, 0xffc7, "F10");
        assert_eq!(key(input(88, '\0', 0)).keyval, 0xffc9, "F12");
    }

    #[test]
    fn characters_outside_latin_1_use_the_unicode_range() {
        assert_eq!(key(input(30, 'ش', 0)).keyval, 0x0100_0000 | 0x0634);
        assert_eq!(key(input(40, 'ä', 0)).keyval, 0xe4);
        assert_eq!(key(input(3, '€', 4)).keyval, 0x0100_20ac);
        assert_eq!(
            key(input(200, '\0', 0)).keyval,
            VOID,
            "a key without name or character"
        );
    }

    #[test]
    fn the_ok_key_of_a_remote_is_enter_for_the_page() {
        for code in [232, 352, 353] {
            let ok = key(input(code, '\0', 0));
            assert_eq!((ok.keycode, ok.keyval), (36, RETURN), "code {code}");
        }
    }

    #[test]
    fn modifier_bits_are_translated_one_by_one() {
        assert_eq!(modifiers(0), 0);
        assert_eq!(modifiers(1), 2);
        assert_eq!(modifiers(2), 1);
        assert_eq!(modifiers(4 | 8), 4 | 8);
        assert_eq!(modifiers(0xff), 15, "unknown bits are dropped");
    }
}
