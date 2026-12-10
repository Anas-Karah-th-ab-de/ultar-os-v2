//! Searching the output: every place a text occurs, ignoring case, as `(line, byte)` ranges
//! the text view marks. Arabic letters are compared as written.

use ultar_textview::Pos;

/// Most hits counted (a search over 10 000 lines stays quick and the count readable).
pub const MAX_HITS: usize = 5_000;

/// Every place `query` occurs in `lines`, in reading order (case ignored). An empty query
/// finds nothing.
pub fn find_all(lines: &[String], query: &str) -> Vec<(Pos, Pos)> {
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        // byte offset of every character and its lowercase form (one character can lower to
        // more than one: each part keeps the byte offset of its source character)
        let mut chars: Vec<(usize, char)> = Vec::with_capacity(line.len());
        for (b, c) in line.char_indices() {
            for l in c.to_lowercase() {
                chars.push((b, l));
            }
        }
        let mut start = 0;
        while start + needle.len() <= chars.len() {
            let found = chars[start..start + needle.len()]
                .iter()
                .zip(&needle)
                .all(|((_, a), b)| a == b);
            if found {
                let from = chars[start].0;
                let end_idx = start + needle.len();
                let to = chars.get(end_idx).map_or(line.len(), |(b, _)| *b);
                hits.push((Pos::new(i, from), Pos::new(i, to)));
                if hits.len() >= MAX_HITS {
                    return hits;
                }
                start = end_idx;
            } else {
                start += 1;
            }
        }
    }
    hits
}

/// The hit to show after a change of the query: the first one at or after `from` (else the
/// first of all).
pub fn nearest(hits: &[(Pos, Pos)], from: Pos) -> Option<usize> {
    if hits.is_empty() {
        return None;
    }
    Some(hits.iter().position(|(a, _)| *a >= from).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn hits_ignore_case_and_keep_byte_offsets() {
        let l = lines(&["Error: x", "kein Fehler", "ERROR again error"]);
        let h = find_all(&l, "error");
        assert_eq!(
            h,
            vec![
                (Pos::new(0, 0), Pos::new(0, 5)),
                (Pos::new(2, 0), Pos::new(2, 5)),
                (Pos::new(2, 12), Pos::new(2, 17)),
            ]
        );
    }

    #[test]
    fn arabic_text_is_found_with_its_byte_range() {
        let l = lines(&["سطر أول", "خطأ في الملف"]);
        let h = find_all(&l, "الملف");
        assert_eq!(h.len(), 1);
        let (a, b) = h[0];
        assert_eq!(&l[1][a.byte..b.byte], "الملف");
    }

    #[test]
    fn an_empty_query_finds_nothing_and_nearest_wraps() {
        let l = lines(&["a a", "a"]);
        assert!(find_all(&l, "").is_empty());
        let h = find_all(&l, "a");
        assert_eq!(h.len(), 3);
        assert_eq!(nearest(&h, Pos::new(0, 1)), Some(1));
        assert_eq!(nearest(&h, Pos::new(5, 0)), Some(0));
        assert_eq!(nearest(&[], Pos::new(0, 0)), None);
    }
}
