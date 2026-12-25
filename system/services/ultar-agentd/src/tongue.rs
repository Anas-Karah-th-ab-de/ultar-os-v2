//! Is an answer in the language of the person (OFFEN-PLAN 5.1a)? A model small enough for a
//! processor picks the right tool and then tells its result in English, or in two scripts within
//! one Arabic sentence (Ministral 3 3B and Qwen3 1.7B, 25.12.2026) – although every ask names the
//! language ([`crate::workshop::Work::next_ask`]). The session then takes the system's own
//! sentence for what was done or read, or lets the model say it once more.

use crate::manual;
use crate::msg::manual as msg;
use std::cmp::Ordering;
use std::collections::HashSet;

/// How the words of a model stand to the language of the request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tongue {
    /// They are in it, or the request leaves the language open.
    Fits,
    /// Nothing in them shows a language ("82 percent", a name, a number).
    Unsure,
    /// They are in another one, or in none.
    Other,
}

/// From this many bytes on an Arabic answer may hold more Latin than Arabic letters (a program,
/// a list of addresses).
const LONG: usize = 600;

/// Told to the model when its words are not in the person's language and the system has no
/// sentence of its own.
pub fn again(language: &str) -> String {
    format!(
        "Your words were not all in {language}. Say the same again with {{\"say\":\"text\"}}, \
         every word in {language}; only names stay as they are."
    )
}

/// The language `answer` is in, measured by the one of `request`. What stands in `known` – what
/// the tools told: names of files, apps, networks – shows nothing about it.
pub fn of_answer(request: &str, known: &str, answer: &str) -> Tongue {
    let Some(wanted) = manual::language_name(request) else {
        return Tongue::Fits;
    };
    let known: HashSet<String> = split(request).chain(split(known)).collect();
    let mut own: Vec<String> = split(answer).collect();
    if own.iter().any(|w| is_torn(w)) {
        return Tongue::Other;
    }
    own.retain(|w| !known.contains(w));
    let letters = own.iter().fold(Letters::default(), |sum, w| sum.and(w));
    if letters.arabic + letters.latin + letters.other == 0 {
        return Tongue::Unsure;
    }
    if wanted == "Arabic" {
        let weight = if answer.len() > LONG { 4 } else { 1 };
        return if letters.arabic * weight < letters.latin + letters.other {
            Tongue::Other
        } else {
            Tongue::Fits
        };
    }
    if letters.arabic + letters.other > letters.latin {
        return Tongue::Other;
    }
    let count = |list: &[&str]| own.iter().filter(|w| list.contains(&w.as_str())).count();
    let (german, english) = (count(&msg::GERMAN_TELLS), count(&msg::ENGLISH_TELLS));
    let (mine, others) = if wanted == "German" {
        (german, english)
    } else {
        (english, german)
    };
    match mine.cmp(&others) {
        Ordering::Greater => Tongue::Fits,
        Ordering::Equal => Tongue::Unsure,
        Ordering::Less => Tongue::Other,
    }
}

