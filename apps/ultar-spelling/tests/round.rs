//! Once round a document: every unknown word once, in reading order from the caret on, also
//! those before it; a suggestion, "Skip" and "Ignore" go on at the right place.
#![allow(clippy::unwrap_used)]

use spellbook::Dictionary;
use std::borrow::Cow;
use ultar_office::spell::Speller;
use ultar_spelling::{Answer, Place, Spelling, Step, Texts};

const AFF: &str = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwzESIANRTOLCDUGMPHBYFVKWZ\n";
const DIC: &str = "5\nhello\nworld\nthe\ncat\nsits\n";

/// Paragraphs; `None` is a picture.
struct Doc(Vec<Option<String>>);

impl Doc {
    fn of(texts: &[&str]) -> Doc {
        let text = |t: &&str| (*t != "<picture>").then(|| (*t).to_owned());
        Doc(texts.iter().map(text).collect())
    }

    /// Puts `new` in for the word asked about, as an app does.
    fn put(&mut self, check: &Spelling, new: &str) {
        let asked = check.asked().unwrap().clone();
        let text = self.0[asked.start.text].as_mut().unwrap();
        text.replace_range(asked.start.at..asked.end().at, new);
    }
}

impl Texts for Doc {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn text(&self, i: usize) -> Option<Cow<'_, str>> {
        self.0[i].as_deref().map(Cow::Borrowed)
    }
}

fn check() -> Spelling {
    let mut check = Spelling::default();
    let english = Dictionary::new(AFF, DIC).unwrap();
    check.set_speller(Speller::with(None, vec![english]));
    check
}

fn word(step: &Step) -> Option<(&str, usize, usize)> {
    match step {
        Step::Ask(w) => Some((&w.word, w.start.text, w.start.at)),
        _ => None,
    }
}

/// Skips to the end; the words that were asked about.
fn all(check: &mut Spelling, doc: &Doc, from: Place) -> Vec<String> {
    let mut out = Vec::new();
    let mut step = check.start(doc, from);
    while let Step::Ask(asked) = step {
        out.push(asked.word);
        assert!(out.len() < 20, "it goes round and round: {out:?}");
        step = check.answered(doc, &Answer::Skip);
    }
    assert_eq!(step, Step::Done);
    out
}

#[test]
fn it_goes_once_round_from_the_caret_and_leaves_nothing_out() {
    let doc = Doc::of(&[
        "xone hello xtwo",
        "<picture>",
        "the xthree cat",
        "",
        "xfour",
    ]);
    let at = |text, at| Place { text, at };
    let mut check = check();
    let read = ["xone", "xtwo", "xthree", "xfour"];
    assert_eq!(all(&mut check, &doc, at(0, 0)), read);
    let turned = ["xthree", "xfour", "xone", "xtwo"];
    assert_eq!(all(&mut check, &doc, at(1, 0)), turned, "from the picture");
    assert_eq!(all(&mut check, &doc, at(2, 6)), turned, "within the word");
    let last = ["xfour", "xone", "xtwo", "xthree"];
    assert_eq!(all(&mut check, &doc, at(2, 10)), last, "behind the word");
    assert_eq!(all(&mut check, &doc, at(4, 5)), read, "at the very end");
    assert_eq!(all(&mut check, &Doc::of(&["the cat"]), at(0, 0)), [""; 0]);
    assert_eq!(all(&mut check, &Doc(Vec::new()), at(0, 0)), [""; 0]);
}

#[test]
fn a_suggestion_moves_what_comes_after_it() {
    let mut doc = Doc::of(&["wrold hello wrold sits"]);
    let mut check = check();
    // begun in the middle: the first word of the text comes last
    let step = check.start(&doc, Place { text: 0, at: 8 });
    assert_eq!(word(&step), Some(("wrold", 0, 12)));
    assert_eq!(check.asked().unwrap().around, "wrold hello wrold sits");
    let longer = "world world world";
    doc.put(&check, longer);
    let step = check.answered(&doc, &Answer::Take(longer.into()));
    assert_eq!(word(&step), Some(("wrold", 0, 0)), "round the end");
    doc.put(&check, longer);
    let step = check.answered(&doc, &Answer::Take(longer.into()));
    assert_eq!(step, Step::Done, "the rest was asked about already");
    let read = "world world world hello world world world sits";
    assert_eq!(doc.0[0].as_deref(), Some(read));
}

