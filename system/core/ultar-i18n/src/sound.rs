//! Names of sound devices, the same everywhere: the settings, the quick settings, the assistant.

use alloc::borrow::Cow;
use alloc::string::String;

use crate::numbers::format_uint;
use crate::pattern::Arg;
use crate::translator::Translator;
use crate::unseen::plain_name;

/// What a device is, by the words of the bus contract, and its catalog key.
const KINDS: [(&str, &str); 13] = [
    ("speakers", "sound.speakers"),
    ("headphones", "sound.headphones"),
    ("line_out", "sound.line_out"),
    ("digital_out", "sound.digital_out"),
    ("hdmi", "sound.hdmi"),
    ("displayport", "sound.displayport"),
    ("microphone", "sound.microphone"),
    ("built_in_microphone", "sound.built_in_microphone"),
    ("microphone_socket", "sound.microphone_socket"),
    ("line_in", "sound.line_in"),
    ("usb_headset", "sound.usb_headset"),
    ("usb_microphone", "sound.usb_microphone"),
    ("usb_speakers", "sound.usb_speakers"),
];

/// Catalog key of what a device is.
fn kind_key(kind: &str) -> &'static str {
    let known = KINDS.iter().find(|(word, _)| *word == kind);
    known.map_or("sound.other", |(_, key)| key)
}

/// The catalog key of a device that is called `name` in the language of `tr` for what it is, not by
/// a name of its own: to say it in another language.
pub fn key_of(name: &str, tr: &Translator) -> Option<&'static str> {
    let mut keys = KINDS.iter().map(|(_, key)| *key);
    keys.find(|key| tr.t(key) == name)
}

/// What a device says, everything in it to be seen; nothing when there is nothing to read in it.
fn said(text: &str) -> Cow<'_, str> {
    let seen = plain_name(text.trim());
    let blank = |c: char| c == '\u{FFFD}' || c.is_whitespace();
    if seen.chars().all(blank) {
        return Cow::Borrowed("");
    }
    seen
}

/// The name a sound device is shown with: the one it gives itself (`own`, a monitor's behind its
/// plug); without one who made it and what it is (`kind`: the word of the bus contract,
/// `audio::DeviceKind::word`). From 2 on `number` tells devices apart that read the same.
pub fn sound_name(kind: &str, own: &str, maker: &str, number: u8, tr: &Translator) -> String {
    let (own, maker, what) = (said(own), said(maker), tr.t(kind_key(kind)));
    let text = |key: &str, a: (&str, &str), b: (&str, &str)| {
        tr.t_args(key, &[(a.0, Arg::Str(a.1)), (b.0, Arg::Str(b.1))])
    };
    let name = match (kind, own.is_empty(), maker.is_empty()) {
        ("hdmi" | "displayport", false, _) => {
            text("sound.monitor", ("plug", &what), ("name", &own))
        }
        (_, false, _) => own.into_owned(),
        (_, true, false) => text("sound.made_by", ("maker", &maker), ("device", &what)),
        _ => what.into_owned(),
    };
    if number < 2 {
        return name;
    }
    let number = format_uint(u64::from(number), tr.lang());
    text("sound.numbered", ("name", &name), ("number", &number))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::Lang;

    fn name(lang: Lang, kind: &str, own: &str, maker: &str, number: u8) -> String {
        sound_name(kind, own, maker, number, &Translator::new(lang))
    }

    #[test]
    fn a_device_is_called_as_it_calls_itself() {
        for lang in [Lang::Ar, Lang::En, Lang::De] {
            let headset = name(lang, "usb_headset", " Jabra Link 380 ", "GN Audio", 0);
            assert_eq!(headset, "Jabra Link 380");
            assert_eq!(name(lang, "hdmi", "LG TV", "", 1), "HDMI: LG TV");
            assert_eq!(name(lang, "displayport", "", "", 0), "DisplayPort");
            assert_eq!(name(lang, "usb_headset", "H340", "", 2), "H340 2");
        }
        // a stranger's name: nothing in it is hidden, and one of nothing else is none
        let odd = "Kopf\u{202E}tesd\u{200B}";
        assert_eq!(
            name(Lang::De, "usb_headset", odd, "", 0),
            "Kopf\u{FFFD}tesd\u{FFFD}"
        );
        assert_eq!(
            name(Lang::De, "usb_microphone", "\u{200B} \u{7}", "", 0),
            "USB-Mikrofon"
        );
    }

    #[test]
    fn one_without_a_name_says_who_made_it_and_what_it_is() {
        let headset = |lang, maker| name(lang, "usb_headset", "", maker, 0);
        assert_eq!(headset(Lang::De, "Logitech"), "Logitech USB-Headset");
        assert_eq!(headset(Lang::En, "Logitech"), "Logitech USB headset");
        assert_eq!(headset(Lang::Ar, "Logitech"), "سماعة رأس USB من Logitech");
        assert_eq!(headset(Lang::De, ""), "USB-Headset");
        assert_eq!(
            name(Lang::De, "usb_speakers", "", "", 2),
            "Lautsprecher (USB) 2"
        );
        assert_eq!(name(Lang::De, "speakers", "", "", 0), "Lautsprecher");
        assert_eq!(
            name(Lang::De, "headphones", "", "", 0),
            "Kopfhöreranschluss"
        );
    }

    #[test]
    fn a_device_without_a_name_can_be_said_in_another_language() {
        let english = Translator::new(Lang::En);
        let told = |kind: &str, own: &str| name(Lang::En, kind, own, "", 0);
        let key = key_of(&told("headphones", ""), &english);
        assert_eq!(key, Some("sound.headphones"));
        let of_its_own = told("displayport", "VX3218");
        assert_eq!(of_its_own, "DisplayPort: VX3218");
        assert_eq!(key_of(&of_its_own, &english), None);
    }

    #[test]
    fn every_kind_has_words_of_its_own_in_every_language() {
        let kinds = "speakers headphones line_out digital_out hdmi displayport microphone \
                     built_in_microphone microphone_socket line_in usb_headset usb_microphone \
                     usb_speakers other";
        for lang in [Lang::Ar, Lang::En, Lang::De] {
            let mut all: Vec<String> = kinds.split(' ').map(|k| name(lang, k, "", "", 0)).collect();
            let n = all.len();
            assert!(
                all.iter().all(|t| !t.is_empty() && !t.contains("sound.")),
                "{all:?}"
            );
            all.sort();
            all.dedup();
            assert_eq!(all.len(), n, "{all:?}");
        }
    }
}
