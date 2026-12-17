//! Spelling with Hunspell dictionaries, read by spellbook (MPL-2.0, github.com/helix-editor/
//! spellbook). The dictionaries lie in [`DIR`] as `<name>.aff` and `<name>.dic` (UTF-8; fetched
//! and pinned by `tools/rechtschreibung/hole-woerterbuecher.sh`): `ar` (Ayaspell), `de_DE`
//! (igerman98/frami) and `en_US` (SCOWL).
//!
//! Which dictionary judges a word goes by its script: a word in Arabic letters by the Arabic one,
//! a word in Latin letters by German and English together (it counts as right when one of them
//! knows it – a document may mix both). Words with digits, single letters, words in capitals
//! only and words of other scripts are not judged.

use std::path::Path;

/// Where the system keeps the dictionaries.
pub const DIR: &str = "/usr/share/ultar/rechtschreibung";
/// Largest `.aff` file read.
const MAX_AFF: u64 = 1024 * 1024;
/// Largest `.dic` file read.
const MAX_DIC: u64 = 16 * 1024 * 1024;
/// Longest word judged (longer: not judged).
const MAX_WORD: usize = 64;

/// The dictionaries that could be read.
#[derive(Default)]
pub struct Speller {
    arabic: Option<spellbook::Dictionary>,
    latin: Vec<spellbook::Dictionary>,
}

/// Reads one dictionary from `aff` and `dic` text.
pub fn dictionary(aff: &str, dic: &str) -> Option<spellbook::Dictionary> {
    spellbook::Dictionary::new(aff, dic).ok()
}

fn read_limited(path: &Path, most: u64) -> Option<String> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > most {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn from_dir(dir: &Path, name: &str) -> Option<spellbook::Dictionary> {
    let aff = read_limited(&dir.join(format!("{name}.aff")), MAX_AFF)?;
    let dic = read_limited(&dir.join(format!("{name}.dic")), MAX_DIC)?;
    dictionary(&aff, &dic)
}

/// The script a word is judged in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Script {
    Arabic,
    Latin,
    Other,
}

fn script(c: char) -> Script {
    match c {
        '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{08A0}'..='\u{08FF}' => {
            Script::Arabic
        }
        'a'..='z' | 'A'..='Z' | '\u{00C0}'..='\u{024F}' => Script::Latin,
        _ => Script::Other,
    }
}

/// A letter of a word: letters and the marks on them (Arabic vowel marks), and an apostrophe
/// between letters (`don't`).
fn in_word(c: char) -> bool {
    c.is_alphabetic() || matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}')
}

/// The words of `text` from byte `from` on, as byte ranges.
pub fn words(text: &str, from: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
    let from = (0..=from.min(text.len()))
        .rev()
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(0);
    let mut chars = text[from..]
        .char_indices()
        .map(move |(i, c)| (i + from, c))
        .peekable();
    std::iter::from_fn(move || {
        let start = loop {
            let (i, c) = chars.next()?;
            if in_word(c) {
                break i;
            }
        };
        let mut end = start + text[start..].chars().next().map_or(0, char::len_utf8);
        while let Some(&(i, c)) = chars.peek() {
            let joins = c == '\'' || c == '’';
            let next_is_letter =
                joins && text[i + c.len_utf8()..].chars().next().is_some_and(in_word);
            if !(in_word(c) || next_is_letter) {
                break;
            }
            end = i + c.len_utf8();
            chars.next();
        }
        Some((start, end))
    })
}

impl Speller {
    /// The dictionaries of the system ([`DIR`]); `None` when none could be read.
    pub fn system() -> Option<Speller> {
        Speller::open(Path::new(DIR))
    }

    /// The dictionaries in `dir`; `None` when none could be read.
    pub fn open(dir: &Path) -> Option<Speller> {
        let speller = Speller {
            arabic: from_dir(dir, "ar"),
            latin: ["de_DE", "en_US"]
                .iter()
                .filter_map(|n| from_dir(dir, n))
                .collect(),
        };
        (speller.arabic.is_some() || !speller.latin.is_empty()).then_some(speller)
    }

    /// A speller from dictionaries already read (tests, other places).
    pub fn with(
        arabic: Option<spellbook::Dictionary>,
        latin: Vec<spellbook::Dictionary>,
    ) -> Speller {
        Speller { arabic, latin }
    }

    /// Whether `word` is judged at all, and by which dictionaries.
    fn judges(&self, word: &str) -> Option<Script> {
        let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        if letters.len() < 2 || word.len() > MAX_WORD || word.chars().any(|c| c.is_numeric()) {
            return None;
        }
        let kind = script(letters[0]);
        if kind == Script::Other || letters.iter().any(|c| script(*c) != kind) {
            return None;
        }
        if kind == Script::Latin && letters.iter().all(|c| c.is_uppercase()) {
            return None; // abbreviations
        }
        match kind {
            Script::Arabic if self.arabic.is_some() => Some(kind),
            Script::Latin if !self.latin.is_empty() => Some(kind),
            _ => None,
        }
    }

    /// `true` unless the dictionaries of its script do not know `word`.
    pub fn check(&self, word: &str) -> bool {
        match self.judges(word) {
            Some(Script::Arabic) => self.arabic.as_ref().is_none_or(|d| d.check(word)),
            Some(Script::Latin) => self.latin.iter().any(|d| d.check(word)),
            _ => true,
        }
    }

