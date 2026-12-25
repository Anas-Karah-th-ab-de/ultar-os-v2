//! What is said when the text of the focused field changes or its caret moves: the letter
//! typed, a finished word, what was deleted, the letter or the line the caret came to, what is
//! selected.

/// A change of a text field, in words of the reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Echo {
    /// Nothing worth saying.
    Nothing,
    /// This character (typed, or the caret came before it); `None`: the end of the text.
    Char(Option<char>),
    /// These words (a finished word, pasted text, the line the caret came to).
    Words(String),
    /// This text was deleted.
    Deleted(String),
    /// This text is selected now.
    Selected(String),
}

type Caret = Option<(u32, u32)>;

fn end(caret: Caret) -> usize {
    caret.map_or(0, |(_, b)| b as usize)
}

/// The word that ends before `at`.
fn word_before(text: &[char], at: usize) -> String {
    let upto = text.get(..at).unwrap_or(text);
    let start = upto.iter().rposition(|c| !c.is_alphanumeric());
    upto[start.map_or(0, |i| i + 1)..].iter().collect()
}

/// The line `at` stands in, and its number.
fn line_at(text: &[char], at: usize) -> (usize, String) {
    let at = at.min(text.len());
    let start = text[..at]
        .iter()
        .rposition(|c| *c == '\n')
        .map_or(0, |i| i + 1);
    let len = text[start..].iter().position(|c| *c == '\n');
    let end = len.map_or(text.len(), |l| start + l);
    let number = text[..at].iter().filter(|c| **c == '\n').count();
    (number, text[start..end].iter().collect())
}

/// What the change from (`old`, `was`) to (`new`, `now`) says.
pub fn echo(old: &str, was: Caret, new: &str, now: Caret) -> Echo {
    let a: Vec<char> = old.chars().collect();
    let b: Vec<char> = new.chars().collect();
    if a != b {
        return changed(&a, &b);
    }
    let (from, to) = (end(was), end(now));
    if let Some((s, e)) = now.filter(|(s, e)| s != e) {
        if now == was {
            return Echo::Nothing;
        }
        let (s, e) = (s.min(e) as usize, s.max(e) as usize);
        let picked: String = b.iter().skip(s).take(e - s).collect();
        return Echo::Selected(picked);
    }
    if from == to {
        return Echo::Nothing;
    }
    let ((before, _), (after, line)) = (line_at(&b, from), line_at(&b, to));
    if before != after {
        return Echo::Words(line);
    }
    Echo::Char(b.get(to).copied())
}

fn changed(a: &[char], b: &[char]) -> Echo {
    let same = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let rest = |x: &[char]| x.len() - same;
    let tail = a.iter().rev().zip(b.iter().rev());
    let tail = tail.take_while(|(x, y)| x == y).count();
    let tail = tail.min(rest(a)).min(rest(b));
    let gone: String = a[same..a.len() - tail].iter().collect();
    let come: Vec<char> = b[same..b.len() - tail].to_vec();
    match (gone.is_empty(), come.as_slice()) {
        (_, []) => Echo::Deleted(gone),
        // a space or a sign ends a word: the word is said whole
        (_, [c]) if !c.is_alphanumeric() => match word_before(b, same) {
            word if word.is_empty() => Echo::Char(Some(*c)),
            word => Echo::Words(word),
        },
        (_, [c]) => Echo::Char(Some(*c)),
        (_, text) => Echo::Words(text.iter().collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(n: u32) -> Caret {
        Some((n, n))
    }

    #[test]
    fn typing_says_letters_and_finished_words() {
        assert_eq!(echo("", at(0), "H", at(1)), Echo::Char(Some('H')));
        assert_eq!(echo("Hall", at(4), "Hallo", at(5)), Echo::Char(Some('o')));
        assert_eq!(
            echo("Hallo", at(5), "Hallo ", at(6)),
            Echo::Words("Hallo".into())
        );
        assert_eq!(echo("a ", at(2), "a  ", at(3)), Echo::Char(Some(' ')));
        assert_eq!(
            echo("a", at(1), "a pasted text", at(13)),
            Echo::Words(" pasted text".into())
        );
        assert_eq!(echo("مرحب", at(4), "مرحبا", at(5)), Echo::Char(Some('ا')));
    }

    #[test]
    fn deleting_says_what_went() {
        assert_eq!(
            echo("Hallo", at(5), "Hall", at(4)),
            Echo::Deleted("o".into())
        );
        assert_eq!(
            echo("Hallo", at(5), "", at(0)),
            Echo::Deleted("Hallo".into())
        );
        // one of several equal letters
        assert_eq!(echo("aaa", at(3), "aa", at(2)), Echo::Deleted("a".into()));
    }

    #[test]
    fn the_caret_says_the_letter_or_the_line_it_came_to() {
        assert_eq!(echo("abc", at(0), "abc", at(1)), Echo::Char(Some('b')));
        assert_eq!(echo("abc", at(2), "abc", at(3)), Echo::Char(None));
        let two = "first\nsecond";
        assert_eq!(echo(two, at(2), two, at(8)), Echo::Words("second".into()));
        assert_eq!(echo(two, at(8), two, at(8)), Echo::Nothing);
        assert_eq!(
            echo("abc def", at(4), "abc def", Some((4, 7))),
            Echo::Selected("def".into())
        );
        // selected backwards
        assert_eq!(
            echo("abc", at(3), "abc", Some((3, 1))),
            Echo::Selected("bc".into())
        );
    }
}
