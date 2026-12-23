//! Find and replace in the text. The search is forgiving for Arabic, as in the word processor
//! and the rest of Ultar: vowel marks, tatweel and invisible marks are skipped, the alef, yeh
//! and teh-marbuta forms count as one letter; upper and lower case are the same unless the
//! person asks otherwise. Hits are byte ranges of the real text, so selecting and replacing
//! work on it unchanged.
//!
//! As a regular expression the text is searched exactly as it stands (no letter forms, so that
//! an expression means what it says); `$1` in the replacement is the first group.

use crate::doc::Doc;
use ultar_office::code::{self, FindOpt};
use ultar_i18n::arabic::{fold_letter, is_ignorable, is_tashkeel};

/// The state of the find question: what is searched, what replaces it, the hits.
#[derive(Debug, Clone, Default)]
pub struct Find {
    /// The text searched for.
    pub needle: String,
    /// The text a hit is replaced by.
    pub repl: String,
    /// Upper and lower case differ.
    pub match_case: bool,
    /// The needle is a regular expression.
    pub regex: bool,
    /// The needle is meant as a regular expression and is none (nothing is found).
    pub invalid: bool,
    /// The hits in the text (byte ranges, in order).
    pub hits: Vec<(usize, usize)>,
}

/// The search form of `c` (`None`: not part of a search).
fn fold(c: char, match_case: bool) -> Option<char> {
    if is_ignorable(c) {
        return None;
    }
    let c = fold_letter(c);
    Some(if match_case {
        c
    } else {
        c.to_lowercase().next().unwrap_or(c)
    })
}

/// Every place `needle` occurs in `text`, not overlapping, as byte ranges. A hit takes the
/// vowel marks of its last letter with it (they belong to the letter).
pub fn hits(text: &str, needle: &str, match_case: bool) -> Vec<(usize, usize)> {
    let needle: Vec<char> = needle.chars().filter_map(|c| fold(c, match_case)).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    // the folded letters with the byte range of each in the text
    let hay: Vec<(char, usize, usize)> = text
        .char_indices()
        .filter_map(|(at, c)| fold(c, match_case).map(|f| (f, at, at + c.len_utf8())))
        .collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        let here = &hay[i..i + needle.len()];
        if here.iter().map(|h| h.0).eq(needle.iter().copied()) {
            let start = here[0].1;
            let mut end = here[needle.len() - 1].2;
            let marks = text.get(end..).unwrap_or("").chars();
            end += marks
                .take_while(|c| is_tashkeel(*c))
                .map(char::len_utf8)
                .sum::<usize>();
            out.push((start, end));
            i += needle.len();
        } else {
            i += 1;
        }
    }
    out
}

impl Find {
    /// Searches the text of `doc` again (after a change of the text, the needle or the case).
    pub fn run(&mut self, doc: &Doc) {
        let text = &doc.buffer.text;
        self.invalid = false;
        self.hits = if self.regex {
            self.invalid = !self.needle.is_empty() && !code::valid(&self.needle, &self.opt());
            code::find_all(text, &self.needle, &self.opt())
        } else {
            hits(text, &self.needle, self.match_case)
        };
    }

    fn opt(&self) -> FindOpt {
        FindOpt {
            case: self.match_case,
            word: false,
            regex: self.regex,
        }
    }

    /// The hits in `text` with what replaces each (after [`Find::run`]).
    fn replacements(&self, text: &str) -> Vec<(usize, usize, String)> {
        if self.regex {
            let found = code::find_and_expand(text, &self.needle, &self.repl, &self.opt());
            return found.unwrap_or_default();
        }
        let plain = self.hits.iter();
        plain.map(|h| (h.0, h.1, self.repl.clone())).collect()
    }

    /// The hit that is selected right now, if any.
    fn selected(&self, doc: &Doc) -> Option<usize> {
        let sel = doc.buffer.selection()?;
        self.hits.iter().position(|h| *h == sel)
    }

    /// Selects the next hit after the caret (`forward`) or the one before the selection,
    /// wrapping round at the end. `false` when there is none.
    pub fn step(&mut self, doc: &mut Doc, forward: bool) -> bool {
        self.run(doc);
        let b = &doc.buffer;
        let (from, to) = b.selection().unwrap_or((b.cur, b.cur));
        let hit = if forward {
            let next = self.hits.iter().find(|h| h.0 >= to && *h != &(from, to));
            next.or(self.hits.first())
        } else {
            let before = self.hits.iter().rev().find(|h| h.1 <= from);
            before.or(self.hits.last())
        };
        let Some(&(start, end)) = hit else {
            return false;
        };
        doc.buffer.anchor = Some(start);
        doc.buffer.cur = end;
        true
    }

    /// Replaces the selected hit and selects the next one; when no hit is selected, the next
    /// one is only selected (the person sees what would be replaced). `true` when one was
    /// replaced. One replacement is one undo step.
    pub fn replace_current(&mut self, doc: &mut Doc) -> bool {
        self.run(doc);
        let Some((start, end)) = self.selected(doc).and_then(|i| self.hits.get(i).copied()) else {
            self.step(doc, true);
            return false;
        };
        let text = &doc.buffer.text;
        let all = self.replacements(text);
        let Some((_, _, repl)) = all.into_iter().find(|r| (r.0, r.1) == (start, end)) else {
            return false;
        };
        let new = format!("{}{}{}", &text[..start], repl, &text[end..]);
        doc.buffer.set_text(&new);
        doc.buffer.cur = start + repl.len();
        doc.reindex();
        self.step(doc, true);
        true
    }

