//! The language of the compositor's own drawing ([`super::Request::ConfigureLook`]): a BCP-47
//! tag (`ar`, `en`, `fa`, `ku-Arab`, `xx-long` …) of bounded length, checked on both ends of the
//! wire, so title bars and the compositor's texts follow every language installed as a pack.

use crate::wire::{Reader, WireError, Writer};

/// Longest tag on the wire (the usual limit of a BCP-47 tag in practice: 35 characters).
pub const MAX_LOOK_LANG: usize = 35;
/// Longest subtag (`-xxxxxxxx`).
const MAX_SUBTAG: usize = 8;

/// A checked language tag: ASCII letters and digits in subtags of one to eight characters,
/// separated by `-`, the first two to eight letters. Copyable, without allocation.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct LookLang {
    len: u8,
    bytes: [u8; MAX_LOOK_LANG],
}

impl LookLang {
    /// Arabic, the reference language and the standard.
    pub const AR: LookLang = LookLang::from_ascii(b"ar");
    /// English.
    pub const EN: LookLang = LookLang::from_ascii(b"en");

    const fn from_ascii(tag: &[u8]) -> LookLang {
        let mut bytes = [0u8; MAX_LOOK_LANG];
        let mut i = 0;
        while i < tag.len() {
            bytes[i] = tag[i];
            i += 1;
        }
        LookLang {
            len: tag.len() as u8,
            bytes,
        }
    }

    /// The tag of a settings word (`region.language`); `None` for anything that is not a
    /// well-formed tag. Whether the language is installed is decided by the compositor.
    pub fn parse(word: &str) -> Option<LookLang> {
        let tag = word.trim();
        well_formed(tag).then(|| LookLang::from_ascii(tag.as_bytes()))
    }

    /// Same as [`LookLang::parse`] (the name used by the display service).
    pub fn from_word(word: &str) -> Option<LookLang> {
        LookLang::parse(word)
    }

    /// The tag.
    pub fn as_str(&self) -> &str {
        // only ASCII letters, digits and `-` are ever stored
        core::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("ar")
    }

    /// Writes the tag (`u16` length + bytes).
    pub(super) fn encode(&self, w: &mut Writer) {
        w.str(self.as_str(), MAX_LOOK_LANG);
    }

    /// Reads a tag; anything longer or not well-formed is refused.
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<LookLang, WireError> {
        let text = r.str(MAX_LOOK_LANG)?;
        LookLang::parse(&text)
            .filter(|tag| tag.as_str() == text)
            .ok_or(WireError::BadValue)
    }
}

impl Default for LookLang {
    fn default() -> LookLang {
        LookLang::AR
    }
}

impl core::fmt::Debug for LookLang {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "LookLang({})", self.as_str())
    }
}

fn well_formed(tag: &str) -> bool {
    if tag.is_empty() || tag.len() > MAX_LOOK_LANG {
        return false;
    }
    tag.split('-').enumerate().all(|(i, sub)| {
        let fits = (1..=MAX_SUBTAG).contains(&sub.len());
        let chars = if i == 0 {
            sub.len() >= 2 && sub.bytes().all(|b| b.is_ascii_alphabetic())
        } else {
            sub.bytes().all(|b| b.is_ascii_alphanumeric())
        };
        fits && chars
    })
}

#[cfg(test)]
mod tests {
    use super::super::Request;
    use super::*;

    fn round_trip(tag: &str) -> Request {
        let look = Request::ConfigureLook {
            lang: LookLang::parse(tag).unwrap(),
            light: true,
        };
        let frame = look.encode().unwrap();
        let back = Request::decode(58, &frame[8..]).unwrap();
        assert_eq!(back, look, "{tag}");
        back
    }

    #[test]
    fn every_pack_language_round_trips() {
        for tag in [
            "ar",
            "en",
            "de",
            "fa",
            "ku-Arab",
            "xx-long",
            "xx-rtl",
            "sr-Latn-RS",
        ] {
            match round_trip(tag) {
                Request::ConfigureLook { lang, light } => {
                    assert_eq!(lang.as_str(), tag);
                    assert!(light);
                }
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(
            Request::ConfigureLook {
                lang: LookLang::AR,
                light: false
            }
            .opcode(),
            58
        );
        assert_eq!(LookLang::default(), LookLang::AR);
        assert_eq!(LookLang::from_word(" en "), Some(LookLang::EN));
        assert_eq!(format!("{:?}", LookLang::EN), "LookLang(en)");
    }

    #[test]
    fn malformed_and_too_long_tags_are_refused() {
        let long = "abcdefgh-".repeat(4) + "abc";
        assert!(long.len() == MAX_LOOK_LANG);
        assert!(LookLang::parse(&long).is_some());
        let longer = format!("{long}d");
        for bad in [
            "",
            "a",
            "1x",
            "ar_",
            "ar-",
            "-ar",
            "ar--sy",
            "ar sy",
            "عربي",
            "abcdefghi",
            "ar-abcdefghi",
            "ar.UTF-8",
            longer.as_str(),
        ] {
            assert_eq!(LookLang::parse(bad), None, "{bad:?}");
        }
        // on the wire: a malformed tag, a tag over the limit, a control character
        for body in [
            &b"\x02\x001x\x00"[..],
            b"\x03\x00a\x07b\x00",
            b"\x00\x00\x00",
        ] {
            assert!(Request::decode(58, body).is_err(), "{body:?}");
        }
        let mut over = vec![36u8, 0];
        over.extend([b'a'; 36]);
        over.push(0);
        assert!(Request::decode(58, &over).is_err());
        // a truncated body
        assert!(Request::decode(58, &[2, 0, b'a']).is_err());
    }
}