/// The words of `text` in small letters.
fn split(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

/// Letters of a text by script.
#[derive(Clone, Copy, Default)]
struct Letters {
    arabic: usize,
    latin: usize,
    other: usize,
}

impl Letters {
    fn and(mut self, word: &str) -> Self {
        for c in word.chars().filter(|c| c.is_alphabetic()) {
            match c {
                '\u{0600}'..='\u{08FF}' | '\u{FB50}'..='\u{FEFF}' => self.arabic += 1,
                '\0'..='\u{024F}' => self.latin += 1,
                _ => self.other += 1,
            }
        }
        self
    }
}

/// One word of Arabic letters and those of a third script (الأプリ): no language writes that.
fn is_torn(word: &str) -> bool {
    let letters = Letters::default().and(word);
    letters.arabic > 0 && letters.other > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (request, what the tool told, answer)
    type Case = [&'static str; 3];

    fn all(cases: &[Case], wanted: Tongue) {
        for [request, told, answer] in cases {
            assert_eq!(of_answer(request, told, answer), wanted, "{answer}");
        }
    }

    const APPS: &str = "settings, files, browser, camera, notes";

    /// What the two models said on 25.12.2026 (`modelltest`).
    #[test]
    fn what_small_models_said_in_the_wrong_language_is_seen() {
        let broken = "الأプリ التي installed هي: settings, files, browser, camera, notes.";
        let cases = [
            [
                "كم نسبة البطارية؟",
                "82 percent, charging true",
                "البطارية 82% في process of charging.",
            ],
            ["ما التطبيقات المثبتة؟", APPS, broken],
            ["شغّل الواي فاي", "", "Wi-Fi is turned on."],
            ["Mach den Ton aus", "", "The sound has been turned off."],
            [
                "Sperr den Bildschirm",
                "",
                "The screen is locked. You need your PIN.",
            ],
            [
                "Wie laut ist es gerade?",
                "volume 55, muted false",
                "The current volume is 55, not muted.",
            ],
            [
                "which network am I on?",
                "network Home",
                "Sie sind im Netz Home.",
            ],
            ["how full is my disk?", "", "القرص ممتلئ"],
        ];
        all(&cases, Tongue::Other);
    }

    #[test]
    fn a_good_answer_stands_whatever_names_are_in_it() {
        let cases = [
            [
                "ما التطبيقات المثبتة؟",
                APPS,
                "التطبيقات هي: settings, files, browser, camera, notes",
            ],
            ["كم يساوي 15 ضرب 4؟", "60", "15 ضرب 4 يساوي 60."],
            [
                "Welche Benachrichtigungen habe ich?",
                "Sami: the plan is with you; update ready",
                "Sie haben zwei: „the plan is with you“ von Sami und ein Update.",
            ],
            [
                "Was ist die Hauptstadt von Syrien?",
                "",
                "Die Hauptstadt von Syrien ist Damaskus.",
            ],
            ["what is 12 times 12?", "144", "12 times 12 is 144."],
        ];
        all(&cases, Tongue::Fits);
    }

    /// The person names a language themselves, or their words belong to two of them.
    #[test]
    fn a_request_that_leaves_the_language_open_takes_any() {
        let cases = [
            [
                "Wie heißt guten Morgen auf Englisch?",
                "",
                "Good morning is what you say.",
            ],
            [
                "Schreib Sami auf Arabisch, dass ich später komme",
                "",
                "سأتأخر قليلا",
            ],
            ["ترجم هذه الجملة إلى الألمانية", "", "Das ist der Satz."],
            ["Bluetooth", "", "Bluetooth is on."],
        ];
        all(&cases, Tongue::Fits);
        // a country is no language
        let paris = "Paris is the capital of France.";
        all(&[["ما هي عاصمة فرنسا؟", "", paris]], Tongue::Other);
    }

    #[test]
    fn numbers_and_names_alone_show_no_language() {
        let battery = "82 percent, charging true";
        let cases = [
            ["Was ist 12 mal 12?", "144", "144"],
            ["كم نسبة البطارية؟", battery, "82 percent, charging"],
            ["Wie viel Akku habe ich noch?", battery, "82 percent"],
        ];
        all(&cases, Tongue::Unsure);
    }

    /// A program in an Arabic explanation has more Latin letters than the words around it.
    #[test]
    fn a_long_arabic_answer_may_carry_code() {
        let code = "for number in range(10): print(number)\n".repeat(12);
        let words = "هذا مثال على حلقة تكرار تطبع الأعداد من صفر إلى تسعة، سطرا بعد سطر، ";
        let text = format!("{words}{words}{code}");
        let ask = "اشرح لي الحلقات في بايثون";
        assert_eq!(of_answer(ask, "", &text), Tongue::Fits);
        assert_eq!(of_answer(ask, "", &code), Tongue::Other);
    }
}