    /// Replaces every hit, as one undo step; returns how many.
    pub fn replace_all(&mut self, doc: &mut Doc) -> usize {
        self.run(doc);
        if self.hits.is_empty() {
            return 0;
        }
        let text = &doc.buffer.text;
        let mut new = String::with_capacity(text.len());
        let mut last = 0;
        let all = self.replacements(text);
        for (start, end, repl) in &all {
            new.push_str(&text[last..*start]);
            new.push_str(repl);
            last = *end;
        }
        new.push_str(&text[last..]);
        let n = all.len();
        doc.buffer.set_text(&new);
        doc.reindex();
        self.run(doc);
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_office::code::Buffer;

    fn doc(text: &str) -> Doc {
        let mut d = Doc::new();
        d.buffer = Buffer::new(text);
        d.reindex();
        d
    }

    fn find(needle: &str, repl: &str, match_case: bool) -> Find {
        Find {
            needle: needle.into(),
            repl: repl.into(),
            match_case,
            ..Find::default()
        }
    }

    #[test]
    fn arabic_is_found_without_marks_and_letter_forms() {
        let text = "قال أحمد: مُحَمَّدٌ في المدرسة، ومحمد في المدرسه.";
        let all = hits(text, "محمد", false);
        assert_eq!(all.len(), 2);
        // the vowel marks of the last letter belong to the hit
        assert_eq!(&text[all[0].0..all[0].1], "مُحَمَّدٌ");
        assert_eq!(&text[all[1].0..all[1].1], "محمد");
        assert_eq!(hits(text, "احمد", false).len(), 1, "alef with hamza");
        assert_eq!(hits(text, "مدرسة", false).len(), 2, "teh marbuta and heh");
        assert!(hits(text, "", false).is_empty());
    }

    #[test]
    fn case_counts_only_when_asked() {
        let text = "Apfel apfel APFEL";
        assert_eq!(hits(text, "apfel", false).len(), 3);
        assert_eq!(hits(text, "apfel", true), vec![(6, 11)]);
    }

    #[test]
    fn next_and_previous_wrap_round() {
        let mut d = doc("ab ab ab");
        let mut f = find("ab", "", false);
        assert!(f.step(&mut d, true));
        assert_eq!(d.buffer.selection(), Some((0, 2)));
        assert!(f.step(&mut d, true));
        assert_eq!(d.buffer.selection(), Some((3, 5)));
        assert!(f.step(&mut d, true));
        assert!(f.step(&mut d, true));
        assert_eq!(
            d.buffer.selection(),
            Some((0, 2)),
            "after the last the first"
        );
        assert!(f.step(&mut d, false));
        assert_eq!(
            d.buffer.selection(),
            Some((6, 8)),
            "before the first the last"
        );
        assert!(f.step(&mut d, false));
        assert_eq!(d.buffer.selection(), Some((3, 5)));
        let mut none = find("xy", "", false);
        assert!(!none.step(&mut d, true));
    }

    #[test]
    fn replacing_one_and_all_is_one_undo_step_each() {
        let mut d = doc("قطة وقطه وقِطّة");
        let mut f = find("قطة", "هرة", false);
        // nothing selected: the first hit is shown, not replaced
        assert!(!f.replace_current(&mut d));
        assert_eq!(d.buffer.selected_text(), "قطة");
        assert!(f.replace_current(&mut d));
        assert_eq!(d.buffer.text, "هرة وقطه وقِطّة");
        assert_eq!(d.buffer.selected_text(), "قطه", "the next hit is selected");
        assert!(d.dirty());
        assert_eq!(f.replace_all(&mut d), 2);
        assert_eq!(d.buffer.text, "هرة وهرة وهرة");
        assert!(f.hits.is_empty());
        assert!(d.buffer.undo());
        assert_eq!(d.buffer.text, "هرة وقطه وقِطّة");
        assert!(d.buffer.undo());
        assert_eq!(d.buffer.text, "قطة وقطه وقِطّة");
    }

    #[test]
    fn a_regular_expression_finds_and_replaces_with_its_groups() {
        let mut d = doc("a=1\nbb=22\nقيمة=3");
        let mut f = find(r"^(\w+)=(\d+)$", "$2:$1", false);
        f.run(&d);
        assert!(f.hits.is_empty(), "not asked as an expression: taken literally");
        f.regex = true;
        f.run(&d);
        assert_eq!(f.hits.len(), 3);
        assert!(!f.invalid);
        // one: selected first, then replaced – the line anchors hold at its place
        assert!(!f.replace_current(&mut d));
        assert!(f.replace_current(&mut d));
        assert_eq!(d.buffer.text, "1:a\nbb=22\nقيمة=3");
        assert_eq!(f.replace_all(&mut d), 2);
        assert_eq!(d.buffer.text, "1:a\n22:bb\n3:قيمة");
        // a needle that is no expression finds nothing and says so
        f.needle = "(".into();
        f.run(&d);
        assert!(f.invalid && f.hits.is_empty());
        assert_eq!(f.replace_all(&mut d), 0);
        // an expression that fits the empty text replaces nothing
        f.needle = "x*".into();
        assert_eq!(f.replace_all(&mut d), 0);
    }
}