    /// The first word from byte `from` on that the dictionaries do not know, as a byte range;
    /// `skip` are words the person let stand.
    pub fn next_unknown(&self, text: &str, from: usize, skip: &[String]) -> Option<(usize, usize)> {
        words(text, from).find(|&(s, e)| {
            let word = &text[s..e];
            !skip.iter().any(|w| w == word) && !self.check(word)
        })
    }

    /// At most `most` words the dictionaries suggest for `word`.
    pub fn suggest(&self, word: &str, most: usize) -> Vec<String> {
        let mut out = Vec::new();
        match self.judges(word) {
            Some(Script::Arabic) => {
                if let Some(d) = &self.arabic {
                    d.suggest(word, &mut out);
                }
            }
            Some(Script::Latin) => {
                for d in &self.latin {
                    let mut more = Vec::new();
                    d.suggest(word, &mut more);
                    out.extend(
                        more.into_iter()
                            .filter(|w| !out.contains(w))
                            .collect::<Vec<_>>(),
                    );
                }
            }
            _ => {}
        }
        out.truncate(most);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN_AFF: &str =
        "SET UTF-8\nTRY esianrtolcdugmphbyfvkwzESIANRTOLCDUGMPHBYFVKWZ'\nSFX S Y 1\nSFX S 0 s .\n";
    const EN_DIC: &str = "4\nword/S\nworld\nhello\ndon't\n";
    const DE_AFF: &str = "SET UTF-8\nTRY enristadhulgcmobwfkzpväüößjyqxEN\n";
    const DE_DIC: &str = "3\nWelt\nHallo\nGrüße\n";
    const AR_AFF: &str = "SET UTF-8\nTRY اليمونتهرعبدسفكقحجشصطزخضثذظغءآأإؤئةى\n";
    const AR_DIC: &str = "3\nمرحبا\nعالم\nكتاب\n";

    fn speller() -> Speller {
        let latin = vec![
            dictionary(DE_AFF, DE_DIC).unwrap(),
            dictionary(EN_AFF, EN_DIC).unwrap(),
        ];
        Speller::with(dictionary(AR_AFF, AR_DIC), latin)
    }

    #[test]
    fn words_are_found_with_their_marks_and_apostrophes() {
        let text = "Hello, don't — مُرحَبا 2026 x-ray";
        let found: Vec<&str> = words(text, 0).map(|(s, e)| &text[s..e]).collect();
        assert_eq!(found, ["Hello", "don't", "مُرحَبا", "x", "ray"]);
        // from the middle of a letter: from the start of that letter
        assert_eq!(words("äb", 1).next(), Some((0, 3)));
    }

    #[test]
    fn each_script_is_judged_by_its_dictionaries() {
        let s = speller();
        for right in ["Hello", "words", "Welt", "Grüße", "don't", "مرحبا", "كتاب"] {
            assert!(s.check(right), "{right}");
        }
        for wrong in ["Helo", "Wlet", "كتاا"] {
            assert!(!s.check(wrong), "{wrong}");
        }
        // not judged: digits, capitals only, single letters, other scripts, mixed scripts
        for skipped in ["B2B", "NASA", "x", "Привет", "abcكتب"] {
            assert!(s.check(skipped), "{skipped}");
        }
    }

    #[test]
    fn the_next_unknown_word_and_suggestions() {
        let s = speller();
        let text = "Hello wrold, كتاا und Welt";
        let (a, b) = s.next_unknown(text, 0, &[]).unwrap();
        assert_eq!(&text[a..b], "wrold");
        assert!(s.suggest("wrold", 5).contains(&"world".to_owned()));
        let skip = vec!["wrold".to_owned()];
        let (c, d) = s.next_unknown(text, 0, &skip).unwrap();
        assert_eq!(&text[c..d], "كتاا");
        assert!(s.suggest("كتاا", 5).contains(&"كتاب".to_owned()));
        assert_eq!(
            s.next_unknown(text, d, &skip),
            Some((text.find("und").unwrap(), text.find("und").unwrap() + 3))
        );
    }

    #[test]
    fn without_dictionaries_nothing_is_judged() {
        assert!(Speller::open(Path::new("/nonexistent")).is_none());
        let s = Speller::default();
        assert!(s.check("Wlet") && s.suggest("Wlet", 3).is_empty());
    }

    /// With the real dictionaries (`ULTAR_DICT_DIR`, from `tools/rechtschreibung/hole-woerterbuecher.sh`).
    #[test]
    fn the_shipped_dictionaries_when_present() {
        let Some(dir) = std::env::var_os("ULTAR_DICT_DIR") else {
            return;
        };
        let started = std::time::Instant::now();
        let s = Speller::open(Path::new(&dir)).expect("dictionaries");
        eprintln!("loaded in {:?}", started.elapsed());
        for right in [
            "Rechtschreibung",
            "Wörterbuch",
            "spelling",
            "dictionary",
            "الكتاب",
            "مدرسة",
        ] {
            assert!(s.check(right), "{right}");
        }
        for wrong in ["Rechtschreibunng", "dictionnary", "المدرسةة"] {
            assert!(!s.check(wrong), "{wrong}");
        }
        assert!(s
            .suggest("dictionnary", 5)
            .contains(&"dictionary".to_owned()));
        eprintln!("checked in {:?}", started.elapsed());
    }
}
