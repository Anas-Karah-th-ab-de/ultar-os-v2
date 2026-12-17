//! Boot protocol reports of keyboards and mice as Linux input events `(type, code, value)`.

pub const EV_SYN: u16 = 0;
pub const EV_KEY: u16 = 1;
pub const EV_REL: u16 = 2;
pub const REL_X: u16 = 0;
pub const REL_Y: u16 = 1;
pub const REL_WHEEL: u16 = 8;
pub const BTN_LEFT: u16 = 0x110;

/// Key codes of the modifier bits 0–7 (left control … right meta).
const MODIFIERS: [u16; 8] = [29, 42, 56, 125, 97, 54, 100, 126];

/// Key codes of the usages 0x04–0x65 (keyboard page).
const KEYS: [u16; 98] = [
    30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45,
    21, 44, // a–z
    2, 3, 4, 5, 6, 7, 8, 9, 10, 11, // 1–0
    28, 1, 14, 15, 57, 12, 13, 26, 27, 43, 43, 39, 40, 41, 51, 52, 53,
    58, // enter … caps lock
    59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88, // F1–F12
    99, 70, 119, 110, 102, 104, 111, 107, 109, 106, 105, 108, 103, // print … up
    69, 98, 55, 74, 78, 96, 79, 80, 81, 75, 76, 77, 71, 72, 73, 82, 83, // keypad
    86, 127, // 102nd key, menu
];

/// The Linux key code of a keyboard usage; `None` for none, errors (1–3) and unknown usages.
pub fn key_code(usage: u8) -> Option<u16> {
    KEYS.get(usage.checked_sub(4)? as usize).copied()
}

/// The key events between two boot keyboard reports (`[modifiers, reserved, six usages]`), ended by
/// a sync event; nothing for a report that is too short or reports a roll-over error.
pub fn keyboard(last: &[u8; 8], now: &[u8]) -> Vec<(u16, u16, i32)> {
    let Some(now) = now.get(..8) else {
        return Vec::new();
    };
    if now[2..].iter().any(|u| (1..=3).contains(u)) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (bit, &code) in MODIFIERS.iter().enumerate() {
        let (was, is) = (last[0] >> bit & 1, now[0] >> bit & 1);
        if was != is {
            out.push((EV_KEY, code, is as i32));
        }
    }
    for u in last[2..].iter().filter(|u| !now[2..].contains(u)) {
        out.extend(key_code(*u).map(|c| (EV_KEY, c, 0)));
    }
    for u in now[2..].iter().filter(|u| !last[2..].contains(u)) {
        out.extend(key_code(*u).map(|c| (EV_KEY, c, 1)));
    }
    if !out.is_empty() {
        out.push((EV_SYN, 0, 0));
    }
    out
}

/// The events of a boot mouse report (`[buttons, dx, dy, wheel?]`) after the buttons `last`.
pub fn mouse(last: u8, now: &[u8]) -> Vec<(u16, u16, i32)> {
    let Some(&[buttons, dx, dy]) = now.get(..3).and_then(|r| <&[u8; 3]>::try_from(r).ok()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for bit in 0..3u16 {
        let (was, is) = (last >> bit & 1, buttons >> bit & 1);
        if was != is {
            out.push((EV_KEY, BTN_LEFT + bit, is as i32));
        }
    }
    let wheel = now.get(3).copied().unwrap_or(0);
    for (code, v) in [(REL_X, dx), (REL_Y, dy), (REL_WHEEL, wheel)] {
        if v != 0 {
            out.push((EV_REL, code, v as i8 as i32));
        }
    }
    if !out.is_empty() {
        out.push((EV_SYN, 0, 0));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usages_map_to_key_codes() {
        assert_eq!(key_code(0x04), Some(30)); // a
        assert_eq!(key_code(0x1d), Some(44)); // z
        assert_eq!(key_code(0x27), Some(11)); // 0
        assert_eq!(key_code(0x28), Some(28)); // enter
        assert_eq!(key_code(0x39), Some(58)); // caps lock
        assert_eq!(key_code(0x45), Some(88)); // F12
        assert_eq!(key_code(0x52), Some(103)); // up
        assert_eq!(key_code(0x62), Some(82)); // keypad 0
        assert_eq!(key_code(0x65), Some(127));
        for none in [0, 1, 2, 3, 0x66, 0xff] {
            assert_eq!(key_code(none), None);
        }
    }

    #[test]
    fn keyboard_reports_become_presses_and_releases() {
        let none = [0u8; 8];
        let a = [0, 0, 4, 0, 0, 0, 0, 0];
        assert_eq!(keyboard(&none, &a), vec![(EV_KEY, 30, 1), (EV_SYN, 0, 0)]);
        assert_eq!(keyboard(&a, &none), vec![(EV_KEY, 30, 0), (EV_SYN, 0, 0)]);
        assert_eq!(keyboard(&a, &a), vec![]);
        let shift_b = [2, 0, 4, 5, 0, 0, 0, 0];
        assert_eq!(
            keyboard(&a, &shift_b),
            vec![(EV_KEY, 42, 1), (EV_KEY, 48, 1), (EV_SYN, 0, 0)]
        );
        // roll-over error and short reports change nothing
        assert_eq!(keyboard(&a, &[0, 0, 1, 1, 1, 1, 1, 1]), vec![]);
        assert_eq!(keyboard(&a, &[0, 0, 4]), vec![]);
        // an unknown usage is no key
        assert_eq!(keyboard(&none, &[0, 0, 0xf0, 0, 0, 0, 0, 0]), vec![]);
    }

    #[test]
    fn mouse_reports_become_buttons_and_motion() {
        assert_eq!(
            mouse(0, &[1, 5, 0xfb]),
            vec![
                (EV_KEY, BTN_LEFT, 1),
                (EV_REL, REL_X, 5),
                (EV_REL, REL_Y, -5),
                (EV_SYN, 0, 0)
            ]
        );
        assert_eq!(
            mouse(1, &[0, 0, 0, 0xff]),
            vec![
                (EV_KEY, BTN_LEFT, 0),
                (EV_REL, REL_WHEEL, -1),
                (EV_SYN, 0, 0)
            ]
        );
        assert_eq!(mouse(0, &[0, 0, 0, 0]), vec![]);
        assert_eq!(mouse(0, &[1, 2]), vec![]);
    }
}
