//! Links in the output: web addresses (`http://`, `https://`), `files://` URIs and paths in the
//! person's places (`/areas/<place>/…` as the terminal's cell sees them, `~/…` for the home
//! place). Ctrl+click opens one with the app the system chose for it (the launcher decides,
//! the terminal only asks).

use ultar_textview::Pos;

/// Longest link taken (a longer run of characters is no link).
pub const MAX_LINK: usize = 2048;

/// A link in one line of output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Byte range in the line.
    pub start: usize,
    pub end: usize,
    /// What to open: the web address or a `files://` URI.
    pub uri: String,
}

/// Characters that end a link when they stand at its end (punctuation of the sentence around).
const TRAILING: &[char] = &[
    '.', ',', ';', ':', '!', '?', ')', ']', '}', '\'', '"', '»', '،', '؛', '>',
];

/// Every link in `line`.
pub fn links(line: &str) -> Vec<Link> {
    let mut out = Vec::new();
    let mut pos = 0;
    for word in line.split_inclusive(char::is_whitespace) {
        let start = pos;
        pos += word.len();
        let word = word.trim_end_matches(char::is_whitespace);
        // a link in brackets or quotes: skip what opens it
        let lead = word.len()
            - word
                .trim_start_matches(['(', '[', '{', '<', '"', '\'', '«'])
                .len();
        let body = word[lead..].trim_end_matches(TRAILING);
        if body.is_empty() || body.len() > MAX_LINK || body.chars().any(char::is_control) {
            continue;
        }
        if let Some(uri) = uri_of(body) {
            out.push(Link {
                start: start + lead,
                end: start + lead + body.len(),
                uri,
            });
        }
    }
    out
}

/// The link at byte `byte` of `line`, if any.
pub fn link_at(line: &str, byte: usize) -> Option<Link> {
    links(line)
        .into_iter()
        .find(|l| l.start <= byte && byte < l.end)
}

/// The link under `pos` in `lines`.
pub fn link_at_pos(lines: &[String], pos: Pos) -> Option<Link> {
    link_at(lines.get(pos.line)?, pos.byte)
}

fn uri_of(text: &str) -> Option<String> {
    for scheme in ["https://", "http://"] {
        if text.len() > scheme.len() && starts_with_ignore_case(text, scheme) {
            let host = &text[scheme.len()..];
            return host
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '[')
                .then(|| text.to_owned());
        }
    }
    if let Some(rest) = text.strip_prefix("files://") {
        return (!rest.is_empty()).then(|| text.to_owned());
    }
    if let Some(rest) = text.strip_prefix("/areas/") {
        return files_uri(rest);
    }
    if let Some(rest) = text.strip_prefix("~/") {
        return files_uri(&format!("home/{rest}"));
    }
    None
}

fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

/// `files://<place>/<path>` for `place/path` (each name percent-encoded); `None` for a place
/// alone, `.` or `..` in the path.
fn files_uri(rest: &str) -> Option<String> {
    let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 || parts.iter().any(|p| *p == "." || *p == "..") {
        return None;
    }
    let mut uri = String::from("files:/");
    for p in parts {
        uri.push('/');
        encode(p, &mut uri);
    }
    Some(uri)
}

fn encode(part: &str, out: &mut String) {
    for b in part.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_addresses_are_found_without_the_punctuation_around_them() {
        let l = "see (https://ultar.code-craft.tech/why/), or http://x.org.";
        let found = links(l);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].uri, "https://ultar.code-craft.tech/why/");
        assert_eq!(
            &l[found[0].start..found[0].end],
            "https://ultar.code-craft.tech/why/"
        );
        assert_eq!(found[1].uri, "http://x.org");
    }

    #[test]
    fn paths_in_the_places_become_files_uris() {
        let found = links("محفوظ في /areas/documents/تقرير.pdf");
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].uri,
            "files://documents/%D8%AA%D9%82%D8%B1%D9%8A%D8%B1.pdf"
        );
        assert_eq!(links("~/notes/a b")[0].uri, "files://home/notes/a");
        assert_eq!(links("~/x.txt")[0].uri, "files://home/x.txt");
    }

    #[test]
    fn no_link_where_none_is_meant() {
        for l in [
            "/etc/passwd",
            "/areas/documents",
            "/areas/home/../../etc/passwd",
            "https://",
            "ftp://x.org",
            "javascript:alert(1)",
            "file:///etc/passwd",
        ] {
            assert!(links(l).is_empty(), "{l}");
        }
    }

    #[test]
    fn the_link_under_a_place_in_the_line() {
        let l = "a https://x.org b";
        assert_eq!(link_at(l, 2).map(|k| k.uri), Some("https://x.org".into()));
        assert_eq!(link_at(l, 14).map(|k| k.uri), Some("https://x.org".into()));
        assert!(link_at(l, 0).is_none());
        assert!(link_at(l, 15).is_none());
    }
}