#[test]
fn a_shorter_word_before_the_start_does_not_end_the_check_too_early() {
    let mut doc = Doc::of(&["thexxxxxxxxxx xa the xb sits"]);
    let mut check = check();
    let step = check.start(&doc, Place { text: 0, at: 21 });
    assert_eq!(word(&step), Some(("xb", 0, 21)));
    let step = check.answered(&doc, &Answer::Skip);
    assert_eq!(word(&step), Some(("thexxxxxxxxxx", 0, 0)));
    doc.put(&check, "the");
    let step = check.answered(&doc, &Answer::Take("the".into()));
    assert_eq!(word(&step), Some(("xa", 0, 4)));
    let step = check.answered(&doc, &Answer::Skip);
    assert_eq!(step, Step::Done, "xb was asked about at the start");
}

#[test]
fn ignore_lets_the_word_stand_everywhere_in_this_document() {
    let doc = Doc::of(&["ultar the ultar", "cat ultar xq"]);
    let mut check = check();
    let step = check.start(&doc, Place::default());
    assert_eq!(word(&step), Some(("ultar", 0, 0)));
    let step = check.answered(&doc, &Answer::Ignore);
    assert_eq!(word(&step), Some(("xq", 1, 10)));
    assert_eq!(check.answered(&doc, &Answer::Close), Step::Done);
    assert!(check.asked().is_none());
    // the next check keeps it, another document does not
    assert_eq!(all(&mut check, &doc, Place::default()), ["xq"]);
    let kept = check.take_skipped();
    assert_eq!(kept, ["ultar"]);
    assert_eq!(all(&mut check, &doc, Place::default()).len(), 4);
    check.set_skipped(kept);
    assert_eq!(all(&mut check, &doc, Place::default()), ["xq"]);
}

#[test]
fn the_text_around_a_word_is_its_line_shortened_on_both_sides() {
    let long = "hello ".repeat(20);
    let doc = Doc::of(&[&format!("the cat\n{long}wrold {long}\nsits")]);
    let mut check = check();
    let Step::Ask(asked) = check.start(&doc, Place::default()) else {
        panic!("nothing asked");
    };
    let hello = "hello hello hello hello hello";
    assert_eq!(asked.around, format!("…o {hello} wrold {hello} h…"));
    let doc = "wrold";
    assert!(matches!(check.start(doc, Place::default()), Step::Ask(a) if a.around == "wrold"));
}

/// The word is where it is said to be in the text around it – also behind a cut or an indent, and
/// when the same word stands there twice.
#[test]
fn the_word_is_found_in_the_text_around_it() {
    let long = "hello ".repeat(20);
    let texts = [
        "wrold".to_owned(),
        "   wrold hello".to_owned(),
        "hello the wrold ".to_owned(),
        format!("the cat\n{long}wrold {long}"),
        "wrold hello wrold sits".to_owned(),
    ];
    for text in &texts {
        let mut check = check();
        let at = text.rfind("wrold").unwrap();
        let step = check.start(text.as_str(), Place { text: 0, at });
        let Step::Ask(asked) = step else {
            panic!("nothing asked: {text}");
        };
        let shown = &asked.around[asked.within..];
        assert!(shown.starts_with("wrold"), "{text}: {asked:?}");
        let rest = text[at + 5..].split('\n').next().unwrap().trim_end();
        let rest: String = rest.chars().take(20).collect();
        assert!(shown[5..].starts_with(&rest), "{text}: {asked:?}");
    }
}
