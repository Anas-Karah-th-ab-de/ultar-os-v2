//! The form of address in German texts: Ultar OS says „du“, in small letters (docs/ENTWICKLUNG.md,
//! „Regeln für Code“).
//!
//! The formal address is told by its capital letter: „Sie“, „Ihnen“, „Ihr“ and its forms. In small
//! letters the same words are pronouns and stay. At the start of a sentence the capital says
//! nothing, and „Ihre Dateien“ reads like the reader's own files: put the sentence another way. A
//! message that has to use the word (a quotation, a name) says why in the comment line directly
//! above it: `# Anrede: <reason>`.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::parser::split_entries;

/// The words of the formal address.
const FORMAL: [&str; 8] = [
    "Sie", "Ihnen", "Ihr", "Ihre", "Ihrem", "Ihren", "Ihrer", "Ihres",
];

/// Begins the comment line above a message that may use one of these words.
const MARK: &str = "# Anrede:";

/// The first word of the formal address in a German text, if there is one.
///
/// ```
/// use ultar_i18n::address::formal_word;
///
/// assert_eq!(formal_word("Wählen Sie eine Datei."), Some("Sie"));
/// assert_eq!(formal_word("Wähle eine Datei und öffne sie."), None);
/// ```
pub fn formal_word(text: &str) -> Option<&str> {
    text.split(|c: char| !c.is_alphanumeric())
        .find(|word| FORMAL.contains(word))
}

/// The messages of a German catalog that use such a word without a reason, as `(key, word)`.
/// A catalog that does not parse has none: its parse error is a finding of its own.
pub(crate) fn formal_messages(source: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = source.lines().collect();
    split_entries(source)
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| !has_reason(&lines, entry.line))
        .filter_map(|entry| {
            let word = formal_word(&entry.value)?.to_string();
            Some((entry.key, word))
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
        formal_messages(source).into_iter().map(|m| m.0).collect()
    }

    #[test]
    fn every_form_is_found_wherever_it_stands() {
        for word in FORMAL {
            for text in [
                format!("{word} am Anfang"),
                format!("Etwas für {word}, dann mehr."),
                format!("Am Ende „{word}“"),
            ] {
                assert_eq!(formal_word(&text), Some(word), "{text}");
            }
        }
    }

    #[test]
    fn pronouns_in_small_letters_and_longer_words_are_no_address() {
        for text in [
            "Wähle eine Datei und öffne sie",
            "Die App und ihre Dateien, ihr Inhalt, ihnen allen",
            "Siemens, Siebe und Ihrig",
            "Deine Dateien",
        ] {
            assert_eq!(formal_word(text), None, "{text}");
        }
    }

    #[test]
    fn every_line_and_form_of_a_message_is_read() {
        let source = "a = Erste Zeile\n    und Ihre zweite\n\
                      n = {n ->\n    [one] eine Datei\n   *[other] {n} Ihrer Dateien\n}\n\
                      ok = Deine Dateien\n";
        assert_eq!(
            formal_messages(source),
            [
                ("a".to_string(), "Ihre".to_string()),
                ("n".to_string(), "Ihrer".to_string()),
            ]
        );
    }

    #[test]
    fn only_a_reason_directly_above_allows_the_word() {
        let quoted = "a = „Sehr geehrte Frau Haddad, Ihr Angebot …“\n";
        assert!(keys(&format!("# Anrede: Anfang eines Briefs\n{quoted}")).is_empty());
        assert_eq!(keys(quoted), ["a"]);
        assert_eq!(keys(&format!("# Anrede:\n{quoted}")), ["a"], "no reason");
        assert_eq!(
            keys(&format!("# Anrede: Brief\n\n{quoted}")),
            ["a"],
            "a gap"
        );
        let next = format!("# Anrede: Brief\n{quoted}b = Ihre Datei\n");
        assert_eq!(keys(&next), ["b"], "the reason holds for one message");
    }

    #[test]
    fn a_broken_catalog_has_no_messages() {
        assert!(keys("Sie\n").is_empty());
    }
}
