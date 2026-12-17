//! Search in the current folder by name and by content at once (CLICKS `files.search`):
//! Arabic without regard to vowel marks and letter variants (`arabic::search_matches`); the
//! content through ripgrep's line searcher ([`contains`]).

use super::{Entry, Fs, Kind, Loc};
use grep_matcher::{LineTerminator, Match, Matcher, NoCaptures, NoError};
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder, Sink, SinkMatch};
use std::io::Read;
use ultar_i18n::arabic;

/// Largest file whose content is searched.
pub const MAX_CONTENT: u64 = 16 * 1024 * 1024;
/// Longest query that is used.
pub const MAX_QUERY: usize = 256;
/// Most memory the line searcher may take for one line (a longer line is not searched).
const MAX_LINE_BUFFER: usize = 4 * 1024 * 1024;

/// `true` when `entry` matches `query` by name, or (files up to [`MAX_CONTENT`] that are
/// text, UTF-8 or UTF-16 with its byte-order mark) by content. An empty query matches
/// everything.
pub fn matches(fs: &Fs, folder: &Loc, entry: &Entry, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    let query: String = query.chars().take(MAX_QUERY).collect();
    if arabic::search_matches(&entry.name, &query) {
        return true;
    }
    if entry.kind != Kind::File || entry.size > MAX_CONTENT {
        return false;
    }
    let Ok(loc) = folder.child(&entry.name) else {
        return false;
    };
    let Ok(file) = fs.open_read(&loc) else {
        return false;
    };
    contains(file.take(MAX_CONTENT), &query)
}

/// `true` when the text `reader` gives contains `query` on one line – Arabic without regard
/// to vowel marks and letter variants, Latin without regard to case
/// ([`arabic::normalize_for_search`]). The reading is ripgrep's line searcher (grep-searcher):
/// in pieces, ending at the first hit, at the first NUL byte (binary data) and at a line
/// longer than [`MAX_LINE_BUFFER`].
pub fn contains(reader: impl Read, query: &str) -> bool {
    let wanted = arabic::normalize_for_search(query);
    if wanted.is_empty() {
        return true;
    }
    let matcher = Normalized { wanted };
    let mut searcher = SearcherBuilder::new()
        .line_number(false)
        .binary_detection(BinaryDetection::quit(0))
        .bom_sniffing(true)
        .heap_limit(Some(MAX_LINE_BUFFER))
        .build();
    let mut hit = Hit(false);
    let _ = searcher.search_reader(&matcher, reader, &mut hit);
    hit.0
}

/// Ends the search at the first matching line.
struct Hit(bool);

impl Sink for Hit {
    type Error = std::io::Error;

    fn matched(&mut self, _: &Searcher, _: &SinkMatch<'_>) -> Result<bool, std::io::Error> {
        self.0 = true;
        Ok(false)
    }
}

/// A line matches when its normalised text contains the normalised query.
struct Normalized {
    wanted: String,
}

impl Matcher for Normalized {
    type Captures = NoCaptures;
    type Error = NoError;

    fn find_at(&self, haystack: &[u8], at: usize) -> Result<Option<Match>, NoError> {
        let mut start = at;
        for line in haystack[at..].split_inclusive(|b| *b == b'\n') {
            let end = start + line.len();
            let text = String::from_utf8_lossy(line);
            if arabic::normalize_for_search(&text).contains(&self.wanted) {
                // the match is the line without its end, as a regular expression's would be
                let text_end = end - usize::from(line.ends_with(b"\n"));
                return Ok(Some(Match::new(start, text_end)));
            }
            start = end;
        }
        Ok(None)
    }

    fn new_captures(&self) -> Result<NoCaptures, NoError> {
        Ok(NoCaptures::new())
    }

    fn line_terminator(&self) -> Option<LineTerminator> {
        Some(LineTerminator::byte(b'\n'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_is_found_as_people_type_it() {
        let text = "Rechnung 2026\nمُحَمَّدٌ رَسُولُ\nENDE\n";
        assert!(contains(text.as_bytes(), "محمد"));
        assert!(contains(text.as_bytes(), "ende"));
        assert!(!contains(text.as_bytes(), "Mahnung"));
        // the query does not reach over a line end
        assert!(!contains(text.as_bytes(), "2026 محمد"));
    }

    #[test]
    fn utf16_with_its_mark_is_read_and_binary_data_is_not() {
        let mut utf16 = vec![0xff, 0xfe];
        for unit in "Ultar Drucker\r\n".encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        assert!(contains(&utf16[..], "drucker"));
        let mut binary = b"\x7fELF\0\0\0".to_vec();
        binary.extend_from_slice(b"secret text");
        assert!(!contains(&binary[..], "secret"));
    }

    #[test]
    fn a_hit_far_into_a_large_file_is_found() {
        let mut big = "Zeile ohne Treffer\n".repeat(200_000).into_bytes();
        big.extend_from_slice("السطر الأخير\n".as_bytes());
        assert!(big.len() > 2 * 1024 * 1024);
        assert!(contains(&big[..], "الاخير"));
    }
}
