//! Who a card is, in its own words: the strings its device descriptor names (USB 2.0 §9.6.1, §9.6.7), and the lines
//! the kernel keeps of them for `/proc/ultar/ton`. The kernel's driver and the driver process ask and write the same
//! way.
//!
//! What a device says of itself is a stranger's text: it is cut, and nothing in it ends a line. How it is shown is
//! decided where it is shown.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Longest text kept of one string (characters).
pub const MAX_CHARS: usize = 64;
/// Longest report taken from a driver process (bytes).
pub const MAX_REPORT: usize = 2048;
/// What a report may say; any other line is left out.
const KEYS: [&str; 5] = ["kennung", "ort", "hersteller", "name", "serie"];
/// The two sides of the built-in card, and what may follow them (`ultar_hda::ways::Ways::about`).
const SIDES: [&str; 2] = ["ausgang", "eingang"];
const OF_A_SIDE: [&str; 5] = ["", "-fest", "-buchse", "-steckt", "-nutzt"];
/// English (United States), the language almost every device has its strings in.
const ENGLISH: u16 = 0x0409;
/// Descriptor type of a string.
const STRING: u8 = 3;

/// A control request: `bmRequestType`, `bRequest`, `wValue`, `wIndex`, `wLength`.
pub type Request = (u8, u8, u16, u16, u16);

/// The request for string `index` in `language` (`0, 0`: which languages there are).
fn string_request(index: u8, language: u16) -> Request {
    (
        0x80,
        6,
        u16::from(STRING) << 8 | u16::from(index),
        language,
        255,
    )
}

/// The UTF-16 units of a string descriptor; none when it is not one.
fn units(d: &[u8]) -> Vec<u16> {
    let len = d.first().map_or(0, |l| usize::from(*l)).min(d.len());
    if len < 4 || d[1] != STRING {
        return Vec::new();
    }
    d[2..len]
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect()
}

/// The language to ask in, from string descriptor 0: English where the device has it, else its first.
fn language(d: &[u8]) -> Option<u16> {
    let all = units(d);
    let english = all.iter().find(|l| **l == ENGLISH);
    english.or(all.first()).copied()
}

/// `text` as it may stand in one line of the report.
fn line(text: impl Iterator<Item = char>) -> String {
    let seen = text.map(|c| {
        if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
            '\u{FFFD}'
        } else {
            c
        }
    });
    let cut: String = seen.take(MAX_CHARS).collect();
    String::from(cut.trim())
}

/// The text of a string descriptor (some devices fill the rest with zeros).
fn text(d: &[u8]) -> String {
    let chars = char::decode_utf16(units(d)).map(|c| c.unwrap_or('\u{FFFD}'));
    line(chars.take_while(|c| *c != '\0'))
}

/// Maker, name and serial number of the device with descriptor `dd`; `get` makes a control request and returns what
/// came. A device that does not say which languages it has is asked nothing more.
pub fn strings(dd: &[u8], mut get: impl FnMut(Request) -> Option<Vec<u8>>) -> [String; 3] {
    let mut out = [String::new(), String::new(), String::new()];
    let named = [14, 15, 16].map(|at| dd.get(at).copied().unwrap_or(0));
    if named == [0; 3] {
        return out;
    }
    let Some(language) = get(string_request(0, 0)).and_then(|d| language(&d)) else {
        return out;
    };
    for (to, index) in out.iter_mut().zip(named).filter(|(_, index)| *index != 0) {
        if let Some(d) = get(string_request(index, language)) {
            *to = text(&d);
        }
    }
    out
}

/// The lines about the device with descriptor `dd` that is plugged in at `place`, with its [`strings`].
pub fn report(dd: &[u8], place: &str, [maker, name, serial]: &[String; 3]) -> String {
    let id = |at: usize| {
        dd.get(at..at + 2)
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
    };
    let mut out = format!("kennung={:04x}:{:04x}\nort={place}\n", id(8), id(10));
    for (key, value) in [("hersteller", maker), ("name", name), ("serie", serial)] {
        if !value.is_empty() {
            out += &format!("{key}={value}\n");
        }
    }
    out
}

