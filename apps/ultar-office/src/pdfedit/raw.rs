//! The raw text of PDF objects: the entries of a dictionary as they stand in the file, a
//! dictionary written again with some entries replaced, and names, strings and numbers
//! written out. Values that are not touched are copied byte for byte (references stay
//! references, nested dictionaries keep their spelling).

use hayro::hayro_syntax::object::{MaybeRef, Name, ObjRef, Object};
use hayro::hayro_syntax::reader::{Reader, ReaderExt};
use std::fmt::Write as _;

/// The entries of a dictionary's raw text (`<< … >>`) in order: the key (unescaped) and the
/// value's raw text. `None` when the text is not a dictionary.
pub(crate) fn entries(raw: &[u8]) -> Option<Vec<(Vec<u8>, &[u8])>> {
    let mut r = Reader::new(raw);
    r.skip_white_spaces_and_comments();
    if r.peek_bytes(2)? != b"<<" {
        return None;
    }
    r.skip_bytes(2)?;
    let mut out = Vec::new();
    loop {
        r.skip_white_spaces_and_comments();
        if r.peek_bytes(2) == Some(b">>") {
            return Some(out);
        }
        let key = r.read_without_context::<Name<'_>>()?;
        r.skip_white_spaces_and_comments();
        let value = r.skip::<MaybeRef<Object<'_>>>(false)?;
        out.push((key.to_vec(), value));
    }
}

/// The items of an array's raw text (with or without its brackets) in order: each one's raw
/// text, and the reference it is, if it is one.
pub(crate) fn items(raw: &[u8]) -> Option<Vec<(&[u8], Option<ObjRef>)>> {
    let raw = raw.trim_ascii();
    let inner = match raw.strip_prefix(b"[") {
        Some(rest) => rest.strip_suffix(b"]")?,
        None => raw,
    };
    let mut r = Reader::new(inner);
    let mut out = Vec::new();
    loop {
        r.skip_white_spaces_and_comments();
        if r.at_end() {
            return Some(out);
        }
        let item = r.skip::<MaybeRef<Object<'_>>>(false)?;
        let mut one = Reader::new(item);
        out.push((item, one.read_without_context::<ObjRef>()));
    }
}

/// The raw text of one entry's value.
pub(crate) fn value<'a>(raw: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    entries(raw)?
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
}

/// The dictionary `raw` written again: the entries named in `set` get the new raw values
/// (added at the end when they were missing), the ones in `drop` are left out, all others
/// stay as they were.
pub(crate) fn rewrite(raw: &[u8], set: &[(&[u8], &[u8])], drop: &[&[u8]]) -> Option<Vec<u8>> {
    let mut out = b"<<".to_vec();
    for (key, value) in entries(raw)? {
        if set.iter().any(|(k, _)| *k == key.as_slice()) || drop.contains(&key.as_slice()) {
            continue;
        }
        push_entry(&mut out, &key, value);
    }
    for (key, value) in set {
        push_entry(&mut out, key, value);
    }
    out.extend_from_slice(b"\n>>");
    Some(out)
}

fn push_entry(out: &mut Vec<u8>, key: &[u8], value: &[u8]) {
    out.push(b'\n');
    name(out, key);
    out.push(b' ');
    out.extend_from_slice(value);
}

/// Writes `/key`, escaping what a name may not hold as `#xx` (§7.3.5).
pub(crate) fn name(out: &mut Vec<u8>, key: &[u8]) {
    out.push(b'/');
    for &b in key {
        let regular = b.is_ascii_graphic() && !b"()<>[]{}/%#".contains(&b);
        if regular {
            out.push(b);
        } else {
            out.extend_from_slice(format!("#{b:02X}").as_bytes());
        }
    }
}

/// A PDF text string (§7.9.2.2): a literal string for plain ASCII, UTF-16BE with its byte
/// order mark (as a hex string) for anything else, so every script is kept.
pub(crate) fn text(s: &str) -> Vec<u8> {
    if s.bytes().all(|b| (0x20..0x7F).contains(&b)) {
        let mut out = b"(".to_vec();
        for b in s.bytes() {
            if matches!(b, b'(' | b')' | b'\\') {
                out.push(b'\\');
            }
            out.push(b);
        }
        out.push(b')');
        return out;
    }
    let mut out = String::from("<FEFF");
    for unit in s.encode_utf16() {
        let _ = write!(out, "{unit:04X}");
    }
    out.push('>');
    out.into_bytes()
}

/// A number with at most three decimals and no trailing zeros.
pub(crate) fn num(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

/// The last place of `needle` in `hay`.
pub(crate) fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

/// The first place of `needle` in `hay`.
pub(crate) fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_keep_references_and_nested_values() {
        let raw = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792]\n/Res << /F << /F1 5 0 R >> >> /N#20x 1.5 >>";
        let e = entries(raw).unwrap_or_default();
        let keys: Vec<&[u8]> = e.iter().map(|(k, _)| k.as_slice()).collect();
        assert_eq!(keys, [&b"Type"[..], b"Parent", b"MediaBox", b"Res", b"N x"]);
        assert_eq!(e[1].1, b"2 0 R");
        assert_eq!(e[3].1, b"<< /F << /F1 5 0 R >> >>");
        let out = rewrite(
            raw,
            &[(b"Parent", b"9 0 R"), (b"Annots", b"[7 0 R]")],
            &[b"Type"],
        )
        .unwrap_or_default();
        let again = entries(&out).unwrap_or_default();
        assert_eq!(value(&out, b"Parent"), Some(&b"9 0 R"[..]));
        assert_eq!(value(&out, b"Annots"), Some(&b"[7 0 R]"[..]));
        assert_eq!(value(&out, b"N x"), Some(&b"1.5"[..]));
        assert!(again.iter().all(|(k, _)| k != b"Type"));
    }

    #[test]
    fn strings_and_numbers_are_written_as_pdf_wants() {
        assert_eq!(text("a(b)\\"), b"(a\\(b\\)\\\\)".to_vec());
        assert_eq!(text("سلام"), b"<FEFF0633064406270645>".to_vec());
        assert_eq!(num(1.0), "1");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(2.5), "2.5");
        let mut n = Vec::new();
        name(&mut n, b"A B/C");
        assert_eq!(n, b"/A#20B#2FC".to_vec());
    }
}
