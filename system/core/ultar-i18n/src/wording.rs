//! Words the German texts do not use, and what they say instead (docs/ENTWICKLUNG.md, „Regeln für
//! Texte“).
//!
//! * „du“, in small letters, never the formal address. That is told by its capital letter: „Sie“,
//!   „Ihnen“, „Ihr“ and its forms; in small letters the same words are pronouns and stay. At the
//!   start of a sentence the capital says nothing, and „Ihre Dateien“ reads like the reader's own
//!   files: put the sentence another way.
//! * „Verwalter“ for the person who may change everything, never „Administrator“.
//!
//! A message that has to use the word (a quotation, a name, what a program of another system calls
//! it) says why in the comment line directly above it: `# Wortwahl: <reason>`.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::parser::split_entries;

/// Begins the comment line above a message that may use one of these words.
const MARK: &str = "# Wortwahl:";

/// What German texts say instead of `word`; `None` for a word they may use.
fn instead_of(word: &str) -> Option<&'static str> {
    match word {
        "Sie" | "Ihnen" | "Ihr" | "Ihre" | "Ihrem" | "Ihren" | "Ihrer" | "Ihres" => Some("du"),
        "Admin" | "Admins" => Some("Verwalter"),
        // also in one word with another: „Administratorrechte“
        _ if word.to_lowercase().contains("administrator") => Some("Verwalter"),
        _ => None,
    }
}

/// The first word of a German text that the system does not use, and what it says instead.
///
/// ```
/// use ultar_i18n::wording::avoided;
///
/// assert_eq!(avoided("Wählen Sie eine Datei."), Some(("Sie", "du")));
/// assert_eq!(avoided("Wähle eine Datei und öffne sie."), None);
/// ```
pub fn avoided(text: &str) -> Option<(&str, &'static str)> {
    text.split(|c: char| !c.is_alphanumeric())
        .find_map(|word| Some((word, instead_of(word)?)))
}

/// A message that uses such a word without a reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Avoided {
    /// The message key.
    pub key: String,
    /// The word.
    pub word: String,
    /// What the system says instead.
    pub instead: &'static str,
}

/// The first such word of every message of a German catalog. A catalog that does not parse has
/// none: its parse error is a finding of its own.
pub(crate) fn avoided_in(source: &str) -> Vec<Avoided> {
    let lines: Vec<&str> = source.lines().collect();
    split_entries(source)
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| !has_reason(&lines, entry.line))
        .filter_map(|entry| {
            let (word, instead) = avoided(&entry.value)?;
            Some(Avoided {
                word: word.to_string(),
                instead,
                key: entry.key,
            })
        })
        .collect()
}

/// `true` if the line above line `number` (counted from 1) is a mark with a reason.
fn has_reason(lines: &[&str], number: usize) -> bool {
    number
        .checked_sub(2)
        .and_then(|above| lines.get(above))
        .and_then(|line| line.trim().strip_prefix(MARK))
        .is_some_and(|reason| !reason.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(source: &str) -> Vec<String> {
        avoided_in(source).into_iter().map(|m| m.key).collect()
    }

    #[test]
    fn every_form_is_found_wherever_it_stands() {
        for (word, instead) in [
            ("Sie", "du"),
            ("Ihnen", "du"),
            ("Ihr", "du"),
            ("Ihre", "du"),
            ("Ihrem", "du"),
            ("Ihren", "du"),
            ("Ihrer", "du"),
            ("Ihres", "du"),
            ("Admin", "Verwalter"),
            ("Administrator", "Verwalter"),
            ("Administratoren", "Verwalter"),
            ("Administratorrechte", "Verwalter"),
            ("Systemadministrator", "Verwalter"),
        ] {
            for text in [
                format!("{word} am Anfang"),
                format!("Etwas für {word}, dann mehr."),
                format!("Am Ende „{word}“"),
            ] {
                assert_eq!(avoided(&text), Some((word, instead)), "{text}");
            }
        }
    }

    #[test]
    fn pronouns_in_small_letters_and_other_words_may_stay() {
        for text in [
            "Wähle eine Datei und öffne sie",
            "Die App und ihre Dateien, ihr Inhalt, ihnen allen",
            "Siemens, Siebe und Ihrig",
            "Deine Dateien",
            "Ein Verwalter, seine Verwalterrechte und die Verwaltung",
        ] {
            assert_eq!(avoided(text), None, "{text}");
        }
    }

    #[test]
    fn every_line_and_form_of_a_message_is_read() {
        let source = "a = Erste Zeile\n    und Ihre zweite\n\
                      n = {n ->\n    [one] eine Datei\n   *[other] {n} Administratoren\n}\n\
                      ok = Deine Dateien\n";
        let found = |key: &str, word: &str, instead| Avoided {
            key: key.to_string(),
            word: word.to_string(),
            instead,
        };
        assert_eq!(
            avoided_in(source),
            [
                found("a", "Ihre", "du"),
                found("n", "Administratoren", "Verwalter"),
            ]
        );
    }

    #[test]
    fn only_a_reason_directly_above_allows_the_word() {
        let quoted = "a = „Sehr geehrte Frau Haddad, Ihr Angebot …“\n";
        assert!(keys(&format!("# Wortwahl: Anfang eines Briefs\n{quoted}")).is_empty());
        assert_eq!(keys(quoted), ["a"]);
        assert_eq!(keys(&format!("# Wortwahl:\n{quoted}")), ["a"], "no reason");
        assert_eq!(
            keys(&format!("# Wortwahl: Brief\n\n{quoted}")),
            ["a"],
            "a gap"
        );
        let next = format!("# Wortwahl: Brief\n{quoted}b = Ihre Datei\n");
        assert_eq!(keys(&next), ["b"], "the reason holds for one message");
    }

    #[test]
    fn a_broken_catalog_has_no_messages() {
        assert!(keys("Sie\n").is_empty());
    }
}