/// What of a driver process's report is taken: the lines a report has, each cut like a string. The process counts the
/// places below its controller; which controller that is (`at`) goes in front.
pub fn checked(report: &str, at: &str) -> String {
    let mut out = String::new();
    let of_a_side = |key: &str| {
        let mut rest = SIDES.iter().filter_map(|s| key.strip_prefix(s));
        rest.any(|r| OF_A_SIDE.contains(&r))
    };
    for (key, value) in report.lines().filter_map(|l| l.split_once('=')) {
        if KEYS.contains(&key) || of_a_side(key) {
            let value = line(value.chars());
            out += &if key == "ort" {
                format!("ort={at}-{value}\n")
            } else {
                format!("{key}={value}\n")
            };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The device descriptor of a headset with its three strings at `named`.
    fn device(named: [u8; 3]) -> Vec<u8> {
        let mut dd = alloc::vec![0u8; 18];
        (dd[0], dd[1]) = (18, 1);
        dd[8..12].copy_from_slice(&[0x6d, 0x04, 0x8f, 0x0a]);
        dd[14..17].copy_from_slice(&named);
        dd
    }

    fn string(units: &[u16]) -> Vec<u8> {
        let mut d = alloc::vec![(2 + units.len() * 2) as u8, STRING];
        d.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        d
    }

    fn utf16(text: &str) -> Vec<u8> {
        string(&text.encode_utf16().collect::<Vec<_>>())
    }

    /// Asks a device whose strings are `all` (index 0: its languages); also what it was asked.
    fn ask(dd: &[u8], all: &[Option<Vec<u8>>]) -> ([String; 3], Vec<Request>) {
        let mut asked = Vec::new();
        let got = strings(dd, |r| {
            asked.push(r);
            all.get(usize::from(r.2 & 0xff)).cloned().flatten()
        });
        (got, asked)
    }

    #[test]
    fn a_headset_says_who_it_is() {
        let all = [
            Some(string(&[0x0407, 0x0409])),
            Some(utf16("Logitech")),
            Some(utf16("USB Headset H340 ")),
            Some(utf16("0123")),
        ];
        let dd = device([1, 2, 3]);
        let (got, asked) = ask(&dd, &all);
        assert_eq!(got, ["Logitech", "USB Headset H340", "0123"]);
        assert_eq!(asked[1], (0x80, 6, 0x0301, 0x0409, 255), "in English");
        assert_eq!(
            report(&dd, "1-2.1", &got),
            "kennung=046d:0a8f\nort=1-2.1\nhersteller=Logitech\nname=USB Headset H340\nserie=0123\n"
        );
    }

    #[test]
    fn a_device_without_strings_is_asked_nothing_more() {
        let (got, asked) = ask(&device([0, 0, 0]), &[]);
        assert_eq!((got, asked.len()), (Default::default(), 0));
        let (got, asked) = ask(&device([1, 2, 3]), &[None]);
        assert_eq!(
            (got, asked.len()),
            (Default::default(), 1),
            "no answer to the first"
        );
        // it has only a name, and that in its own language
        let all = [Some(string(&[0x0407])), None, Some(utf16("Mikrofon"))];
        let (got, asked) = ask(&device([0, 2, 0]), &all);
        assert_eq!(got, ["", "Mikrofon", ""]);
        assert_eq!(asked[1], (0x80, 6, 0x0302, 0x0407, 255));
        assert_eq!(
            report(&device([0, 2, 0]), "2", &got),
            "kennung=046d:0a8f\nort=2\nname=Mikrofon\n"
        );
    }

    #[test]
    fn a_strangers_text_ends_no_line_and_is_cut() {
        let languages = Some(string(&[0x0409]));
        let ask_name =
            |d: Vec<u8>| ask(&device([0, 2, 0]), &[languages.clone(), None, Some(d)]).0[1].clone();
        assert_eq!(
            ask_name(utf16("A\nserie=1\u{2028}\u{7}B")),
            "A\u{FFFD}serie=1\u{FFFD}\u{FFFD}B"
        );
        assert_eq!(ask_name(utf16(&"x".repeat(100))).len(), MAX_CHARS);
        assert_eq!(ask_name(utf16("DAC\0\0junk")), "DAC");
        // half a pair, a length that lies, another descriptor, nothing at all
        assert_eq!(ask_name(string(&[0xd800, 0x41])), "\u{FFFD}A");
        assert_eq!(ask_name(alloc::vec![255, STRING, 0x41, 0, 0x42]), "A");
        assert_eq!(ask_name(alloc::vec![6, 2, 0x41, 0, 0x42, 0]), "");
        assert_eq!(ask_name(Vec::new()), "");
    }

    #[test]
    fn of_a_process_only_the_lines_of_a_report_are_taken() {
        let said = "[pcm]\nkennung=1:2\nname=A\u{7}B\nspielt=nein\nausgang=lautsprecher\nserie\n";
        assert_eq!(
            checked(said, "0"),
            "kennung=1:2\nname=A\u{FFFD}B\nausgang=lautsprecher\n"
        );
        let ends = "ausgang=kopfhoerer\nausgang-fest=lautsprecher\nausgang-buchse=kopfhoerer\n\
                    ausgang-steckt=ja\nausgang-nutzt=buchse\neingang=\neingang-nutzt=fest\n";
        assert_eq!(
            checked(&format!("{ends}ausgang-x=1\nausgan=2\n"), "0"),
            ends
        );
        assert_eq!(
            checked(&format!("name={}", "x".repeat(500)), "0").len(),
            5 + MAX_CHARS + 1
        );
        let strings = ["L".into(), "H".into(), String::new()];
        let own = report(&device([1, 2, 3]), "2.1", &strings);
        assert_eq!(
            checked(&own, "00:14.0"),
            report(&device([1, 2, 3]), "00:14.0-2.1", &strings)
        );
    }
}
